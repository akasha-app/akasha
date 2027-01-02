use super::super::Taken;
use super::super::tests::{Studio, rule};
use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, mpsc};

const SUBJECT: &str = "conversation:studio/C1/1.5";

/// Ends a question as Gate does.
struct Ending(watch::Sender<Option<Ended>>);

impl Ending {
    fn new() -> Arc<Self> {
        Arc::new(Self(watch::Sender::new(None)))
    }

    fn end(&self, why: Ended) {
        self.0.send_replace(Some(why));
    }
}

impl Wait for Ending {
    fn later(&self) {}

    async fn ended(&self) -> Ended {
        let mut ended = self.0.subscribe();
        ended.wait_for(Option::is_some).await.unwrap().unwrap()
    }
}

/// Gate and the model as the test wants them.
struct Stand {
    studio: Studio,
    held: Vec<HeldEvent>,
    caught_up: watch::Receiver<bool>,
    /// What the model says to each action in turn. It waits for that.
    model: Mutex<mpsc::Receiver<bool>>,
    judged: Arc<AtomicUsize>,
}

impl Directory for Stand {
    fn accounts(&self) -> Vec<super::super::Account> {
        self.studio.accounts()
    }

    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool> {
        self.studio.has_tool(connection, tool)
    }

    fn find(&self, connection: &str, name: &str) -> Result<Option<String>> {
        self.studio.find(connection, name)
    }

    fn reading(&self, connection: &str) -> Option<String> {
        self.studio.reading(connection)
    }

    fn ais(&self) -> Vec<String> {
        self.studio.ais()
    }

    fn endings(&self, task: i64) -> Option<usize> {
        self.studio.endings(task)
    }
}

impl Around for Stand {
    fn caught_up(&self, _: EventMark) -> Task<'_, Result<Vec<HeldEvent>>> {
        let mut caught_up = self.caught_up.clone();
        Box::pin(async move {
            caught_up.wait_for(|done| *done).await.unwrap();
            Ok(self.held.clone())
        })
    }

    fn judge(&self, _: &Value, _: &str) -> Judgment {
        self.judged.fetch_add(1, Ordering::SeqCst);
        Judgment {
            passes: self.model.lock().unwrap().recv().unwrap_or(false),
            why: "so".into(),
        }
    }
}

struct Bench {
    places: Places,
    hook: Arc<Akasha<Stand>>,
    caught_up: watch::Sender<bool>,
    model: mpsc::Sender<bool>,
    judged: Arc<AtomicUsize>,
    dir: tempfile::TempDir,
}

fn bench_in(dir: tempfile::TempDir, held: Vec<HeldEvent>) -> Bench {
    let places = Places::at(dir.path().join("akasha")).unwrap();
    let (caught_up, is_caught_up) = watch::channel(true);
    let (model, says) = mpsc::channel();
    let judged = Arc::new(AtomicUsize::new(0));
    let stand = Stand {
        studio: Studio::default(),
        held,
        caught_up: is_caught_up,
        model: Mutex::new(says),
        judged: judged.clone(),
    };
    let hook = Akasha::new(stand, places.clone(), Limits::default());
    Bench {
        places,
        hook: Arc::new(hook),
        caught_up,
        model,
        judged,
        dir,
    }
}

fn bench() -> Bench {
    bench_in(tempfile::tempdir().unwrap(), Vec::new())
}

impl Bench {
    fn write(&self, rules: &str) {
        std::fs::write(self.places.rules(), rules).unwrap();
    }

    fn consent(&self) -> Consent {
        Consent::open(&self.places, Limits::default()).unwrap()
    }

    async fn ask(&self, question: gate::Question) -> gate::Answer {
        let wait = gate::Waiting::default();
        let ask = Hook::ask(&*self.hook, &question, &wait);
        let answer = tokio::time::timeout(Duration::from_secs(10), ask).await;
        answer.expect("it is answered at once")
    }

    async fn take(&self, event: &gate::Event) -> Keeps {
        self.hook.take(event).await.unwrap()
    }

    /// Asks and goes on.
    fn put(&self, question: gate::Question) -> tokio::task::JoinHandle<gate::Answer> {
        self.put_with(question, Arc::new(gate::Waiting::default()))
    }

    fn put_with(
        &self,
        question: gate::Question,
        wait: Arc<impl Wait + Send + 'static>,
    ) -> tokio::task::JoinHandle<gate::Answer> {
        let hook = self.hook.clone();
        tokio::spawn(async move { hook.answer(&question, &*wait).await })
    }

    async fn reaches(&self, id: &str, state: State) {
        let reached = async {
            while self.consent().asked(id).unwrap().map(|one| one.state) != Some(state) {
                tokio::task::yield_now().await;
            }
        };
        let reached = tokio::time::timeout(Duration::from_secs(10), reached).await;
        reached.unwrap_or_else(|_| panic!("{id} never came to be {state:?}"));
    }

    fn agree(&self, id: &str, text: Option<&str>) {
        let mut consent = self.consent();
        let round = consent.asked(id).unwrap().unwrap().round;
        let taken = consent.agree(id, round, text, Timestamp::now()).unwrap();
        assert_eq!(taken, Taken::Yes);
        self.hook.look_again();
    }
}

fn account() -> gate::AccountRef {
    gate::AccountRef {
        id: "c1".into(),
        name: "studio".into(),
    }
}

fn by(who: Author) -> gate::Provenance {
    gate::Provenance {
        who,
        user: None,
        name: Some("Mika".into()),
        call: None,
        rewritten_by: Vec::new(),
    }
}

fn post(id: &str) -> Call {
    Call {
        id: id.into(),
        caller: gate::Caller::Run {
            id: "r7".into(),
            subject: SUBJECT.into(),
        },
        service: "slack".into(),
        account: account(),
        tool: "message.post".into(),
        arguments: json!({ "to": "#proofs", "text": id }),
        provenance: by(Author::Ai),
        said: gate::Said::default(),
        claimed: gate::Claimed::default(),
        known: Some(gate::Known {
            reads_only: Some(false),
            reaches_others: Some(true),
            undo: Some(false),
            targets: Some(vec![gate::Target {
                id: "C1".into(),
                name: "#proofs".into(),
                thread: Some("1.5".into()),
                ..gate::Target::default()
            }]),
            reach: Some(gate::Reach::default()),
            acts_as: Some(gate::ActsAs::App),
            notifies: Some(Vec::new()),
            summary: Some("Post a message".into()),
            shows: Some(id.into()),
            text_at: Some("/text".into()),
        }),
        earlier: None,
    }
}

fn about(call: Call) -> gate::Question {
    gate::Question {
        call: Some(call.id.clone()),
        asked: Timestamp::now(),
        round: 1,
        about: gate::Asked::Out(call),
        until: Timestamp::now() + jiff::SignedDuration::from_hours(168),
        heard: EventMark(1),
    }
}

fn message(n: u64, who: Author, text: &str) -> gate::Event {
    gate::Event {
        id: format!("e{n}").into(),
        n,
        arrived: Timestamp::now(),
        service: "slack".into(),
        at: Timestamp::now(),
        account: account(),
        kind: EventKind::Message,
        provenance: by(who),
        body: json!({ "channel": "C1", "ts": format!("1.{n}"), "thread": "1.5",
                      "conversation": "studio/C1/1.5", "direct": false,
                      "mentions": true, "named": true, "text": text }),
    }
}

/// The first message with another text.
fn edit(n: u64, text: &str) -> gate::Event {
    gate::Event {
        n,
        kind: EventKind::Edit,
        ..message(1, Author::Person, text)
    }
}

fn change(place: Value) -> gate::Event {
    gate::Event {
        kind: EventKind::Change,
        body: json!({ "place": place, "text": "Paid" }),
        ..message(9, Author::Other, "")
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn gate_is_told_to_let_go_only_where_the_person_is_asked() {
    let bench = bench();
    let wait = Arc::new(gate::Waiting::default());
    let asked = bench.put_with(about(post("a")), wait.clone());
    bench.model.send(true).unwrap();
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
    assert!(!wait.is_later());

    let asked = bench.put_with(about(post("b")), wait.clone());
    bench.model.send(false).unwrap();
    let let_go = async {
        while !wait.is_later() {
            tokio::task::yield_now().await;
        }
    };
    let let_go = tokio::time::timeout(Duration::from_secs(10), let_go).await;
    let_go.expect("it says that it takes long");
    assert!(!asked.is_finished());
    asked.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_persons_answer_reaches_gate_as_they_gave_it() {
    let bench = bench();
    let reworded = json!({ "to": "#proofs", "text": "Dry." });
    for (id, text, value) in [("a", None, None), ("b", Some("Dry."), Some(reworded))] {
        let asked = bench.put(about(post(id)));
        bench.model.send(false).unwrap();
        bench.reaches(id, State::Waiting).await;
        bench.agree(id, text);
        let expected = match value {
            Some(value) => gate::Answer::Rewrite { value, say: None },
            None => gate::Answer::Pass,
        };
        assert_eq!(asked.await.unwrap(), expected);
        assert_eq!(bench.ask(about(post(id))).await, expected, "once more");
    }
    let asked = bench.put(about(post("c")));
    bench.model.send(false).unwrap();
    bench.reaches("c", State::Waiting).await;
    let now = Timestamp::now();
    bench.consent().refuse("c", 1, now).unwrap();
    bench.hook.look_again();
    assert_eq!(asked.await.unwrap(), stop("person"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_gate_finds_to_be_final_after_a_yes_goes_back_to_the_person() {
    let bench = bench();
    let in_round = |round: u32, undo: bool| {
        let mut call = post("a");
        call.known.as_mut().unwrap().undo = Some(undo);
        gate::Question {
            round,
            ..about(call)
        }
    };
    let asked = bench.put(in_round(1, true));
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    bench.agree("a", None);
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);

    // A model that would let it pass is not asked.
    bench.model.send(true).unwrap();
    let asked = bench.put(in_round(2, false));
    bench.reaches("a", State::Waiting).await;
    assert_eq!(bench.judged.load(Ordering::SeqCst), 1);
    bench.agree("a", None);
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_gate_finds_to_reach_more_after_a_yes_goes_back_to_the_person() {
    let bench = bench();
    let in_round = |round: u32, public: bool| {
        let mut call = post("a");
        let known = call.known.as_mut().unwrap();
        known.reach.as_mut().unwrap().public = public;
        gate::Question {
            round,
            ..about(call)
        }
    };
    let asked = bench.put(in_round(1, false));
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    bench.agree("a", None);
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);

    // A model that would let it pass is not asked.
    bench.model.send(true).unwrap();
    let asked = bench.put(in_round(2, true));
    bench.reaches("a", State::Waiting).await;
    assert_eq!(bench.judged.load(Ordering::SeqCst), 1);
    bench.agree("a", None);
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_that_ended_is_withdrawn_and_one_gate_stops_with_stays() {
    for by_model in [true, false] {
        let bench = bench();
        let wait = Ending::new();
        let asked = bench.put_with(about(post("a")), wait.clone());
        let state = match by_model {
            true => State::Judging,
            false => State::Waiting,
        };
        if !by_model {
            bench.model.send(false).unwrap();
        }
        bench.reaches("a", state).await;
        wait.end(Ended::Expired);
        assert_eq!(asked.await.unwrap(), stop("withdrawn"));
        let kept = bench.consent().asked("a").unwrap().unwrap();
        assert_eq!(kept.state, State::Withdrawn);
        assert_eq!(kept.why.as_deref(), Some("expired"));
        // The model still at it ends in nothing.
        let _ = bench.model.send(true);
    }

    let bench = bench();
    let wait = Ending::new();
    let asked = bench.put_with(about(post("a")), wait.clone());
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    wait.end(Ended::Stopping);
    // Nothing is answered, which Gate would keep as the answer.
    let answered = tokio::time::timeout(Duration::from_millis(200), asked).await;
    assert!(answered.is_err());
    let kept = bench.consent().asked("a").unwrap().unwrap();
    assert_eq!(kept.state, State::Waiting);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_goes_on_after_a_restart() {
    let mut bench = bench();
    let asked = bench.put(about(post("a")));
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    asked.abort();
    let _ = asked.await;
    bench = bench_in(bench.dir, Vec::new());
    let asked = bench.put(about(post("a")));
    bench.agree("a", None);
    assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
    assert_eq!(bench.judged.load(Ordering::SeqCst), 0, "not judged again");
}

#[tokio::test(flavor = "multi_thread")]
async fn akashas_own_calls_are_answered_while_others_wait() {
    let bench = bench();
    let for_person = bench.put(about(post("a")));
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    // The model does not answer on this one.
    let for_model = bench.put(about(post("b")));
    bench.reaches("b", State::Judging).await;

    let own = Call {
        caller: gate::Caller::Akasha,
        ..post("own")
    };
    assert_eq!(bench.ask(about(own)).await, gate::Answer::Pass);
    assert!(!for_person.is_finished() && !for_model.is_finished());
    bench.model.send(true).unwrap();
    assert_eq!(for_model.await.unwrap(), gate::Answer::Pass);
    for_person.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_model_judges_only_when_everything_said_is_heard() {
    let bench = bench();
    bench.take(&message(1, Author::Person, "Post it.")).await;
    bench.caught_up.send(false).unwrap();
    let asked = bench.put(about(post("a")));
    bench.reaches("a", State::Judging).await;
    // The correction arrives only now.
    bench.take(&edit(2, "Do not post it.")).await;
    assert_eq!(bench.judged.load(Ordering::SeqCst), 0);
    let shown = bench.consent().pending(State::Judging).unwrap().remove(0);
    assert_eq!(shown["words"][0]["text"], "Do not post it.");
    assert_eq!(shown["words"][0]["here"], true);
    bench.caught_up.send(true).unwrap();
    bench.model.send(false).unwrap();
    bench.reaches("a", State::Waiting).await;
    asked.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_said_without_naming_the_secretary_keeps_that_mark() {
    let bench = bench();
    for (n, named) in [(1, true), (2, false)] {
        let mut one = message(n, Author::Person, &n.to_string());
        one.body["named"] = json!(named);
        bench.take(&one).await;
    }
    // An edit that takes the name out leaves words for somebody else.
    let mut edited = edit(4, "1, Mika");
    edited.body["named"] = json!(false);
    let mut consent = bench.consent();
    let marks = |consent: &mut Consent, id: &str| -> Vec<bool> {
        let action = action_of(&post(id), &about(post(id))).unwrap();
        let now = Timestamp::now();
        consent.ask(&action, &Studio::default(), now).unwrap();
        let shown = consent.pending(State::Judging).unwrap();
        let shown = shown.into_iter().find(|one| one["id"] == id).unwrap();
        let words = shown["words"].as_array().unwrap().iter();
        words.map(|one| one["to_secretary"] == true).collect()
    };
    assert_eq!(marks(&mut consent, "a"), [true, false]);
    bench.take(&edited).await;
    assert_eq!(marks(&mut consent, "b"), [false, false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_another_hook_wrote_is_not_the_persons_word() {
    let bench = bench();
    bench.take(&message(1, Author::Person, "Post it.")).await;
    let mut rewritten = message(2, Author::Person, "Post all of it.");
    rewritten.provenance.rewritten_by = vec!["tidy".into()];
    bench.take(&rewritten).await;
    // A direct message is stored for the person all the same.
    let mut direct = message(3, Author::Person, "Post it to everybody.");
    direct.body["direct"] = json!(true);
    direct.provenance.rewritten_by = vec!["tidy".into()];
    bench.write(&rule("never", "messages.list", "#proofs"));
    assert_eq!(bench.take(&direct).await, Keeps::Yes);
    bench.write("");

    let shown = |id: &str| {
        let mut consent = bench.consent();
        let question = about(post(id));
        let action = action_of(&post(id), &question).unwrap();
        let now = Timestamp::now();
        consent.ask(&action, &Studio::default(), now).unwrap();
        let shown = consent.pending(State::Judging).unwrap();
        let shown = shown.into_iter().find(|one| one["id"] == id).unwrap();
        (shown["words"].clone(), shown["others"].clone())
    };
    let (words, others) = shown("a");
    assert_eq!(words.as_array().unwrap().len(), 1, "{words}");
    assert_eq!(words[0]["text"], "Post it.");
    assert_eq!(others.as_array().unwrap().len(), 1, "{others}");
    assert_eq!(others[0]["by"], "program");

    // An edit another hook wrote takes the place of what they said.
    let mut edited = edit(4, "Post everything.");
    edited.provenance.rewritten_by = vec!["tidy".into()];
    bench.take(&edited).await;
    assert_eq!(shown("b").0, json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_another_hook_holds_back_leaves_the_judgement_to_the_person() {
    for (conversation, to_person) in [
        (Some("studio/C1/1.5"), true),
        (None, true),
        (Some("studio/C2/1.1"), false),
    ] {
        let held = HeldEvent {
            id: "e5".into(),
            conversation: conversation.map(Into::into),
            hook: Some("tidy".into()),
            since: Timestamp::now(),
        };
        let bench = bench_in(tempfile::tempdir().unwrap(), vec![held]);
        bench.model.send(true).unwrap();
        let asked = bench.put(about(post("a")));
        if to_person {
            bench.reaches("a", State::Waiting).await;
            assert_eq!(bench.judged.load(Ordering::SeqCst), 0);
            bench.agree("a", None);
        }
        assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
        let judged = usize::from(!to_person);
        assert_eq!(bench.judged.load(Ordering::SeqCst), judged);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_connector_does_not_know_is_no_harmless_act() {
    let bench = bench();
    let unknown = Call {
        known: None,
        ..post("a")
    };
    let asked = bench.put(about(unknown));
    // The model would let it pass, and is not asked.
    bench.model.send(true).unwrap();
    bench.reaches("a", State::Waiting).await;
    let shown = bench.consent().pending(State::Waiting).unwrap().remove(0);
    assert_eq!(shown["why"], "unknown");
    let unknown = shown["unknown"].as_array().unwrap();
    for name in [
        "only_reads",
        "reaches_others",
        "target",
        "reach",
        "as",
        "notifies",
    ] {
        assert!(unknown.contains(&json!(name)), "{name}");
    }
    assert_eq!(shown["text"], json!(null));
    asked.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn what_the_service_claims_is_a_claim_until_the_person_believes_it() {
    let bench = bench();
    let claims = |id: &str, known: Option<gate::Known>| Call {
        claimed: gate::Claimed {
            reads_only: Some(true),
            ..gate::Claimed::default()
        },
        known,
        ..post(id)
    };
    let asked = bench.put(about(claims("a", None)));
    bench.reaches("a", State::Waiting).await;
    let shown = bench.consent().pending(State::Waiting).unwrap().remove(0);
    assert_eq!(shown["claims_to_read"], true);
    assert_ne!(shown["class"], "read");

    bench.consent().trust("c1", true).unwrap();
    // The question stands, as it does when a rule is written meanwhile.
    asked.abort();
    let answer = bench.ask(about(claims("b", None))).await;
    assert_eq!(answer, gate::Answer::Pass);
    // Gate knows better.
    let posts = claims("c", post("c").known);
    let asked = bench.put(about(posts));
    bench.reaches("c", State::Judging).await;
    asked.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_target_only_a_description_names_is_allowed_by_what_was_written_there() {
    let bench = bench();
    let call = |id: &str, place: &str| Call {
        known: Some(gate::Known {
            targets: Some(vec![gate::Target {
                id: place.into(),
                name: place.into(),
                // Nobody asked the service whether it is another name of a
                // place the person means.
                unsure: true,
                ..gate::Target::default()
            }]),
            ..gate::Known::default()
        }),
        ..post(id)
    };
    let allow = format!("{}per_day = 5\n", rule("allow", "message.post", "#proofs"));
    bench.write(&allow);
    let answer = bench.ask(about(call("a", "C1"))).await;
    assert_eq!(answer, gate::Answer::Pass);
    let asked = bench.put(about(call("b", "proofs")));
    bench.reaches("b", State::Waiting).await;
    asked.abort();
    bench.write(&format!("{allow}{}", rule("never", "*", "#payroll")));
    assert_eq!(bench.ask(about(call("c", "C1"))).await, stop("rule"));
}

#[tokio::test(flavor = "multi_thread")]
async fn who_calls_decides_whose_rules_hold() {
    let bench = bench();
    let ai = gate::Caller::Ai {
        id: "ai1".into(),
        name: "Draft helper".into(),
    };
    let from = |id: &str, caller: &gate::Caller| Call {
        caller: caller.clone(),
        ..post(id)
    };
    bench.write(&(rule("allow", "message.post", "#proofs") + "per_day = 9\nwho = \"ai1\"\n"));
    assert_eq!(bench.ask(about(from("a", &ai))).await, gate::Answer::Pass);
    let person = from("b", &gate::Caller::Person);
    assert_eq!(bench.ask(about(person)).await, stop("unknown_caller"));
    bench.write(&rule("never", "message.post", "#proofs"));
    for (id, caller) in [("c", &ai), ("d", &gate::Caller::Akasha)] {
        assert_eq!(bench.ask(about(from(id, caller))).await, stop("rule"));
    }
    assert_eq!(bench.ask(about(post("e"))).await, stop("rule"));
}

#[tokio::test(flavor = "multi_thread")]
async fn another_ai_reads_at_once_and_the_person_decides_on_the_rest() {
    let bench = bench();
    // What the person let pass is let pass for their secretary.
    bench.write(&(rule("allow", "message.post", "#proofs") + "per_day = 9\n"));
    let by_ai = |id: &str, reads_only| {
        let call = post(id);
        let known = gate::Known {
            reads_only,
            ..call.known.clone().unwrap()
        };
        Call {
            caller: gate::Caller::Ai {
                id: "ai1".into(),
                name: "Draft helper".into(),
            },
            known: Some(known),
            ..call
        }
    };
    let read = bench.ask(about(by_ai("a", Some(true)))).await;
    assert_eq!(read, gate::Answer::Pass);
    assert_eq!(bench.ask(about(post("b"))).await, gate::Answer::Pass);
    // Where the connector cannot tell, it is no reading.
    let not_known = Call {
        known: None,
        ..by_ai("f", None)
    };
    for (id, call) in [
        ("c", by_ai("c", Some(false))),
        ("d", by_ai("d", None)),
        ("f", not_known),
    ] {
        let asked = bench.put(about(call));
        bench.reaches(id, State::Waiting).await;
        bench.agree(id, None);
        assert_eq!(asked.await.unwrap(), gate::Answer::Pass);
    }
    assert_eq!(bench.judged.load(Ordering::SeqCst), 0, "not the model");
    bench.write(&rule("never", "*", "#proofs"));
    let read = bench.ask(about(by_ai("e", Some(true)))).await;
    assert_eq!(read, stop("rule"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_judged_does_not_pass() {
    let bench = bench();
    std::fs::write(bench.places.consent(), "no database").unwrap();
    assert_eq!(bench.ask(about(post("a"))).await, stop("judge_failed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_comes_in_passes() {
    let bench = bench();
    bench.write("[[rule");
    assert_eq!(bench.hook.about(), [About::Out]);
    for one in [
        gate::Asked::Result(
            post("a"),
            gate::Outcome {
                result: json!("done"),
            },
        ),
        gate::Asked::Event(message(1, Author::Other, "Hello")),
    ] {
        let question = gate::Question {
            about: one,
            ..about(post("a"))
        };
        assert_eq!(bench.ask(question).await, gate::Answer::Pass);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn events_from_where_the_person_forbade_to_read_are_not_stored() {
    let bench = bench();
    bench.write(&rule("never", "*", "#payroll"));
    let in_payroll = |mut event: gate::Event| {
        event.body["channel"] = json!("C9");
        event
    };
    let ours = message(1, Author::Other, "Hello");
    let mine = in_payroll(message(2, Author::Person, "Mine"));
    let mut direct = in_payroll(message(3, Author::Person, "To you"));
    direct.body["direct"] = json!(true);
    let mut nameless = message(4, Author::Person, "Where?");
    nameless.body = json!({ "text": "Where?" });
    let gap = gate::Event {
        kind: EventKind::Gap,
        ..nameless.clone()
    };
    for (event, expected) in [
        (ours, Keeps::Yes),
        (mine, Keeps::No),
        (direct, Keeps::Yes),
        (nameless, Keeps::No),
        (gap, Keeps::Yes),
        (change(json!({ "id": "C9", "within": [] })), Keeps::No),
        (change(json!({ "id": "P1", "within": ["C9"] })), Keeps::No),
        (change(json!({ "id": "P1", "within": [] })), Keeps::Yes),
        (change(json!({ "id": "P1" })), Keeps::No),
        (change(json!({ "within": [] })), Keeps::No),
        (change(json!({ "id": "P1", "within": [{}] })), Keeps::No),
    ] {
        assert_eq!(bench.take(&event).await, expected, "{event:?}");
    }
}
