//! The prefiltering of what is said in channels. A small decision model on
//! this computer, in a server the person runs, reads each message that no rule
//! settled and skips those that carry nothing about work. What it does not
//! skip, and everything else, goes to the Triage model as before. It never
//! wakes the secretary, so a mistake of its own can only cost a question to the
//! Triage model.

mod wire;

use crate::attend;
use crate::config;
use crate::error::{Error, Result};
use crate::inbox::{Decided, Inbox, Item, State, Verdict};
use crate::triage::is_in_channel;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// The question the model answers about the last message of a state, with
/// the probability that it holds.
pub const QUESTION: &str = "Does the LAST message carry anything about work that somebody should know or act on: a question, a request, a decision, a problem, a failure, a change of plan, a deadline, an absence, a new fact? Small talk, greetings, thanks, acknowledgements and automatic reports that all is well carry nothing.";

/// Below this probability that the message carries something, it is skipped,
/// unless the settings name another. It was fixed on a training split for
/// LiquidAI d1-2B in MLX with `QUESTION` and the shape of `state`. It belongs
/// to that model, the server that runs it and that wording: another of any of
/// them needs it measured anew.
pub const CUT: f64 = 0.278;

/// How long the server may take to take a message or answer it. d1-2B answers
/// in tens of milliseconds, and a server that hangs must not hold Triage.
const WAIT: Duration = Duration::from_secs(5);

const NOTHING: &str = "The local model found nothing in it about work";

/// How many earlier messages of the channel the model is shown.
const EARLIER: usize = 4;
/// How far back the person's name is looked for.
const KNOWN: u32 = 50;
const EXCERPT: usize = 1_000;

/// A model that tells how probable it is that the question holds for the
/// state.
pub trait Decide {
    fn probability(&mut self, state: &str, question: &str) -> Result<f64>;
}

/// What the model is shown about a message said in a channel; nothing for any
/// other item. `names` are what people call the secretary besides its name in
/// the service.
pub fn state(inbox: &Inbox, item: &Item, names: &[String]) -> Result<Option<String>> {
    let Some(arrival) = item.change.arrival.as_ref().filter(|_| is_in_channel(item)) else {
        return Ok(None);
    };
    // What the model does not see could be what matters, and a skip is final.
    let said = arrival["text"].as_str().unwrap_or_default();
    if said.chars().nth(EXCERPT).is_some() {
        return Ok(None);
    }
    let text = |arrival: &Value, name: &str| arrival[name].as_str().map(String::from);
    let (account, channel) = (text(arrival, "account"), text(arrival, "channel"));
    let before = match (&account, &channel) {
        (Some(account), Some(channel)) => {
            inbox.said_before(account, channel, None, item.n, KNOWN)?
        }
        _ => Vec::new(),
    };
    let before: Vec<&Value> = before
        .iter()
        .filter_map(|item| item.change.arrival.as_ref())
        .collect();
    let person = before
        .iter()
        .copied()
        .chain([arrival])
        .rev()
        .filter(|said| said["by"] == "person")
        .find_map(|said| text(said, "user_name"));
    let secretary = attend::secretary_names(inbox, item, names)?
        .into_iter()
        .next();
    // Gate hands over Slack alone and does not name the service.
    let mut about = String::from("Several people share a Slack channel.");
    match secretary {
        Some(name) => about.push_str(&format!(" {name} is an AI secretary in it.")),
        None => about.push_str(" An AI secretary is in it."),
    }
    if let Some(person) = person {
        about.push_str(&format!(" {person} is the person the secretary works for."));
    }
    let name = text(arrival, "channel_name")
        .or(channel)
        .unwrap_or_default();
    let earlier: Vec<String> = before[before.len().saturating_sub(EARLIER)..]
        .iter()
        .map(|said| line(said))
        .collect();
    let earlier = match earlier.is_empty() {
        true => "(none)".to_owned(),
        false => earlier.join("\n"),
    };
    Ok(Some(format!(
        "{about}\n\nChannel: #{}\nEarlier messages:\n{earlier}\n\nLAST message:\n{}",
        name.trim_start_matches('#'),
        line(arrival)
    )))
}

fn line(said: &Value) -> String {
    let who = said["user_name"].as_str().unwrap_or("somebody");
    let text = said["text"].as_str().unwrap_or_default();
    format!("{who}: {}", text.chars().take(EXCERPT).collect::<String>())
}

/// What the prefiltering made of a batch.
#[derive(Debug, PartialEq)]
pub struct Prefiltered {
    pub skipped: Vec<(i64, Verdict)>,
    /// What the Triage model is asked about, in the order it came.
    pub rest: Vec<Item>,
    /// Whether the model worked, by the code of its error; nothing when it
    /// was not asked.
    pub works: Option<Option<String>>,
}

/// Prefilters the items that have a state, skipping those below `cut`. An item
/// the model fails on is left for the Triage model, and so is the rest of the
/// batch, so that a server that hangs costs one wait and not one a message.
pub fn prefilter(
    items: Vec<Item>,
    states: &HashMap<i64, String>,
    model: &mut dyn Decide,
    cut: f64,
) -> Prefiltered {
    let mut prefiltered = Prefiltered {
        skipped: Vec::new(),
        rest: Vec::new(),
        works: None,
    };
    for item in items {
        let state = states.get(&item.n);
        let Some(state) = state.filter(|_| !matches!(prefiltered.works, Some(Some(_)))) else {
            prefiltered.rest.push(item);
            continue;
        };
        match model.probability(state, QUESTION) {
            Ok(probability) if probability < cut => {
                let verdict = Verdict {
                    by: Decided::Prefilter,
                    ..Verdict::rule(State::Skipped, NOTHING)
                };
                prefiltered.skipped.push((item.n, verdict));
                prefiltered.works.get_or_insert(None);
            }
            Ok(_) => {
                prefiltered.rest.push(item);
                prefiltered.works.get_or_insert(None);
            }
            Err(error) => {
                prefiltered.rest.push(item);
                prefiltered.works = Some(Some(error.code().into()));
            }
        }
    }
    prefiltered
}

/// The verdicts on a batch: those of the prefiltering, when there is one, and
/// those `ask` gives what is left. `ask` is not called when nothing is.
/// Beside them, whether the local model worked, if it was asked.
pub fn then_ask(
    items: Vec<Item>,
    prefiltering: Option<(&mut dyn Decide, &HashMap<i64, String>, f64)>,
    ask: impl FnOnce(&[Item]) -> Vec<(i64, Verdict)>,
) -> (Vec<(i64, Verdict)>, Option<Option<String>>) {
    let Prefiltered {
        mut skipped,
        rest,
        works,
    } = match prefiltering {
        Some((model, states, cut)) => prefilter(items, states, model, cut),
        None => Prefiltered {
            skipped: Vec::new(),
            rest: items,
            works: None,
        },
    };
    if !rest.is_empty() {
        skipped.extend(ask(&rest));
    }
    (skipped, works)
}

/// Where the server that runs the model listens: a Unix socket, which opens
/// no port, or a port on loopback.
#[derive(Clone, Debug, PartialEq)]
pub enum Endpoint {
    Socket(PathBuf),
    Loopback(SocketAddr),
}

/// A decision-model server asked with `POST /v1/systemone`, the request that
/// mlx-decision, Ollaya and llama-server share.
pub struct Server {
    endpoint: Endpoint,
    model: String,
    wait: Duration,
}

impl Server {
    pub fn new(set: &config::Prefilter) -> Self {
        Self {
            endpoint: set.url.clone(),
            model: set.model.clone(),
            wait: WAIT,
        }
    }
}

impl Decide for Server {
    fn probability(&mut self, state: &str, question: &str) -> Result<f64> {
        let request = json!({
            "model": self.model,
            "state": state,
            "questions": { "q": { "type": "noul", "instructions": question } },
        });
        let request = request.to_string();
        let (status, body) = wire::post(
            &self.endpoint,
            "/v1/systemone",
            request.as_bytes(),
            self.wait,
        )?;
        if status != 200 {
            return Err(Error::Prefilter("answered with an error"));
        }
        let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
        let noul = answer["answers"]["q"]["noul"].as_f64();
        noul.filter(|noul| (0.0..=1.0).contains(noul))
            .ok_or(Error::Prefilter("gave no probability"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::New;
    use crate::senses::{Change, ChangeKind, Kind, RawText};
    use jiff::{SignedDuration, Timestamp};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::{Arc, Mutex, mpsc};

    /// A model that gives each state the probability of the first word of
    /// its last message, and fails on "broken".
    struct Fixed {
        asked: Arc<Mutex<Vec<String>>>,
    }

    impl Decide for Fixed {
        fn probability(&mut self, state: &str, question: &str) -> Result<f64> {
            assert_eq!(question, QUESTION);
            self.asked.lock().unwrap().push(state.to_owned());
            let last = state.rsplit(": ").next().unwrap_or_default();
            match last {
                "broken" => Err(Error::Prefilter("failed on a message")),
                last => Ok(last.parse().unwrap_or(1.0)),
            }
        }
    }

    fn fixed() -> (Fixed, Arc<Mutex<Vec<String>>>) {
        let asked = Arc::default();
        let model = Fixed {
            asked: Arc::clone(&asked),
        };
        (model, asked)
    }

    fn item(n: i64, arrival: Value) -> Item {
        serde_json::from_value(json!({
            "n": n, "id": "x", "source": "gate", "kind": "gate", "entity": "studio/C1",
            "change": "arrived", "observed_at": "2026-12-21T09:00:00Z", "state": "unread",
            "updated": "2026-12-21T09:00:00Z", "arrival": arrival,
        }))
        .unwrap()
    }

    /// The items with a state that ends with the text, prefiltered at `cut`.
    fn prefilter_at(cut: f64, said: &[(i64, &str)], others: &[i64]) -> (Prefiltered, Vec<String>) {
        let mut items: Vec<Item> = said.iter().map(|(n, _)| item(*n, json!({}))).collect();
        items.extend(others.iter().map(|n| item(*n, json!({}))));
        let states = said
            .iter()
            .map(|(n, text)| (*n, format!("LAST message:\nMika: {text}")))
            .collect();
        let (mut model, asked) = fixed();
        let prefiltered = prefilter(items, &states, &mut model, cut);
        let asked = asked.lock().unwrap().clone();
        (prefiltered, asked)
    }

    fn prefilter_of(said: &[(i64, &str)], others: &[i64]) -> (Prefiltered, Vec<String>) {
        prefilter_at(CUT, said, others)
    }

    fn numbers(items: &[Item]) -> Vec<i64> {
        items.iter().map(|item| item.n).collect()
    }

    fn skipped(prefiltered: &Prefiltered) -> Vec<i64> {
        prefiltered.skipped.iter().map(|(n, _)| *n).collect()
    }

    #[test]
    fn what_carries_nothing_about_work_is_skipped_by_the_local_model() {
        let (prefiltered, _) = prefilter_of(&[(1, "0.1"), (2, "0.9")], &[]);
        let skip = Verdict {
            by: Decided::Prefilter,
            ..Verdict::rule(State::Skipped, NOTHING)
        };
        assert_eq!(prefiltered.skipped, [(1, skip)]);
        assert_eq!(numbers(&prefiltered.rest), [2]);
        assert_eq!(prefiltered.works, Some(None));
    }

    #[test]
    fn the_cut_lies_where_it_was_measured() {
        let (prefiltered, _) = prefilter_of(&[(1, "0.277"), (2, "0.278"), (3, "0.279")], &[]);
        assert_eq!(skipped(&prefiltered), [1]);
        assert_eq!(numbers(&prefiltered.rest), [2, 3]);
    }

    #[test]
    fn a_cut_measured_for_another_server_is_used_instead() {
        let (prefiltered, _) = prefilter_at(0.5, &[(1, "0.278"), (2, "0.49"), (3, "0.5")], &[]);
        assert_eq!(skipped(&prefiltered), [1, 2]);
        assert_eq!(numbers(&prefiltered.rest), [3]);
    }

    #[test]
    fn what_has_no_state_is_left_to_the_triage_model_unasked() {
        let (prefiltered, asked) = prefilter_of(&[(2, "0.0")], &[1, 3]);
        assert_eq!(asked.len(), 1);
        assert_eq!(numbers(&prefiltered.rest), [1, 3]);
        let (nothing, asked) = prefilter_of(&[], &[1]);
        assert!(asked.is_empty() && nothing.works.is_none());
    }

    #[test]
    fn what_the_local_model_fails_on_is_left_to_the_triage_model() {
        let (prefiltered, _) = prefilter_of(&[(1, "0.0"), (2, "broken")], &[]);
        assert_eq!(skipped(&prefiltered), [1]);
        assert_eq!(numbers(&prefiltered.rest), [2]);
        assert_eq!(prefiltered.works, Some(Some("prefilter_failed".into())));
    }

    #[test]
    fn after_a_failure_the_rest_of_the_batch_goes_to_the_triage_model_unasked() {
        let (prefiltered, asked) = prefilter_of(&[(1, "broken"), (2, "0.0"), (3, "0.9")], &[]);
        assert_eq!(asked.len(), 1);
        assert!(prefiltered.skipped.is_empty());
        assert_eq!(numbers(&prefiltered.rest), [1, 2, 3]);
    }

    /// What the Triage model was asked about, if it was, and what came of
    /// the whole batch. It finds everything worth it now.
    fn asked_after(
        prefiltering: bool,
        said: &[(i64, &str)],
        others: &[i64],
    ) -> (Option<Vec<i64>>, Vec<(i64, State)>) {
        let mut items: Vec<Item> = said.iter().map(|(n, _)| item(*n, json!({}))).collect();
        items.extend(others.iter().map(|n| item(*n, json!({}))));
        let states: HashMap<i64, String> = said
            .iter()
            .map(|(n, text)| (*n, format!("LAST message:\nMika: {text}")))
            .collect();
        let (mut model, _) = fixed();
        let mut hosted = None;
        let prefiltering = prefiltering.then_some((&mut model as &mut dyn Decide, &states, CUT));
        let (verdicts, _) = then_ask(items, prefiltering, |rest| {
            hosted = Some(numbers(rest));
            let now = |item: &Item| (item.n, Verdict::rule(State::Now, "x"));
            rest.iter().map(now).collect()
        });
        let verdicts = verdicts.into_iter().map(|(n, verdict)| (n, verdict.state));
        (hosted, verdicts.collect())
    }

    #[test]
    fn the_triage_model_is_asked_about_what_the_local_model_left() {
        let (hosted, verdicts) = asked_after(true, &[(1, "0.0"), (2, "0.9")], &[3]);
        assert_eq!(hosted, Some(vec![2, 3]));
        assert_eq!(
            verdicts,
            [(1, State::Skipped), (2, State::Now), (3, State::Now)]
        );
    }

    #[test]
    fn nothing_is_asked_of_the_triage_model_when_the_local_model_skipped_it_all() {
        let (hosted, verdicts) = asked_after(true, &[(1, "0.0"), (2, "0.1")], &[]);
        assert_eq!(hosted, None);
        assert_eq!(verdicts, [(1, State::Skipped), (2, State::Skipped)]);
    }

    #[test]
    fn without_a_local_model_the_triage_model_is_asked_about_everything() {
        let (hosted, _) = asked_after(false, &[(1, "0.0")], &[2]);
        assert_eq!(hosted, Some(vec![1, 2]));
    }

    /// A decision-model server on a socket in a folder of its own. It reads
    /// one request, hands it over and gives `answer`, or holds the connection
    /// without a word while `answer` is `None`.
    struct Fake {
        dir: tempfile::TempDir,
        request: mpsc::Receiver<(String, Value)>,
    }

    impl Fake {
        fn answering(answer: Option<&'static str>) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let listener = UnixListener::bind(dir.path().join("decide.sock")).unwrap();
            let (hand, request) = mpsc::channel();
            std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut got = Vec::new();
                let mut part = [0; 4096];
                let (head, body) = loop {
                    let n = stream.read(&mut part).unwrap();
                    got.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    let Some((head, body)) = text.split_once("\r\n\r\n") else {
                        continue;
                    };
                    let length = head
                        .lines()
                        .find_map(|line| line.strip_prefix("Content-Length: "))
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    if body.len() >= length {
                        break (head.to_owned(), body.to_owned());
                    }
                };
                let _ = hand.send((head, serde_json::from_str(&body).unwrap()));
                match answer {
                    Some(answer) => stream.write_all(answer.as_bytes()).unwrap(),
                    // Until the client gives up and closes.
                    None => while stream.read(&mut part).is_ok_and(|n| n > 0) {},
                }
            });
            Self { dir, request }
        }

        fn ok(body: &str) -> Self {
            let answer = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
                body.len()
            );
            Self::answering(Some(answer.leak()))
        }

        fn server(&self) -> Server {
            let set = config::Prefilter {
                url: Endpoint::Socket(self.dir.path().join("decide.sock")),
                model: "d1-2B".into(),
                cut: CUT,
            };
            Server {
                wait: Duration::from_millis(300),
                ..Server::new(&set)
            }
        }
    }

    #[test]
    fn the_server_is_asked_the_question_about_the_state_of_the_model_named() {
        let fake = Fake::ok(r#"{"model":"d1-2B","answers":{"q":{"noul":0.125}},"usage":{}}"#);
        let probability = fake
            .server()
            .probability("LAST message:\nMika: hi", QUESTION);
        assert_eq!(probability.unwrap(), 0.125);
        let (head, body) = fake.request.recv().unwrap();
        assert!(
            head.starts_with("POST /v1/systemone HTTP/1.1\r\n"),
            "{head}"
        );
        assert!(head.contains("\r\nConnection: close"), "{head}");
        let expected = json!({
            "model": "d1-2B",
            "state": "LAST message:\nMika: hi",
            "questions": { "q": { "type": "noul", "instructions": QUESTION } },
        });
        assert_eq!(body, expected);
    }

    #[test]
    fn a_message_below_the_cut_at_the_server_is_skipped_and_one_above_is_kept() {
        let states = HashMap::from([(1, "LAST message:\nMika: Lunch?".to_owned())]);
        let below = Fake::ok(r#"{"answers":{"q":{"noul":0.05}}}"#);
        let prefiltered = prefilter(vec![item(1, json!({}))], &states, &mut below.server(), CUT);
        assert_eq!(
            (skipped(&prefiltered), prefiltered.works),
            (vec![1], Some(None))
        );
        let above = Fake::ok(r#"{"answers":{"q":{"noul":0.95}}}"#);
        let prefiltered = prefilter(vec![item(1, json!({}))], &states, &mut above.server(), CUT);
        assert_eq!(numbers(&prefiltered.rest), [1]);
    }

    #[test]
    fn an_answer_in_chunks_is_read_whole() {
        let chunked = "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n10\r\n{\"answers\":{\"q\":\r\nf\r\n{\"noul\":0.75}}}\r\n0\r\n\r\n";
        let fake = Fake::answering(Some(chunked));
        assert_eq!(fake.server().probability("s", QUESTION).unwrap(), 0.75);
    }

    fn fails(server: &mut Server) -> &'static str {
        match server.probability("s", QUESTION) {
            Err(Error::Prefilter(why)) => why,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_server_that_gives_no_probability_fails_the_message() {
        let error = "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(
            fails(&mut Fake::answering(Some(error)).server()),
            "answered with an error"
        );
        for body in [
            "not json",
            r#"{"answers":{}}"#,
            r#"{"answers":{"q":{"noul":"0.1"}}}"#,
            r#"{"answers":{"q":{"noul":1.5}}}"#,
            r#"{"answers":{"q":{"noul":-0.1}}}"#,
        ] {
            assert_eq!(
                fails(&mut Fake::ok(body).server()),
                "gave no probability",
                "{body}"
            );
        }
    }

    #[test]
    fn a_server_that_is_not_running_fails_the_message() {
        let dir = tempfile::tempdir().unwrap();
        let set = config::Prefilter {
            url: Endpoint::Socket(dir.path().join("none.sock")),
            model: "d1-2B".into(),
            cut: CUT,
        };
        assert_eq!(fails(&mut Server::new(&set)), "cannot be reached");
        let unused = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = unused.local_addr().unwrap();
        drop(unused);
        let set = config::Prefilter {
            url: Endpoint::Loopback(address),
            ..set
        };
        assert_eq!(fails(&mut Server::new(&set)), "cannot be reached");
    }

    #[test]
    fn a_server_that_does_not_answer_in_time_fails_the_message() {
        let fake = Fake::answering(None);
        let started = std::time::Instant::now();
        assert_eq!(fails(&mut fake.server()), "did not answer in time");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    struct Channel {
        _dir: tempfile::TempDir,
        inbox: Inbox,
    }

    impl Channel {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let inbox = Inbox::open(&dir.path().join("inbox")).unwrap();
            Self { _dir: dir, inbox }
        }

        /// A message of Mika's in #proofs `minute` minutes after ten, unless
        /// `with` says otherwise.
        fn says(&self, minute: i64, text: &str, with: Value) -> Item {
            let at: Timestamp = "2026-12-21T10:00:00Z".parse().unwrap();
            let at = at + SignedDuration::from_mins(minute);
            let mut arrival = json!({
                "kind": "message", "account": "studio", "channel": "C1",
                "channel_name": "#proofs", "ts": format!("{minute}.5"), "user": "UMIKA",
                "thread": format!("{minute}.5"), "at": at, "by": "other",
                "user_name": "Mika", "mentions": false, "direct": false, "text": text,
            });
            for (name, value) in with.as_object().unwrap() {
                arrival[name] = value.clone();
            }
            let change = Change {
                id: format!("{minute}{text}"),
                source: "gate".into(),
                kind: Kind::Gate,
                entity: "studio/C1".into(),
                change: ChangeKind::Arrived,
                observed_at: at.to_string(),
                location: String::new(),
                entries: Vec::new(),
                text: None,
                diff: String::new(),
                arrival: Some(arrival),
                truncated: false,
            };
            let new = New {
                change: &change,
                observed: at.as_second(),
                root: "",
                real: RawText(Vec::new()),
                rules: "",
                conversation: None,
                person: false,
                urgent: false,
                during: None,
            };
            assert!(self.inbox.store(&new).unwrap());
            self.inbox.latest(None, None, 1).unwrap().remove(0)
        }

        fn state(&self, item: &Item, names: &[&str]) -> Option<String> {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            state(&self.inbox, item, &names).unwrap()
        }
    }

    #[test]
    fn the_local_model_reads_a_message_with_the_four_before_it_in_its_channel() {
        let channel = Channel::new();
        let anna = json!({ "by": "person", "user_name": "Anna", "user": "UANNA" });
        channel.says(0, "Is PX-17 dry?", anna.clone());
        channel.says(1, "elsewhere", json!({ "channel": "C2" }));
        channel.says(2, "Not yet", json!({}));
        channel.says(3, "Tomorrow then", anna);
        channel.says(4, "ok", json!({ "user_name": "Ren" }));
        channel.says(5, "Lunch?", json!({}));
        let last = channel.says(6, "The press is down", json!({}));
        let state = channel.state(&last, &["Haru"]).unwrap();
        assert_eq!(
            state,
            "Several people share a Slack channel. Haru is an AI secretary in it. Anna is the person the secretary works for.\n\nChannel: #proofs\nEarlier messages:\nMika: Not yet\nAnna: Tomorrow then\nRen: ok\nMika: Lunch?\n\nLAST message:\nMika: The press is down"
        );
    }

    #[test]
    fn what_is_not_known_is_left_out_rather_than_made_up() {
        let channel = Channel::new();
        let first = channel.says(0, "Morning", json!({}));
        let state = channel.state(&first, &[]).unwrap();
        assert_eq!(
            state,
            "Several people share a Slack channel. An AI secretary is in it.\n\nChannel: #proofs\nEarlier messages:\n(none)\n\nLAST message:\nMika: Morning"
        );
    }

    #[test]
    fn the_secretary_goes_by_its_name_in_the_service_first() {
        let channel = Channel::new();
        let own = json!({ "own": "C1/0.5", "by": null, "user_name": "Akasha" });
        let posted = channel.says(0, "Done", own);
        attend::follow(&channel.inbox, &posted, std::time::Duration::ZERO).unwrap();
        let next = channel.says(1, "Thanks", json!({}));
        let state = channel.state(&next, &["Haru"]).unwrap();
        assert!(state.contains("Akasha is an AI secretary"), "{state}");
        assert!(state.contains("Akasha: Done"), "{state}");
    }

    #[test]
    fn a_message_longer_than_the_model_reads_is_left_to_the_triage_model() {
        let channel = Channel::new();
        let whole = channel.says(0, &"a".repeat(EXCERPT), json!({}));
        let cut = channel.says(
            1,
            &format!("{} The press is down", "a".repeat(EXCERPT)),
            json!({}),
        );
        assert!(channel.state(&whole, &[]).is_some());
        assert_eq!(channel.state(&cut, &[]), None);
    }

    #[test]
    fn a_server_that_takes_no_more_connections_fails_the_message_in_time() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("full.sock");
        // Bound but never accepting: its queue fills up.
        let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
        let set = config::Prefilter {
            url: Endpoint::Socket(socket),
            model: "d1-2B".into(),
            cut: CUT,
        };
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut server = Server {
                wait: Duration::from_millis(50),
                ..Server::new(&set)
            };
            let failures: Vec<_> = (0..300)
                .map(|_| server.probability("s", QUESTION).err())
                .collect();
            let _ = done.send(failures);
        });
        let failures = finished
            .recv_timeout(Duration::from_secs(60))
            .expect("a connection waited for the server without end");
        assert!(failures.iter().all(Option::is_some));
    }

    #[test]
    fn only_what_is_said_in_a_channel_is_prefiltered() {
        let channel = Channel::new();
        let direct = channel.says(0, "Call me", json!({ "direct": true }));
        let outcome = channel.says(1, "x", json!({ "kind": "outcome" }));
        assert_eq!(channel.state(&direct, &[]), None);
        assert_eq!(channel.state(&outcome, &[]), None);
        let note = item(3, Value::Null);
        assert_eq!(state(&channel.inbox, &note, &[]).unwrap(), None);
    }

    /// Run with `AKASHA_PREFILTER_URL` and `AKASHA_PREFILTER_MODEL` naming a running
    /// server and its model, as `triage.prefilter` would.
    #[test]
    #[ignore = "needs a running decision-model server"]
    fn the_local_model_skips_small_talk_and_keeps_a_problem() {
        let named = |name| std::env::var(name).expect(name);
        let (url, model) = (
            named("AKASHA_PREFILTER_URL"),
            named("AKASHA_PREFILTER_MODEL"),
        );
        let set = config::Config::parse(&format!(
            "models.secretary.kind = \"claude\"\ntriage.prefilter = {{ url = {url:?}, model = {model:?} }}"
        ))
        .unwrap();
        let mut model = Server::new(set.triage.prefilter.as_ref().unwrap());
        let channel = Channel::new();
        let say = |n, text| {
            let said = channel.says(n, text, json!({}));
            channel.state(&said, &["Haru"]).unwrap()
        };
        let small_talk = say(0, "今日のランチ美味しかったですね");
        let problem = say(
            1,
            "決済 API が 502 を返していて、注文が通りません。誰か見られますか",
        );
        let small = model.probability(&small_talk, QUESTION).unwrap();
        let work = model.probability(&problem, QUESTION).unwrap();
        assert!(small < CUT, "{small}");
        assert!(work >= CUT, "{work}");
    }
}
