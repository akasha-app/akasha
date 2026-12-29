//! The prefiltering of what is said in channels. A small decision model on
//! this computer, in a server the person runs, reads each message somebody
//! typed in a channel that no rule settled, and skips those that are neither
//! said to the secretary nor carry anything about work. What it does not skip
//! goes to the Triage model: within seconds what may be said to the
//! secretary, with what is gathered for longer what may only be of use. It
//! never wakes the secretary, so a mistake of its own can only cost a question
//! to the Triage model.

mod wire;

use crate::config;
use crate::error::{Error, Result};
use crate::inbox::{Decided, Inbox, Item, State, Verdict};
use crate::said;
use crate::triage::is_in_channel;
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

/// The question the model answers about the last message of a state, with
/// the probability that it holds.
pub const QUESTION: &str = "Does the LAST message carry anything about work that somebody should know or act on: a question, a request, a decision, a problem, a failure, a change of plan, a deadline, an absence, a new fact? Small talk, greetings, thanks, acknowledgements and automatic reports that all is well carry nothing.";

/// Below this probability that the message carries something, it may be
/// skipped, unless the settings name another. It was fixed on a training split
/// for LiquidAI d1-2B in MLX with `QUESTION` and the shape of `state`. It
/// belongs to that model, the server that runs it and that wording: another of
/// any of them needs it measured anew.
pub const CUT: f64 = 0.278;

/// The same for the question whether the message is said to the secretary,
/// as `said_question` words it. It was chosen for d1-2B Q8_0 in llama-server,
/// where what was said to the secretary and what was not overlap widely, so it
/// lies low and leaves the judging to the Triage model.
pub const SAID: f64 = 0.1;

/// How long the server may take to take a message or answer it. d1-2B answers
/// in tens of milliseconds, and a server that hangs must not hold Triage.
const WAIT: Duration = Duration::from_secs(5);

const NOTHING: &str =
    "The local model found it neither said to the secretary nor about anything of work";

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

/// The question whether the last message of a state is said to the
/// secretary, under the name the state gives it. This wording was measured.
pub fn said_question(name: Option<&str>) -> String {
    let (addressed, name) = match name {
        Some(name) => (format!("{name}, the AI secretary"), name),
        None => ("the AI secretary".to_owned(), "the secretary"),
    };
    format!(
        "Is the LAST message addressed to {addressed}? It is when it asks {name} something, asks {name} to do something, or replies to what {name} just said. It is not when its writer talks to another person in the channel or to nobody in particular."
    )
}

/// What the model is shown about a message said in a channel, and the
/// question whether it is said to the secretary under the name it is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub state: String,
    pub said: String,
}

/// What the model is shown about a message said in a channel; nothing for any
/// other item. `names` are what people call the secretary besides its name in
/// the service.
pub fn shown(inbox: &Inbox, item: &Item, names: &[String]) -> Result<Option<Shown>> {
    let Some(arrival) = item.change.arrival.as_ref().filter(|_| is_in_channel(item)) else {
        return Ok(None);
    };
    // What the model does not see could be what matters, and a skip is final.
    let text = arrival["text"].as_str().unwrap_or_default();
    if text.chars().nth(EXCERPT).is_some() {
        return Ok(None);
    }
    let text = |arrival: &Value, name: &str| arrival[name].as_str().map(String::from);
    let (account, channel) = (text(arrival, "account"), text(arrival, "channel"));
    // A reply in a thread answers what was said there, which other talk in
    // the channel can push out of the few lines shown.
    let thread = text(arrival, "thread").filter(|thread| arrival["ts"] != thread.as_str());
    let said_before = |thread: Option<&str>| match (&account, &channel) {
        (Some(account), Some(channel)) => {
            inbox.said_before(account, channel, thread, item.n, KNOWN)
        }
        _ => Ok(Vec::new()),
    };
    let before = said_before(None)?;
    let in_thread = match thread.as_deref() {
        Some(thread) => Some(said_before(Some(thread))?),
        None => None,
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
    let (secretary, also) = {
        let mut called = said::secretary_names(inbox, item, names)?.into_iter();
        let first = called.next();
        let mut also: Vec<String> = Vec::new();
        for name in called {
            if Some(&name) != first.as_ref() && !also.contains(&name) {
                also.push(name);
            }
        }
        (first, also)
    };
    // Slack is the only chat Gate hands over, and a message does not name it.
    let mut about = String::from("Several people share a Slack channel.");
    match (&secretary, also.is_empty()) {
        (Some(name), true) => about.push_str(&format!(" {name} is an AI secretary in it.")),
        (Some(name), false) => about.push_str(&format!(
            " {name} is an AI secretary in it, also called {}.",
            also.join(" or ")
        )),
        (None, _) => about.push_str(" An AI secretary is in it."),
    }
    if let Some(person) = person {
        about.push_str(&format!(" {person} is the person the secretary works for."));
    }
    let name = text(arrival, "channel_name")
        .or(channel)
        .unwrap_or_default();
    let shown: Vec<&Value> = match &in_thread {
        Some(items) => items
            .iter()
            .filter_map(|item| item.change.arrival.as_ref())
            .collect(),
        None => before.clone(),
    };
    let earlier: Vec<String> = shown[shown.len().saturating_sub(EARLIER)..]
        .iter()
        .map(|said| line(said))
        .collect();
    let earlier = match earlier.is_empty() {
        true => "(none)".to_owned(),
        false => earlier.join("\n"),
    };
    let state = format!(
        "{about}\n\nChannel: #{}\nEarlier messages:\n{earlier}\n\nLAST message:\n{}",
        name.trim_start_matches('#'),
        line(arrival)
    );
    Ok(Some(Shown {
        state,
        said: said_question(secretary.as_deref()),
    }))
}

fn line(said: &Value) -> String {
    let who = said["user_name"].as_str().unwrap_or("somebody");
    let text = said["text"].as_str().unwrap_or_default();
    format!("{who}: {}", text.chars().take(EXCERPT).collect::<String>())
}

/// Which way a message goes after the prefiltering.
#[derive(Debug, PartialEq)]
pub enum Way {
    Skipped(Verdict),
    /// It may be said to the secretary.
    Said,
    /// It may only be of use, or the model could not tell.
    Rest,
}

/// What the prefiltering made of a batch.
#[derive(Debug, PartialEq)]
pub struct Prefiltered {
    /// Each message in the order it came.
    pub ways: Vec<(i64, Way)>,
    /// Whether the model worked, by the code of its error; nothing when it
    /// was not asked.
    pub works: Option<Option<String>>,
}

/// Prefilters the messages: one below both cuts is skipped. Whether it is said
/// to the secretary is asked first, as what may be needs no more. A message the
/// model fails on goes on as if there were no model, and so does the rest of
/// the batch, so that a server that hangs costs one wait and not one a message.
pub fn prefilter(
    messages: Vec<(i64, Shown)>,
    model: &mut dyn Decide,
    set: &config::Prefilter,
) -> Prefiltered {
    let mut prefiltered = Prefiltered {
        ways: Vec::new(),
        works: None,
    };
    for (n, shown) in messages {
        if matches!(prefiltered.works, Some(Some(_))) {
            prefiltered.ways.push((n, Way::Rest));
            continue;
        }
        let way = model
            .probability(&shown.state, &shown.said)
            .and_then(|said| match said < set.said {
                true => {
                    model
                        .probability(&shown.state, QUESTION)
                        .map(|work| match work < set.cut {
                            true => Way::Skipped(Verdict {
                                by: Decided::Prefilter,
                                ..Verdict::rule(State::Skipped, NOTHING)
                            }),
                            false => Way::Rest,
                        })
                }
                false => Ok(Way::Said),
            });
        match way {
            Ok(way) => {
                prefiltered.ways.push((n, way));
                prefiltered.works.get_or_insert(None);
            }
            Err(error) => {
                prefiltered.ways.push((n, Way::Rest));
                prefiltered.works = Some(Some(error.code().into()));
            }
        }
    }
    prefiltered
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

/// Reads one request as a decision-model server would: its head and its body.
#[cfg(test)]
pub(crate) fn request(stream: &mut std::os::unix::net::UnixStream) -> (String, Value) {
    use std::io::Read;
    let mut got = Vec::new();
    let mut part = [0; 4096];
    loop {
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
            return (head.to_owned(), serde_json::from_str(body).unwrap());
        }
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

    /// Which question a model was asked.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Asked {
        Said,
        Work,
    }

    /// A model that reads its answers off the last message of the state: the
    /// probability that it is said to the secretary, then that it is about
    /// work. It fails on "broken".
    struct Fixed {
        asked: Arc<Mutex<Vec<(i64, Asked)>>>,
    }

    impl Decide for Fixed {
        fn probability(&mut self, state: &str, question: &str) -> Result<f64> {
            let asked = match question {
                QUESTION => Asked::Work,
                _ if question.starts_with("Is the LAST message addressed to") => Asked::Said,
                other => panic!("{other}"),
            };
            let (n, last) = state.split_once(": ").unwrap();
            self.asked.lock().unwrap().push((n.parse().unwrap(), asked));
            let mut answers = last.split(' ');
            let answer = match asked {
                Asked::Said => answers.next(),
                Asked::Work => answers.nth(1),
            };
            match answer.unwrap_or_default() {
                "broken" => Err(Error::Prefilter("failed on a message")),
                answer => Ok(answer.parse().unwrap()),
            }
        }
    }

    fn item(n: i64, arrival: Value) -> Item {
        serde_json::from_value(json!({
            "n": n, "id": "x", "source": "gate", "kind": "gate", "entity": "studio/C1",
            "change": "arrived", "observed_at": "2026-12-21T09:00:00Z", "state": "unread",
            "updated": "2026-12-21T09:00:00Z", "arrival": arrival,
        }))
        .unwrap()
    }

    fn set(cut: f64, said: f64) -> config::Prefilter {
        config::Prefilter {
            url: Endpoint::Socket("/run/d.sock".into()),
            model: "d1-2B".into(),
            cut,
            said,
        }
    }

    /// The messages, each with the answers of the model to both questions,
    /// prefiltered with these cuts. Beside it, what the model was asked.
    fn prefilter_with(
        set: &config::Prefilter,
        said: &[(i64, &str)],
    ) -> (Prefiltered, Vec<(i64, Asked)>) {
        let messages = said
            .iter()
            .map(|(n, answers)| {
                let shown = Shown {
                    state: format!("{n}: {answers}"),
                    said: said_question(Some("Haru")),
                };
                (*n, shown)
            })
            .collect();
        let asked = Arc::default();
        let mut model = Fixed {
            asked: Arc::clone(&asked),
        };
        let prefiltered = prefilter(messages, &mut model, set);
        let asked = asked.lock().unwrap().clone();
        (prefiltered, asked)
    }

    fn prefilter_of(said: &[(i64, &str)]) -> (Prefiltered, Vec<(i64, Asked)>) {
        prefilter_with(&set(CUT, SAID), said)
    }

    fn skip() -> Way {
        Way::Skipped(Verdict {
            by: Decided::Prefilter,
            ..Verdict::rule(State::Skipped, NOTHING)
        })
    }

    fn skipped(prefiltered: &Prefiltered) -> Vec<i64> {
        let ways = prefiltered.ways.iter();
        let skipped = ways.filter(|(_, way)| matches!(way, Way::Skipped(_)));
        skipped.map(|(n, _)| *n).collect()
    }

    #[test]
    fn what_is_neither_said_to_the_secretary_nor_about_work_is_skipped() {
        let (prefiltered, _) = prefilter_of(&[(1, "0.05 0.1"), (2, "0.05 0.9"), (3, "0.5 0.1")]);
        assert_eq!(
            prefiltered.ways,
            [(1, skip()), (2, Way::Rest), (3, Way::Said)]
        );
        assert_eq!(prefiltered.works, Some(None));
    }

    #[test]
    fn what_may_be_said_to_the_secretary_needs_no_question_about_work() {
        let (_, asked) = prefilter_of(&[(1, "0.5 0.1"), (2, "0.05 0.9")]);
        assert_eq!(
            asked,
            [(1, Asked::Said), (2, Asked::Said), (2, Asked::Work)]
        );
    }

    #[test]
    fn the_cuts_lie_where_they_were_measured() {
        let (prefiltered, _) = prefilter_of(&[
            (1, "0.099 0.277"),
            (2, "0.1 0.277"),
            (3, "0.099 0.278"),
            (4, "0.101 0.0"),
        ]);
        assert_eq!(
            prefiltered.ways,
            [(1, skip()), (2, Way::Said), (3, Way::Rest), (4, Way::Said)]
        );
    }

    #[test]
    fn cuts_measured_for_another_server_are_used_instead() {
        let (prefiltered, _) = prefilter_with(
            &set(0.5, 0.3),
            &[(1, "0.2 0.4"), (2, "0.3 0.4"), (3, "0.2 0.5")],
        );
        assert_eq!(
            prefiltered.ways,
            [(1, skip()), (2, Way::Said), (3, Way::Rest)]
        );
    }

    #[test]
    fn nothing_is_asked_about_no_message() {
        let (nothing, asked) = prefilter_of(&[]);
        assert!(asked.is_empty() && nothing.works.is_none() && nothing.ways.is_empty());
    }

    #[test]
    fn a_message_the_local_model_fails_on_is_skipped_by_neither_question() {
        for failing in ["broken 0.0", "0.0 broken"] {
            let (prefiltered, _) = prefilter_of(&[(1, "0.0 0.0"), (2, failing)]);
            assert_eq!(prefiltered.ways, [(1, skip()), (2, Way::Rest)], "{failing}");
            assert_eq!(prefiltered.works, Some(Some("prefilter_failed".into())));
        }
    }

    #[test]
    fn after_a_failure_the_rest_of_the_batch_goes_on_unasked() {
        let (prefiltered, asked) =
            prefilter_of(&[(1, "broken 0.0"), (2, "0.0 0.0"), (3, "0.9 0.9")]);
        assert_eq!(asked, [(1, Asked::Said)]);
        assert!(skipped(&prefiltered).is_empty());
        assert_eq!(
            prefiltered.ways,
            [(1, Way::Rest), (2, Way::Rest), (3, Way::Rest)]
        );
    }

    #[test]
    fn the_question_whether_it_is_said_to_the_secretary_names_it_as_measured() {
        assert_eq!(
            said_question(Some("Haru")),
            "Is the LAST message addressed to Haru, the AI secretary? It is when it asks Haru something, asks Haru to do something, or replies to what Haru just said. It is not when its writer talks to another person in the channel or to nobody in particular."
        );
        assert_eq!(
            said_question(None),
            "Is the LAST message addressed to the AI secretary? It is when it asks the secretary something, asks the secretary to do something, or replies to what the secretary just said. It is not when its writer talks to another person in the channel or to nobody in particular."
        );
    }

    /// A decision-model server on a socket in a folder of its own. Of each
    /// connection it reads one request, hands it over and gives `answer`, or
    /// holds it without a word while `answer` is `None`.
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
                for stream in listener.incoming() {
                    answer_one(stream.unwrap(), answer, &hand);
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
                ..set(CUT, SAID)
            };
            Server {
                wait: Duration::from_millis(300),
                ..Server::new(&set)
            }
        }
    }

    fn answer_one(
        mut stream: std::os::unix::net::UnixStream,
        answer: Option<&str>,
        hand: &mpsc::Sender<(String, Value)>,
    ) {
        let _ = hand.send(request(&mut stream));
        match answer {
            Some(answer) => stream.write_all(answer.as_bytes()).unwrap(),
            // Until the client gives up and closes.
            None => while stream.read(&mut [0; 4096]).is_ok_and(|n| n > 0) {},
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
        let lunch = || {
            let shown = Shown {
                state: "LAST message:\nMika: Lunch?".into(),
                said: said_question(Some("Haru")),
            };
            vec![(1, shown)]
        };
        let below = Fake::ok(r#"{"answers":{"q":{"noul":0.05}}}"#);
        let prefiltered = prefilter(lunch(), &mut below.server(), &set(CUT, SAID));
        assert_eq!(
            (skipped(&prefiltered), prefiltered.works),
            (vec![1], Some(None))
        );
        let questions: Vec<Value> = below
            .request
            .try_iter()
            .map(|(_, body)| body["questions"]["q"]["instructions"].clone())
            .collect();
        assert_eq!(
            questions,
            [json!(said_question(Some("Haru"))), json!(QUESTION)],
            "one connection a question"
        );
        let above = Fake::ok(r#"{"answers":{"q":{"noul":0.95}}}"#);
        let prefiltered = prefilter(lunch(), &mut above.server(), &set(CUT, SAID));
        assert_eq!(prefiltered.ways, [(1, Way::Said)]);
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
            ..set(CUT, SAID)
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

        fn shown(&self, item: &Item, names: &[&str]) -> Option<Shown> {
            let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
            shown(&self.inbox, item, &names).unwrap()
        }

        fn state(&self, item: &Item, names: &[&str]) -> Option<String> {
            self.shown(item, names).map(|shown| shown.state)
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
        said::learn(&channel.inbox, &posted).unwrap();
        let next = channel.says(1, "Thanks", json!({}));
        let Shown { state, said } = channel.shown(&next, &["Haru"]).unwrap();
        assert_eq!(said, said_question(Some("Akasha")));
        assert!(state.contains("Akasha is an AI secretary"), "{state}");
        assert!(state.contains("Akasha: Done"), "{state}");
    }

    #[test]
    fn a_reply_in_a_thread_is_shown_with_what_was_said_before_in_that_thread() {
        let channel = Channel::new();
        let own = json!({ "own": "C1/0.5", "by": null, "user_name": "Akasha" });
        channel.says(0, "Shall I book the press for Friday?", own);
        for minute in 1..6 {
            channel.says(minute, &format!("Elsewhere {minute}"), json!({}));
        }
        let reply = channel.says(6, "Yes", json!({ "thread": "0.5" }));
        let state = channel.state(&reply, &[]).unwrap();
        assert!(
            state.contains(
                "Earlier messages:\nAkasha: Shall I book the press for Friday?\n\nLAST message:\nMika: Yes"
            ),
            "{state}"
        );
    }

    #[test]
    fn the_model_is_told_every_other_name_the_secretary_goes_by() {
        let channel = Channel::new();
        let own = json!({ "own": "C1/0.5", "by": null, "user_name": "Akasha" });
        let posted = channel.says(0, "Done", own);
        said::learn(&channel.inbox, &posted).unwrap();
        let next = channel.says(1, "Haru-san, and the next one?", json!({}));
        let Shown { state, .. } = channel.shown(&next, &["Haru", "Secretary"]).unwrap();
        assert!(
            state.contains("Akasha is an AI secretary in it, also called Haru or Secretary."),
            "{state}"
        );
        let alone = channel.shown(&next, &[]).unwrap().state;
        assert!(
            alone.contains("Akasha is an AI secretary in it."),
            "{alone}"
        );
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
            ..set(CUT, SAID)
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
        let change = channel.says(2, "It tears", json!({ "kind": "change" }));
        assert_eq!(channel.state(&change, &[]), None);
        let note = item(3, Value::Null);
        assert_eq!(shown(&channel.inbox, &note, &[]).unwrap(), None);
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
        let set = set.triage.prefilter.unwrap();
        let mut model = Server::new(&set);
        let channel = Channel::new();
        let say = |n, text, with| {
            let said = channel.says(n, text, with);
            (said.n, channel.shown(&said, &["Haru"]).unwrap())
        };
        let small_talk = say(0, "今日のランチ美味しかったですね", json!({}));
        let problem = say(
            1,
            "決済 API が 502 を返していて、注文が通りません。誰か見られますか",
            json!({}),
        );
        let anna = || json!({ "channel": "C2", "by": "person", "user_name": "Anna" });
        let mut asks = anna();
        asks["mentions"] = true.into();
        say(
            2,
            "Haru、印刷所に PX-17 の納期を問い合わせてもらえますか",
            asks,
        );
        let own = json!({ "channel": "C2", "own": "C2/3.5", "by": null, "user_name": "Haru" });
        say(3, "印刷所から返信が届きました。", own);
        let follow_up = say(4, "何て言ってました？", anna());
        let numbers = [small_talk.0, problem.0, follow_up.0];
        let prefiltered = prefilter(vec![small_talk, problem, follow_up], &mut model, &set);
        assert_eq!(prefiltered.works, Some(None));
        let way = |n| {
            &prefiltered
                .ways
                .iter()
                .find(|(one, _)| *one == n)
                .unwrap()
                .1
        };
        assert!(matches!(way(numbers[0]), Way::Skipped(_)), "small talk");
        assert!(!matches!(way(numbers[1]), Way::Skipped(_)), "a problem");
        assert_eq!(*way(numbers[2]), Way::Said, "a question to the secretary");
    }
}
