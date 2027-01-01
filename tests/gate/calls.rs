//! What a run calls, and what becomes of it.

use crate::hub::Hub;
use crate::lab::{Lab, until};
use crate::run::Run;
use akasha::inbox::Inbox;
use akasha::records::Job;
use akasha::tasks::{Moment, Tasks};
use akasha_gate::testing::{Next, Posted, Speaker};
use serde_json::{Value, json};
use std::process::Command;

const POST: &str = "studio__message_post";
const READ: &str = "studio__messages_list";

/// The text of what is to go to others, by which it is found on the Desk.
pub const TEXT: &str = "The proofs are dry, all nine.";

fn to_all() -> Value {
    json!({ "to": "#proofs", "text": TEXT })
}

/// Akasha with a run for something the person just said.
pub fn asked() -> (Lab, Run) {
    asked_with("")
}

/// The same with these settings besides.
fn asked_with(settings: &str) -> (Lab, Run) {
    asked_in(Lab::with(settings))
}

/// The same in this one.
pub fn asked_in(lab: Lab) -> (Lab, Run) {
    let words = "Tell them that the proofs are dry.";
    lab.board.say(Speaker::Person, "person", None, words);
    let run = lab.run();
    // Akasha writes that itself, and `Board::next` would hit it.
    until("a line says that it thinks", || {
        (!lab.board.shown().is_empty()).then_some(())
    });
    (lab, run)
}

/// What Gate posted there.
pub fn posted(lab: &Lab, place: &str) -> Vec<Posted> {
    let mut posted = lab.board.posted();
    posted.retain(|one| one.place == place);
    posted
}

/// How Gate says that the call stands.
fn state(answered: &Value) -> &str {
    let state = answered["gate"]["state"].as_str();
    state.unwrap_or_else(|| panic!("{answered}"))
}

/// Asks for something that others would read.
pub fn waits_for_all(run: &Run) -> Value {
    let waits = run.call(POST, to_all());
    assert_eq!(state(&waits), "waiting", "{waits}");
    waits
}

/// How the call stands once it stands so.
pub fn comes_to(run: &Run, asked: &Value, ends: &str) {
    let call = json!({ "call": asked["gate"]["call"] });
    until(ends, || {
        let told = run.call("gate__call", call.clone());
        (told["call"]["state"] == ends).then_some(())
    });
}

#[test]
fn a_run_calls_through_its_proxy_and_what_reaches_others_waits_for_the_person() {
    let (lab, run) = asked();
    let answered = run.call(POST, json!({ "text": "I will." }));
    assert_eq!(state(&answered), "done", "{answered}");
    assert_eq!(posted(&lab, "person")[0].text, "I will.");
    let read = run.call(READ, json!({ "in": "#proofs" }));
    assert_eq!(state(&read), "done", "{read}");

    let waits = waits_for_all(&run);
    let desk = lab.desk();
    let page = desk.open("/").body;
    assert!(
        page.contains("Tell them that the proofs are dry."),
        "{page}"
    );
    assert!(posted(&lab, "#proofs").is_empty());
    let sent = desk.send(&page, &["/actions", TEXT], &[("do", "send")]);
    assert_eq!(sent.status, 303, "{}", sent.body);
    comes_to(&run, &waits, "done");
    let there = posted(&lab, "#proofs");
    assert_eq!(there.len(), 1);
    assert_eq!(there[0].text, TEXT);
    assert!(!desk.open("/").body.contains(TEXT));

    let call = waits["gate"]["call"].as_str().unwrap();
    let ledger = desk.open(&format!("/api/ledger?call={call}")).body;
    for part in ["called", "answered", "done"] {
        assert!(ledger.contains(part), "{part}: {ledger}");
    }
    assert!(!ledger.contains(TEXT), "{ledger}");
    let sent = desk.open("/api/sent").body;
    assert!(sent.contains("#proofs"), "{sent}");
}

/// The rule names the place by its id, which Gate has to find at GitHub.
#[test]
fn what_the_person_lets_pass_from_now_on_passes_on_a_board_and_in_a_repository() {
    let hub = Hub::open();
    let (lab, run) = asked_in(Lab::with_hub("", Some(&hub)));
    let desk = lab.desk();
    let add = |number: u64| {
        json!({ "method": "add_project_item", "owner": "acme", "owner_type": "org",
                "project_number": 1, "item_type": "issue", "item_owner": "acme",
                "item_repo": "press", "issue_number": number })
    };
    let open = |number: u64| {
        json!({ "method": "create", "owner": "acme", "repo": "press",
                "title": format!("Paper {number}") })
    };
    let ways = [
        ("projects_write", "Printing", [add(12), add(13)]),
        ("issue_write", "acme/press", [open(12), open(13)]),
    ];
    let before = desk.answered();
    for (tool, place, given) in ways {
        let name = format!("hub__{tool}");
        let waits = run.call(&name, given[0].clone());
        assert_eq!(state(&waits), "waiting", "{waits}");
        let page = desk.open("/").body;
        let sent = desk.send(
            &page,
            &["/actions", place],
            &[("do", "send"), ("again", "1")],
        );
        assert_eq!(sent.status, 303, "{}", sent.body);
        comes_to(&run, &waits, "done");

        let passes = run.call(&name, given[1].clone());
        assert_eq!(state(&passes), "done", "{passes}");
        assert_eq!(hub.called(tool), given);
        let rules = desk.open("/settings").body;
        assert!(rules.contains(place), "{rules}");
    }
    assert_eq!(desk.answered(), before + 1, "once for the rules in a row");
}

#[test]
fn what_the_person_drops_goes_nowhere() {
    let (lab, run) = asked();
    let waits = waits_for_all(&run);
    let desk = lab.desk();
    let page = desk.open("/").body;
    desk.send(&page, &["/actions", TEXT], &[("do", "drop")]);
    comes_to(&run, &waits, "stopped");
    assert!(posted(&lab, "#proofs").is_empty());
}

/// Nobody but the person can look whether it is there.
#[test]
fn what_may_have_been_done_before_is_done_again_only_by_the_person() {
    let (lab, run) = asked();
    lab.board.next(Next::Lost);
    let own = json!({ "text": "I will." });
    assert_eq!(state(&run.call(POST, own.clone())), "unknown");
    let again = run.call(POST, own);
    assert_eq!(state(&again), "stopped", "{again}");
    assert!(posted(&lab, "person").is_empty());

    let waits = waits_for_all(&run);
    let desk = lab.desk();
    let sends = || {
        let page = desk.open("/").body;
        desk.send(&page, &["/actions", TEXT], &[("do", "send")]);
        page
    };
    until("the person is told that it waits", || {
        (!posted(&lab, "person").is_empty()).then_some(())
    });
    lab.board.next(Next::Lost);
    assert!(!sends().contains("tried before"));
    comes_to(&run, &waits, "unknown");
    let again = waits_for_all(&run);
    assert_ne!(again["gate"]["call"], waits["gate"]["call"]);
    assert!(posted(&lab, "#proofs").is_empty());
    let page = sends();
    assert!(page.contains("The same was tried before"), "{page}");
    comes_to(&run, &again, "done");
    assert_eq!(posted(&lab, "#proofs").len(), 1);
}

/// What waits is still needed, so it goes only once that is over.
#[test]
fn a_text_that_is_still_needed_is_named_where_it_is_erased() {
    let (lab, run) = asked();
    let waits = waits_for_all(&run);
    let call = format!("gate:call:{}", waits["gate"]["call"].as_str().unwrap());
    let desk = lab.desk();
    let erase = desk.open("/erase").body;
    let erased = desk.send(&erase, &["/erase"], &[("do", "remove"), ("id", &call)]);
    let page = erased.body;
    assert!(
        page.contains("Still needed") && page.contains(&call),
        "{page}"
    );
    assert!(!page.contains("Not found"), "{page}");
}

/// Without an answer of the model nobody has decided anything yet.
#[test]
fn what_is_judged_is_taken_back_when_its_run_is_cut_off() {
    let (lab, run) = asked_with("models.gate.kind = \"claude\"\n");
    let desk = lab.desk();
    let ledger = || desk.open("/api/ledger").body;
    std::thread::scope(|scope| {
        // Its proxy ends with it, so nobody answers this one.
        scope.spawn(|| run.is_cut_off_in(POST, to_all()));
        lab.asks_model();
        assert!(!ledger().contains("withdrawn"));
        run.kill();
    });
    until("it is taken back", || {
        ledger().contains("withdrawn").then_some(())
    });
    assert!(!desk.open("/").body.contains(TEXT));
    assert!(posted(&lab, "#proofs").is_empty());
}

#[test]
fn what_comes_of_a_call_after_its_run_ended_reaches_the_conversation() {
    let (lab, run) = asked();
    let mut arguments = to_all();
    arguments["gate"] = json!({ "goes_on": true });
    let waits = run.call(POST, arguments);
    assert_eq!(state(&waits), "waiting", "{waits}");
    run.end();

    let desk = lab.desk();
    let page = desk.open("/").body;
    desk.send(&page, &["/actions", TEXT], &[("do", "send")]);
    let next = lab.run();
    assert_eq!(posted(&lab, "#proofs").len(), 1);
    let (before, items) = (run.conversation(), next.conversation());
    assert_eq!(items.0, before.0);
    let inbox = Inbox::open(&lab.places.inbox()).unwrap();
    let item = inbox.item(items.1[0]).unwrap().unwrap();
    let told = item.change.arrival.unwrap();
    assert_eq!(told["request"], waits["gate"]["call"]);
    assert_eq!(told["state"], "done");
}

#[test]
fn an_action_of_a_task_rests_on_the_words_of_the_conversation_it_came_from() {
    let (lab, run) = asked();
    let inbox = Inbox::open(&lab.places.inbox()).unwrap();
    let flow = inbox.item(run.conversation().1[0]).unwrap().unwrap().flow;
    let add =
        json!({ "title": "Tell them", "why": "It was asked for", "next": "Post it", "flow": flow });
    let Value::Object(add) = add else {
        unreachable!()
    };
    let mut tasks = Tasks::open(&lab.places.tasks()).unwrap();
    tasks.handle("add", add, Moment::current).unwrap();
    run.end();

    let worker = lab.run();
    assert!(matches!(worker.job, Job::Task { .. }), "{:?}", worker.job);
    let waits = waits_for_all(&worker);
    let desk = lab.desk();
    let page = desk.open("/").body;
    let mut forms = page.split("<form ");
    let form = forms.find(|form| form.contains(TEXT)).expect(&page);
    let quoted = "<blockquote>Tell them that the proofs are dry.</blockquote>";
    assert!(form.contains(quoted), "{page}");
    desk.send(&page, &["/actions", TEXT], &[("do", "send")]);
    comes_to(&worker, &waits, "done");
}

#[test]
fn what_passes_until_a_task_ends_is_asked_about_as_soon_as_it_ended() {
    let (lab, run) = asked();
    let mut tasks = Tasks::open(&lab.places.tasks()).unwrap();
    let mut change = |op: &str, request: Value| {
        let Value::Object(request) = request else {
            unreachable!()
        };
        tasks.handle(op, request, Moment::current).unwrap()
    };
    let add = json!({ "title": "Tell them", "why": "It was asked for", "next": "Post it" });
    let task = change("add", add)["task"]["id"].to_string();
    run.end();

    let worker = lab.run();
    assert!(matches!(worker.job, Job::Task { .. }), "{:?}", worker.job);
    let waits = waits_for_all(&worker);
    let desk = lab.desk();
    let page = desk.open("/").body;
    let typed = [("do", "send"), ("again", "task")];
    let sent = desk.send(&page, &["/actions", TEXT], &typed);
    assert_eq!(sent.status, 303, "{}", sent.body);
    comes_to(&worker, &waits, "done");
    let post = |text: &str| {
        let told = worker.call(POST, json!({ "to": "#proofs", "text": text }));
        state(&told).to_owned()
    };
    assert_eq!(post("The covers are dry."), "done");

    let shown = change("show", json!({ "task": task }));
    let drop = json!({ "task": shown["task"]["ref"] });
    change("drop", drop);
    let shown = change("show", json!({ "task": task }));
    change("reopen", json!({ "task": shown["task"]["ref"] }));
    assert_eq!(post("The spines are dry."), "waiting");
    until("nothing passes any more", || {
        let page = desk.open("/settings").body;
        (!page.contains(&format!("until task {task} ends"))).then_some(())
    });
}

/// The keys of the account are made up as well: `4711`.
#[test]
fn nothing_that_is_called_gets_into_the_log() {
    let whole = "calls::a_run_calls_through_its_proxy_and_what_reaches_others_waits_for_the_person";
    let ended = Command::new(std::env::current_exe().unwrap())
        .args([whole, "--exact", "--nocapture"])
        .env("RUST_LOG", "trace")
        .output()
        .unwrap();
    let log = [ended.stdout, ended.stderr].concat();
    let log = String::from_utf8_lossy(&log);
    assert!(ended.status.success() && log.contains(whole), "{log}");
    for hidden in [TEXT, "Tell them", "I will.", "4711", "Bearer"] {
        assert!(!log.contains(hidden), "{hidden}: {log}");
    }
}

/// The board of these tests has no tools for tasks, so that Gate says there
/// are none. Nobody but the run is answered at all.
#[test]
fn a_task_on_a_board_is_asked_for_as_the_run() {
    let tracker = "tasks.tracker = { kind = \"github-project\", account = \"studio\", board = \"Studio\", repository = \"rin/desk\" }";
    let (lab, run) = asked_with(tracker);
    let add = || {
        let output = Command::new(env!("CARGO_BIN_EXE_akasha"))
            .args(["task", "add", "Dry the proofs", "--brief"])
            .env("AKASHA_DIR", lab.places.root())
            .env(
                "AKASHA_GATE_AT",
                format!("http://127.0.0.1:{}/mcp", run.port),
            )
            .output()
            .unwrap();
        let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
        answer["error"]["code"].as_str().unwrap().to_owned()
    };
    assert_eq!(add(), "tracker_failed");
    // Akasha itself reads it as well, and says that it cannot.
    until("the board is told of", || {
        let status = akasha::status::status(&lab.places).unwrap();
        (status.problems.get("board")? == "tracker_failed").then_some(())
    });
    run.stand_by();
    assert_eq!(add(), "tracker_unreachable");
}
