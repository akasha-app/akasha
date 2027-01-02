use super::*;

const PROOFS: &str = "C1";

/// A message to `#proofs`, as whoever sends it would describe it.
pub(crate) fn post(id: &str) -> Action {
    Action {
        id: id.into(),
        round: 1,
        caller: Caller::Secretary,
        service: "slack".into(),
        account: "studio".into(),
        connection: "c1".into(),
        tool: "message.post".into(),
        arguments: json!({ "channel": PROOFS, "text": "The proofs are dry." }),
        targets: vec![Target {
            id: PROOFS.into(),
            name: "#proofs".into(),
            ..Target::default()
        }],
        facts: Facts {
            only_reads: Some(false),
            reaches_others: Some(true),
            can_be_undone: Some(false),
        },
        claims_to_read: false,
        reach: Some(Reach {
            kind: "private channel".into(),
            people: 1,
            members: vec!["U2".into()],
            ..Reach::default()
        }),
        notifies: Some(Vec::new()),
        acts_as: Some(ActsAs::App),
        summary: Some("Post a message".into()),
        shows: Some("The proofs are dry.".into()),
        wording: Some("/text".into()),
        subject: "studio/C1/1.5".into(),
        run: Some("7".into()),
        replies_in: Some("studio/C1/1.5".into()),
        reason: None,
        until: None,
        may_have_happened: false,
    }
}

/// The same with another text, so that it is another action.
fn saying(id: &str, text: &str) -> Action {
    Action {
        arguments: json!({ "channel": PROOFS, "text": text }),
        shows: Some(text.into()),
        ..post(id)
    }
}

/// Knows the studio, and the names it was given.
pub(crate) struct Studio {
    names: Vec<(&'static str, &'static str)>,
    tools: Vec<&'static str>,
    /// By connection, what it has not of those.
    without: Vec<(&'static str, &'static str)>,
    /// Nobody can tell which tools there are.
    unlisted: bool,
    /// By name and connection, and whether it was disconnected.
    accounts: Vec<(&'static str, &'static str, bool)>,
    away: bool,
    /// Of every task. None while they are closed.
    endings: Option<usize>,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            names: vec![("#proofs", PROOFS), (PROOFS, PROOFS), ("#payroll", "C9")],
            tools: vec!["message.post", "messages.list"],
            without: Vec::new(),
            unlisted: false,
            accounts: vec![("studio", "c1", false)],
            away: false,
            endings: Some(1),
        }
    }
}

impl Directory for Studio {
    fn accounts(&self) -> Vec<Account> {
        let accounts = self.accounts.iter();
        let account = |(name, connection, ended): &(&str, &str, bool)| Account {
            name: (*name).into(),
            connection: (*connection).into(),
            ended: *ended,
        };
        accounts.map(account).collect()
    }

    fn has_tool(&self, connection: &str, tool: &str) -> Option<bool> {
        let has = self.tools.contains(&tool) && !self.without.contains(&(connection, tool));
        (!self.unlisted).then_some(has)
    }

    fn find(&self, connection: &str, name: &str) -> Result<Option<String>> {
        let is_there = |one: &&(&str, &str, bool)| one.1 == connection && !one.2;
        if self.away || !self.accounts.iter().any(|one| is_there(&one)) {
            return Err(Error::Io(ErrorKind::TimedOut));
        }
        let found = self.names.iter().find(|(known, _)| *known == name);
        Ok(found.map(|(_, id)| (*id).into()))
    }

    fn reading(&self, connection: &str) -> Option<String> {
        let is_there = |one: &(&str, &str, bool)| one.1 == connection && !one.2;
        let there = self.accounts.iter().any(is_there);
        there.then(|| "messages.list".into())
    }

    fn ais(&self) -> Vec<String> {
        vec!["ai1".into()]
    }

    fn endings(&self, _: i64) -> Option<usize> {
        self.endings
    }
}

pub(super) struct Bench {
    _dir: tempfile::TempDir,
    places: Places,
    pub(super) consent: Consent,
    studio: Studio,
    pub(super) now: Timestamp,
}

const ALLOW: &str = r##"
[[rule]]
account = "studio"
action = "message.post"
to = ["#proofs"]
decision = "allow"
per_day = 2
"##;

pub(super) fn by_ai(action: Action) -> Action {
    Action {
        caller: Caller::Ai {
            id: "ai1".into(),
            name: "Draft helper".into(),
        },
        subject: "ai:ai1".into(),
        ..action
    }
}

fn by_akasha(action: Action) -> Action {
    Action {
        caller: Caller::Akasha,
        subject: "akasha".into(),
        ..action
    }
}

fn in_round(round: u32, action: Action) -> Action {
    Action { round, ..action }
}

fn reading(id: &str, place: &str) -> Action {
    Action {
        tool: "messages.list".into(),
        facts: Facts {
            only_reads: Some(true),
            ..Facts::default()
        },
        targets: vec![Target {
            id: place.into(),
            ..Target::default()
        }],
        ..post(id)
    }
}

fn private(id: &str) -> Action {
    Action {
        facts: Facts {
            only_reads: Some(false),
            reaches_others: Some(false),
            can_be_undone: Some(true),
        },
        ..post(id)
    }
}

pub(crate) fn rule(decision: &str, action: &str, to: &str) -> String {
    format!(
        "[[rule]]\naccount = \"studio\"\naction = \"{action}\"\nto = [\"{to}\"]\ndecision = \"{decision}\"\n"
    )
}

pub(crate) fn said(source: &str, by: Origin, text: &str) -> Said {
    Said {
        source: source.into(),
        account: "studio".into(),
        connection: "c1".into(),
        conversation: None,
        target: Some(post("a").targets.remove(0)),
        at: "2027-01-05T09:00:00Z".parse().unwrap(),
        by,
        name: Some("Mika".into()),
        text: text.into(),
        named: true,
    }
}

impl Bench {
    fn read(&mut self, news: &News) {
        let rules = news.rules.as_ref().map(|(mark, _)| mark.as_str());
        self.consent
            .read_news(rules, news.policy.as_deref())
            .unwrap();
    }

    /// The rules in lines where they are news, and whether the policy is.
    fn news(&mut self) -> (Option<Vec<String>>, bool) {
        let news = self.consent.news().unwrap();
        let lines = |rules: Vec<Named>| rules.iter().map(Named::describe).collect();
        (
            news.rules.map(|(_, rules)| lines(rules)),
            news.policy.is_some(),
        )
    }

    pub(super) fn new(rules: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("akasha")).unwrap();
        if !rules.is_empty() {
            std::fs::write(places.rules(), rules).unwrap();
        }
        Self {
            consent: Consent::open(&places, Limits::default()).unwrap(),
            _dir: dir,
            places,
            studio: Studio::default(),
            now: "2027-01-05T10:00:00Z".parse().unwrap(),
        }
    }

    fn write(&self, rules: &str) {
        std::fs::write(self.places.rules(), rules).unwrap();
    }

    fn restart(&mut self) {
        self.consent = Consent::open(&self.places, Limits::default()).unwrap();
    }

    pub(super) fn ask(&mut self, action: &Action) -> Answer {
        self.consent.ask(action, &self.studio, self.now).unwrap()
    }

    fn state(&mut self, id: &str) -> State {
        self.consent.asked(id).unwrap().unwrap().state
    }

    pub(super) fn model(&mut self, id: &str, verdict: Verdict) -> Taken {
        let round = self.consent.asked(id).unwrap().unwrap().round;
        let taken = self.consent.verdict(id, round, verdict, "so", self.now);
        taken.unwrap()
    }

    pub(super) fn agree(&mut self, id: &str, text: Option<&str>) -> Taken {
        let round = self.consent.asked(id).unwrap().unwrap().round;
        self.consent.agree(id, round, text, self.now).unwrap()
    }

    fn later(&mut self, minutes: i64) {
        self.now += SignedDuration::from_mins(minutes);
    }
}

#[test]
fn a_rule_lets_pass_as_many_in_a_day_as_it_says_and_one_that_failed_is_none() {
    let mut bench = Bench::new(ALLOW);
    assert_eq!(bench.ask(&saying("a", "1")), Answer::Pass);
    assert_eq!(bench.ask(&saying("a", "1")), Answer::Pass, "the same again");
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Pass);
    assert_eq!(bench.ask(&saying("c", "3")), Answer::Waiting);
    bench.consent.ended("a", true, bench.now).unwrap();
    assert_eq!(bench.ask(&saying("c", "3")), Answer::Waiting);
    bench.consent.ended("b", false, bench.now).unwrap();
    assert_eq!(bench.ask(&saying("d", "4")), Answer::Pass);
    bench.later(24 * 60 + 1);
    assert_eq!(bench.ask(&saying("e", "5")), Answer::Pass);
}

#[test]
fn what_is_over_waits_for_nobody() {
    let mut bench = Bench::new("");
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    bench.model("a", Verdict::Ask);
    assert_eq!(bench.consent.waiting(bench.now).unwrap().len(), 1);
    bench.consent.ended("a", false, bench.now).unwrap();
    assert!(bench.consent.waiting(bench.now).unwrap().is_empty());
    assert_eq!(bench.agree("a", None), Taken::TooLate);
}

#[test]
fn what_a_rule_forbids_neither_the_model_nor_the_person_lets_pass() {
    let never = rule("never", "*", "#proofs");
    let mut bench = Bench::new(&format!("{ALLOW}{never}"));
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    assert_eq!(bench.model("a", Verdict::Pass), Taken::TooLate);
    assert_eq!(bench.agree("a", None), Taken::TooLate);
    assert_eq!(bench.ask(&post("a")), stop("rule"));

    // Written after they agreed, it holds as well.
    for by_person in [false, true] {
        let mut bench = Bench::new("");
        assert_eq!(bench.ask(&post("a")), Answer::Waiting);
        match by_person {
            true => bench.agree("a", None),
            false => bench.model("a", Verdict::Pass),
        };
        bench.write(&never);
        assert_eq!(bench.ask(&post("a")), stop("rule"));
        assert_eq!(bench.state("a"), State::Refused);
    }
}

#[test]
fn a_rule_that_asks_needs_the_person_and_not_the_model() {
    let ask = rule("ask", "message.post", "#proofs");
    let mut bench = Bench::new(&ask);
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.model("a", Verdict::Pass), Taken::TooLate);
    assert_eq!(bench.agree("a", None), Taken::Yes);
    assert_eq!(bench.ask(&post("a")), Answer::Pass);

    // Written after the model agreed, it takes that back.
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.model("a", Verdict::Pass);
    bench.write(&ask);
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.state("a"), State::Waiting);
}

#[test]
fn nothing_passes_while_the_rules_cannot_be_used() {
    let private = Action {
        facts: Facts {
            only_reads: Some(false),
            reaches_others: Some(false),
            can_be_undone: Some(true),
        },
        ..post("p")
    };
    let reading = Action {
        facts: Facts {
            only_reads: Some(true),
            ..Facts::default()
        },
        ..post("r")
    };
    for rules in [
        "[[rule",
        &rule("never", "message.post", "#nowhere"),
        &rule("never", "*", "#proofs").replace("studio", "cellar"),
        &format!("{}who = \"ai2\"\n", rule("never", "*", "#proofs")),
    ] {
        let mut bench = Bench::new(rules);
        for action in [&post("a"), &private, &reading] {
            assert_eq!(bench.ask(action), stop("rules_unusable"), "{rules}");
        }
    }
    let mut bench = Bench::new(&rule("never", "*", "#payroll"));
    bench.studio.away = true;
    assert_eq!(bench.ask(&private), stop("rules_unreachable"));
    // Once a name is known, the service need not be asked.
    bench.studio.away = false;
    assert_eq!(bench.ask(&private), Answer::Pass);
    bench.studio.away = true;
    assert_eq!(bench.ask(&reading), Answer::Pass);
    // A file nobody can read is no empty file.
    std::fs::remove_file(bench.places.rules()).unwrap();
    std::fs::create_dir(bench.places.rules()).unwrap();
    assert_eq!(bench.ask(&reading), stop("rules_unusable"));
}

#[test]
fn a_rule_keeps_meaning_the_place_it_was_written_for() {
    let mut bench = Bench::new(&rule("never", "*", "#proofs"));
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    // The channel is renamed, and another one takes its name.
    bench.studio.names = vec![("#proofs", "C7")];
    assert_eq!(bench.ask(&post("b")), stop("rule"));
    // Another account under the name of this one has places of its own.
    bench.studio.accounts = vec![("studio", "c2", false)];
    assert_eq!(bench.ask(&post("c")), stop("unknown_account"));
    let other = Action {
        connection: "c2".into(),
        ..post("d")
    };
    assert_eq!(bench.ask(&other), Answer::Waiting);
}

/// The post to that place of another account.
fn post_at(id: &str, (account, connection): (&str, &str), place: &str) -> Action {
    let mut action = post(id);
    action.account = account.into();
    action.connection = connection.into();
    action.targets[0].id = place.into();
    action
}

#[test]
fn a_rule_for_an_account_that_is_gone_stops_nothing_and_holds_for_the_next_one() {
    let mut bench = Bench::new(&rule("never", "*", "#proofs"));
    assert_eq!(bench.ask(&post("a")), stop("rule"));

    bench.studio.accounts = vec![("studio", "c1", true), ("press", "c3", false)];
    bench.studio.names = Vec::new();
    let everywhere = rule("never", "*", "#proofs").replace("studio", "*");
    for rules in [
        everywhere,
        rule("never", "*", "#proofs"),
        rule("ask", "message.post", "#cellar"),
    ] {
        bench.write(&rules);
        let why = bench.consent.flaws(Some(&bench.studio)).unwrap().stops;
        assert_eq!(why, None, "{rules}");
    }
    assert_eq!(
        bench.ask(&post_at("b", ("press", "c3"), PROOFS)),
        Answer::Waiting
    );
    assert_eq!(bench.ask(&post("c")), stop("unknown_account"));

    bench.write(&rule("never", "*", "#proofs"));
    bench.studio.accounts.push(("studio", "c2", false));
    // What it is called there must not be passed over in silence.
    let next = post_at("d", ("studio", "c2"), "C7");
    assert_eq!(bench.ask(&next), stop("rules_unusable"));
    bench.studio.names = vec![("#proofs", "C7")];
    assert_eq!(bench.ask(&next), stop("rule"));
    assert_eq!(
        bench.ask(&post_at("e", ("studio", "c2"), PROOFS)),
        Answer::Waiting
    );
}

#[test]
fn a_rule_whose_action_is_gone_holds_for_all_that_is_done_there() {
    let elsewhere = |id: &str| post_at(id, ("studio", "c1"), "C9");
    let lost = |bench: &mut Bench| bench.consent.flaws(Some(&bench.studio)).unwrap().lost;
    let mut bench = Bench::new(&rule("never", "message.burn", "#proofs"));
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    assert_eq!(bench.ask(&reading("b", PROOFS)), stop("rule"));
    assert_eq!(bench.ask(&elsewhere("c")), Answer::Waiting);
    assert_eq!(lost(&mut bench), [0]);

    bench.write(&rule("ask", "message.burn", "#proofs"));
    assert_eq!(bench.ask(&post("d")), Answer::Waiting);
    let asked = bench.consent.asked("d").unwrap().unwrap();
    assert_eq!(asked.why.as_deref(), Some("rule"));

    // Consent is for the action it names.
    bench.write(&ALLOW.replace("message.post", "message.burn"));
    bench.ask(&saying("e", "Another text"));
    assert_eq!(bench.state("e"), State::Judging);
    assert_eq!(lost(&mut bench), [0]);

    bench.write(&rule("never", "message.burn", "#proofs"));
    bench.studio.tools.push("message.burn");
    bench.ask(&saying("f", "A third text"));
    assert_eq!(bench.state("f"), State::Judging);
    assert!(lost(&mut bench).is_empty());
}

#[test]
fn a_rule_for_every_account_is_lost_only_where_the_action_was() {
    let other = |id: &str, account| {
        let mut action = post_at(id, account, PROOFS);
        action.tool = "message.send".into();
        action
    };
    let (studio, press) = (("studio", "c1"), ("press", "c3"));
    let mut bench = Bench::new(&rule("never", "message.post", "#proofs").replace("studio", "*"));
    bench.studio.accounts.push(("press", "c3", false));
    bench.studio.accounts.push(("garden", "c4", false));
    // One that never had it is no part of what the rule forbids.
    bench.studio.without = vec![("c4", "message.post")];
    let lost = |bench: &mut Bench| bench.consent.flaws(Some(&bench.studio)).unwrap().lost;
    assert!(lost(&mut bench).is_empty());
    assert_eq!(bench.ask(&other("a", press)), Answer::Waiting);

    bench.studio.without.push(("c3", "message.post"));
    bench.restart();
    assert_eq!(lost(&mut bench), [0]);
    assert_eq!(bench.ask(&other("b", press)), stop("rule"));
    assert_eq!(bench.ask(&other("c", studio)), Answer::Waiting);
    assert_eq!(bench.ask(&post("d")), stop("rule"));
    let garden = other("e", ("garden", "c4"));
    assert_eq!(bench.ask(&garden), Answer::Waiting);

    bench.studio.unlisted = true;
    assert_eq!(bench.ask(&other("f", press)), stop("rule"));

    bench.studio.unlisted = false;
    bench.studio.without.pop();
    assert!(lost(&mut bench).is_empty());
}

#[test]
fn another_account_with_the_action_lifts_nothing_where_it_is_gone() {
    let mut bench = Bench::new(&rule("never", "message.burn", "#proofs").replace("studio", "*"));
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    bench.studio.accounts.push(("press", "c3", false));
    bench.studio.tools.push("message.burn");
    bench.studio.without = vec![("c1", "message.burn")];
    assert_eq!(bench.ask(&post("b")), stop("rule"));
}

#[test]
fn what_a_lost_rule_may_have_kept_back_is_neither_stored_nor_lost() {
    let mut bench = Bench::new("");
    let now = bench.now;
    let one = said("1", Origin::Person, "Post it.");
    bench.consent.hear("task:4", &one, now).unwrap();
    let burn = rule("never", "message.burn", "#proofs");
    bench.write(&burn);
    let keeps = |bench: &mut Bench| {
        bench
            .consent
            .keeps(&one.place(), &bench.studio, now)
            .unwrap()
    };
    assert_eq!(keeps(&mut bench), Keeps::NotKnown);
    let action = Action {
        subject: "task:4".into(),
        ..post_at("a", ("studio", "c1"), "C9")
    };
    assert_eq!(bench.ask(&action), Answer::Waiting);
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    assert_eq!(shown["words"].as_array().unwrap().len(), 1);
    // Another rule leaves no doubt.
    for rules in [
        burn.clone() + &rule("never", "messages.list", "#proofs"),
        rule("never", "messages.list", "#proofs") + &burn,
    ] {
        bench.write(&rules);
        assert_eq!(keeps(&mut bench), Keeps::No);
    }
}

#[test]
fn reading_is_kept_back_by_a_rule_and_waits_for_nobody() {
    let reading = |to: Option<&str>| Action {
        tool: "messages.list".into(),
        facts: Facts {
            only_reads: Some(true),
            ..Facts::default()
        },
        targets: to
            .map(|id| Target {
                id: id.into(),
                ..Target::default()
            })
            .into_iter()
            .collect(),
        ..post("r")
    };
    for decision in ["ask", "never"] {
        let mut bench = Bench::new(&rule(decision, "messages.list", "#payroll"));
        assert_eq!(bench.ask(&reading(Some("C9"))), stop("rule"));
        assert_eq!(bench.ask(&reading(Some(PROOFS))), Answer::Pass);
        assert_eq!(bench.ask(&reading(None)), stop("rule"), "it can be there");
    }
}

#[test]
fn only_what_is_known_to_be_harmless_passes_unasked() {
    let facts = |only_reads, reaches_others, can_be_undone| Facts {
        only_reads,
        reaches_others,
        can_be_undone,
    };
    for (facts, answer) in [
        (facts(Some(false), Some(false), Some(true)), Answer::Pass),
        (facts(Some(false), Some(false), None), Answer::Waiting),
        (facts(Some(false), None, Some(true)), Answer::Waiting),
        (facts(None, None, None), Answer::Waiting),
    ] {
        let mut bench = Bench::new("");
        let action = Action { facts, ..post("a") };
        assert_eq!(bench.ask(&action), answer, "{facts:?}");
    }
}

#[test]
fn a_yes_ends_where_nobody_can_say_any_more_what_it_does() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    assert_eq!(bench.agree("a", None), Taken::Yes);
    let facts = Facts::default();
    let unknown = Action { facts, ..post("a") };
    assert_eq!(bench.ask(&unknown), Answer::Waiting);
}

#[test]
fn the_persons_text_takes_the_place_of_the_first() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    assert_eq!(bench.agree("a", Some("They are dry.")), Taken::Yes);
    let expected = Answer::Rewrite {
        arguments: json!({ "channel": PROOFS, "text": "They are dry." }),
    };
    assert_eq!(bench.ask(&post("a")), expected);
    bench.restart();
    assert_eq!(bench.ask(&post("a")), expected, "asked once more");

    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", Some("The proofs are dry."));
    assert_eq!(bench.ask(&post("a")), Answer::Pass, "it is the same text");

    let fixed = Action {
        wording: None,
        ..post("a")
    };
    // What is there may be no text.
    let whole = Action {
        wording: Some(String::new()),
        ..post("b")
    };
    for action in [fixed, whole] {
        let mut bench = Bench::new("");
        bench.ask(&action);
        let now = bench.now;
        let refused = bench.consent.agree(&action.id, 1, Some("Other"), now);
        assert!(matches!(refused, Err(Error::Malformed(_))));
        assert_eq!(bench.ask(&action), Answer::Waiting);
    }
}

/// An issue, of which more is shown than the text that can be changed.
pub(crate) fn issue(id: &str) -> Action {
    Action {
        tool: "issue_write".into(),
        arguments: json!({ "title": "Paper", "body": "Order 90 g." }),
        shows: Some("title: Paper\nbody: Order 90 g.".into()),
        wording: Some("/body".into()),
        ..post(id)
    }
}

#[test]
fn a_text_that_is_changed_hides_nothing_of_what_goes_with_it() {
    let mut bench = Bench::new("");
    bench.ask(&issue("a"));
    bench.agree("a", Some("Order 80 g."));
    let expected = Answer::Rewrite {
        arguments: json!({ "title": "Paper", "body": "Order 80 g." }),
    };
    assert_eq!(bench.ask(&issue("a")), expected);

    // More people see it by now, so the person is asked about their text again,
    // which can be all that was shown before.
    let all = issue("b").shows.unwrap();
    for text in ["Order 80 g.", &all] {
        let mut bench = Bench::new("");
        bench.ask(&issue("b"));
        bench.agree("b", Some(text));
        let mut wider = issue("b");
        wider.reach.as_mut().unwrap().public = true;
        let now = "Now called: Card\ntitle: Paper\nbody: Order 90 g.";
        wider.shows = Some(now.into());
        assert_eq!(bench.ask(&wider), Answer::Waiting);
        let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
        assert_eq!(shown["text"], text);
        assert_eq!(shown["shows"], now);
        assert_eq!(shown["changed"], true);
    }
}

#[test]
fn what_waits_survives_a_restart_and_is_settled_once() {
    let mut bench = Bench::new("");
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.model("a", Verdict::Ask), Taken::Yes);
    bench.restart();
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    let shown = bench.consent.pending(State::Waiting).unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0]["doubt"], "so", "the person learns why");
    assert_eq!(bench.agree("a", None), Taken::Yes);
    let now = bench.now;
    assert_eq!(bench.consent.refuse("a", 1, now).unwrap(), Taken::TooLate);
    bench.restart();
    assert_eq!(bench.ask(&post("a")), Answer::Pass);
    assert_eq!(bench.agree("a", Some("Other")), Taken::TooLate);
    assert_eq!(bench.ask(&post("a")), Answer::Pass);

    let other = bench
        .consent
        .ask(&saying("a", "Something else"), &bench.studio, now);
    assert!(matches!(other, Err(Error::Malformed(_))));
}

#[test]
fn an_answer_counts_only_for_what_was_seen() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", Some("They are dry."));
    // Somebody joined the channel before it went out.
    let mut grown = post("a");
    grown.reach.as_mut().unwrap().members.push("U3".into());
    assert_eq!(bench.ask(&grown), Answer::Waiting);
    let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
    assert_eq!(shown["why"], "it_changed");
    assert_eq!(shown["shows"], "They are dry.", "their text stays");
    let now = bench.now;
    let stale = bench.consent.agree("a", 1, None, now).unwrap();
    assert_eq!(stale, Taken::Stale);
    assert_eq!(bench.agree("a", None), Taken::Yes);
    let arguments = json!({ "channel": PROOFS, "text": "They are dry." });
    assert_eq!(bench.ask(&grown), Answer::Rewrite { arguments });

    for change in [
        |action: &mut Action| action.reach = None,
        |action: &mut Action| action.acts_as = Some(ActsAs::Person),
        |action: &mut Action| action.notifies = Some(vec!["U4".into()]),
        |action: &mut Action| action.notifies = None,
        |action: &mut Action| action.shows = Some("Something else".into()),
    ] {
        let mut bench = Bench::new("");
        bench.ask(&post("a"));
        bench.agree("a", None);
        let mut action = post("a");
        change(&mut action);
        assert_eq!(bench.ask(&action), Answer::Waiting);
    }
}

#[test]
fn nobody_answering_ends_in_no() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.later(2);
    assert_eq!(bench.consent.tidy(bench.now).unwrap(), ["a"]);
    assert_eq!(
        bench.state("a"),
        State::Waiting,
        "the model said nothing in time"
    );
    bench.later(72 * 60);
    assert_eq!(bench.agree("a", None), Taken::TooLate);
    assert_eq!(bench.ask(&post("a")), stop("expired"));

    // Agreed to too early, it is of no use any more.
    let brief = Action {
        until: Some(bench.now + SignedDuration::from_mins(5)),
        ..post("b")
    };
    bench.ask(&brief);
    bench.agree("b", None);
    bench.later(5);
    assert_eq!(bench.ask(&brief), stop("expired"));
}

#[test]
fn what_the_person_refused_is_not_asked_again_until_they_lift_it() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    let now = bench.now;
    assert_eq!(bench.consent.refuse("a", 1, now).unwrap(), Taken::Yes);
    assert_eq!(bench.ask(&post("a")), stop("person"));
    assert_eq!(bench.ask(&post("b")), stop("refused_before"));
    let elsewhere = Action {
        subject: "task:4".into(),
        ..post("c")
    };
    assert_eq!(bench.ask(&elsewhere), Answer::Waiting);
    // A rule that allows does not lift it either.
    bench.write(ALLOW);
    assert_eq!(bench.ask(&post("d")), stop("refused_before"));
    bench.write("");
    assert!(bench.consent.lift("b", now).unwrap());
    assert!(!bench.consent.lift("b", now).unwrap());
    assert_eq!(bench.ask(&post("e")), Answer::Waiting);

    // That of the model holds for the one action alone.
    bench.model("e", Verdict::Refuse);
    assert_eq!(bench.ask(&post("e")), stop("model"));
    assert_eq!(bench.ask(&post("f")), Answer::Waiting);
}

#[test]
fn the_same_is_not_asked_twice_and_work_leaves_room_for_others() {
    let mut bench = Bench::new("");
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.ask(&post("b")), stop("already_waiting"));
    for at in 1..15 {
        let action = saying(&format!("m{at}"), &at.to_string());
        assert_eq!(bench.ask(&action), Answer::Waiting);
    }
    assert_eq!(bench.ask(&saying("x", "x")), stop("too_many_waiting"));
    let elsewhere = Action {
        subject: "task:4".into(),
        ..saying("y", "y")
    };
    assert_eq!(bench.ask(&elsewhere), Answer::Waiting);
    let now = bench.now;
    let other = bench.consent.withdraw("task:4", ("a", 1), None, now);
    assert!(matches!(other, Err(Error::Unknown(_))));
    let mut withdraw = |round| {
        let withdrawn = bench
            .consent
            .withdraw("studio/C1/1.5", ("a", round), None, now);
        withdrawn.unwrap()
    };
    assert!(!withdraw(2), "another round");
    assert!(withdraw(1));
    assert_eq!(bench.ask(&post("a")), stop("withdrawn"));
    assert_eq!(bench.ask(&post("b")), Answer::Waiting);
}

#[test]
fn what_may_have_happened_is_the_persons_to_repeat() {
    let mut bench = Bench::new(ALLOW);
    let unsure = Action {
        may_have_happened: true,
        ..post("a")
    };
    assert_eq!(bench.ask(&unsure), Answer::Waiting);
    assert_eq!(bench.model("a", Verdict::Pass), Taken::TooLate);
    assert_eq!(bench.agree("a", None), Taken::Yes);
    assert_eq!(bench.ask(&unsure), Answer::Pass);
}

#[test]
fn do_not_ask_again_is_a_rule_of_the_persons() {
    let mut bench = Bench::new("# Mine\n");
    bench.ask(&post("a"));
    let now = bench.now;
    let written = bench
        .consent
        .allow_always("a", 1, None, &bench.studio, now)
        .unwrap();
    assert_eq!(written.to, [PROOFS]);
    let shown = bench.consent.rules_named().unwrap();
    let lines: Vec<String> = shown.iter().map(Named::describe).collect();
    let line = format!("allow message.post to {PROOFS} (#proofs) on studio, 1 in a day");
    assert_eq!(lines, [line]);
    let text = std::fs::read_to_string(bench.places.rules()).unwrap();
    assert!(text.starts_with("# Mine\n"), "{text}");
    bench.restart();
    assert_eq!(bench.ask(&saying("b", "Dry again.")), Answer::Pass);
    assert_eq!(bench.ask(&saying("c", "And again.")), Answer::Waiting);

    // It would not hold beside a stricter one, and nothing is written.
    let ask = rule("ask", "*", "#proofs");
    let mut bench = Bench::new(&ask);
    bench.ask(&post("a"));
    let refused = bench.consent.allow_always("a", 1, None, &bench.studio, now);
    assert!(matches!(refused, Err(Error::Malformed(_))));
    let kept = std::fs::read_to_string(bench.places.rules()).unwrap();
    assert_eq!(kept, ask);
}

/// The same for a task, as its run asks.
fn for_task(task: i64, action: Action) -> Action {
    Action {
        subject: format!("task:{task}"),
        replies_in: None,
        ..action
    }
}

/// With the like of an action for task 4 let pass so many times a day.
fn granted(per_day: u32) -> Bench {
    let mut bench = Bench::new("");
    bench.ask(&for_task(4, post("a")));
    let now = bench.now;
    let given = (bench.consent).allow_for_task("a", per_day, &bench.studio, now);
    let line =
        format!("allow message.post to #proofs on studio until task 4 ends, {per_day} in a day");
    assert_eq!(given.unwrap().describe(), line);
    bench
}

#[test]
fn the_like_passes_for_one_task_alone_and_so_many_times_a_day() {
    let mut bench = granted(2);
    bench.restart();
    let said = |id: &str, task: i64| for_task(task, saying(id, id));
    assert_eq!(bench.ask(&said("b", 4)), Answer::Pass);
    assert_eq!(bench.ask(&said("c", 5)), Answer::Waiting, "another task");
    assert_eq!(bench.ask(&saying("d", "d")), Answer::Waiting, "no task");
    let elsewhere = Action {
        targets: vec![Target {
            id: "C9".into(),
            name: "#payroll".into(),
            ..Target::default()
        }],
        ..said("e", 4)
    };
    assert_eq!(bench.ask(&elsewhere), Answer::Waiting, "another place");
    let nowhere = Action {
        targets: Vec::new(),
        ..said("f", 4)
    };
    assert_eq!(bench.ask(&nowhere), Answer::Waiting, "nobody knows where");
    let other = Action {
        tool: "messages.list".into(),
        ..said("g", 4)
    };
    assert_eq!(bench.ask(&other), Answer::Waiting, "another tool");
    assert_eq!(bench.ask(&by_ai(said("h", 4))), Answer::Waiting, "an AI");
    assert_eq!(bench.ask(&said("i", 4)), Answer::Pass);
    assert_eq!(bench.ask(&said("j", 4)), Answer::Waiting, "used up");
}

#[test]
fn what_passes_for_a_task_ends_with_it_and_when_the_person_takes_it_back() {
    let said = |id: &str| for_task(4, saying(id, id));
    let mut bench = granted(9);
    bench.studio.endings = None;
    assert_eq!(bench.ask(&said("b")), Answer::Waiting, "the task ended");
    bench.studio.endings = Some(2);
    assert_eq!(bench.ask(&said("c")), Answer::Waiting, "opened again");
    bench.ask(&said("d"));
    let now = bench.now;
    (bench.consent)
        .allow_for_task("d", 9, &bench.studio, now)
        .unwrap();
    assert_eq!(bench.ask(&said("e")), Answer::Pass);

    let mut bench = granted(9);
    bench.consent.end_task(5).unwrap();
    assert_eq!(bench.ask(&said("b")), Answer::Pass);
    bench.consent.end_task(4).unwrap();
    assert_eq!(bench.ask(&said("c")), Answer::Waiting);

    let mut bench = granted(9);
    let given = bench.consent.granted().unwrap().remove(0);
    assert_eq!((given.task, given.to[0].name.as_str()), (4, "#proofs"));
    assert!(bench.consent.take_back(given.id).unwrap());
    assert!(!bench.consent.take_back(given.id).unwrap());
    assert_eq!(bench.ask(&said("b")), Answer::Waiting);
}

#[test]
fn the_place_something_passes_to_for_a_task_is_found_where_it_is_erased() {
    let mut bench = granted(9);
    bench.consent.erase_action("a", bench.now).unwrap();
    assert_eq!(bench.consent.find("#proofs").unwrap(), ["granted:1"]);
    assert!(bench.consent.take_back(1).unwrap());
    assert!(bench.consent.find("#proofs").unwrap().is_empty());
}

#[test]
fn a_rule_that_asks_or_forbids_holds_against_what_passes_for_a_task() {
    let said = |id: &str| for_task(4, saying(id, id));
    let mut bench = granted(9);
    bench.write(&rule("ask", "message.post", "#proofs"));
    assert_eq!(bench.ask(&said("b")), Answer::Waiting);
    let now = bench.now;
    let refused = (bench.consent).allow_for_task("b", 9, &bench.studio, now);
    assert!(matches!(refused, Err(Error::Malformed(_))));
    bench.write(&rule("never", "message.post", "#proofs"));
    assert_eq!(bench.ask(&said("c")), stop("rule"));
}

#[test]
fn what_is_looked_at_each_time_never_passes_for_a_task() {
    let hidden = saying("b", "Dry\u{202E}.");
    let last = Action {
        facts: Facts {
            only_reads: Some(false),
            reaches_others: Some(false),
            can_be_undone: Some(false),
        },
        ..saying("b", "Gone.")
    };
    let another = by_ai(saying("b", "Dry."));
    for action in [hidden, last, another] {
        let action = for_task(4, action);
        let mut bench = granted(9);
        assert_eq!(bench.ask(&action), Answer::Waiting, "{action:?}");
        let now = bench.now;
        let refused = (bench.consent).allow_for_task("b", 9, &bench.studio, now);
        assert!(matches!(refused, Err(Error::Malformed(_))), "{action:?}");
        let waiting = bench.consent.pending(State::Judging).unwrap();
        let waiting = [waiting, bench.consent.pending(State::Waiting).unwrap()].concat();
        let shown = waiting.iter().find(|one| one["id"] == "b").unwrap();
        assert!(shown["task"].is_null());
    }
}

#[test]
fn a_tool_whose_target_nobody_knows_passes_for_a_task_as_well() {
    let mut bench = Bench::new("");
    bench.ask(&for_task(4, unknown("a", "1")));
    let now = bench.now;
    let shown = bench.consent.pending(State::Waiting).unwrap();
    assert_eq!(shown[0]["task"], 4);
    (bench.consent)
        .allow_for_task("a", 1, &bench.studio, now)
        .unwrap();
    assert_eq!(bench.ask(&for_task(4, unknown("b", "2"))), Answer::Pass);
    assert_eq!(
        bench.ask(&for_task(4, unknown("c", "3"))),
        Answer::Waiting,
        "used up"
    );
}

/// What nobody knows anything of, as a server of tools may offer it.
fn unknown(id: &str, text: &str) -> Action {
    Action {
        targets: Vec::new(),
        facts: Facts::default(),
        reach: None,
        ..saying(id, text)
    }
}

#[test]
fn a_tool_whose_target_nobody_knows_is_allowed_for_itself_so_many_times_a_day() {
    let mut bench = Bench::new("");
    bench.ask(&unknown("a", "1"));
    let now = bench.now;
    let written = (bench.consent).allow_always("a", 2, None, &bench.studio, now);
    let line = "allow message.post to targets nobody knows on studio, 2 in a day";
    assert_eq!(written.unwrap().describe(), line);
    bench.restart();
    let rules = bench.consent.rules_written().unwrap();
    assert_eq!(rules[0].describe(), line);

    assert_eq!(bench.ask(&unknown("b", "2")), Answer::Pass);
    assert_eq!(bench.ask(&unknown("c", "3")), Answer::Pass);
    assert_eq!(bench.ask(&unknown("d", "4")), Answer::Waiting, "used up");
    bench.later(24 * 60 + 1);
    let other = Action {
        tool: "messages.list".into(),
        ..unknown("e", "5")
    };
    assert_eq!(bench.ask(&other), Answer::Waiting, "another tool");
    let known = Action {
        facts: Facts::default(),
        ..saying("f", "6")
    };
    assert_eq!(bench.ask(&known), Answer::Waiting, "its target is known");
    assert_eq!(bench.ask(&unknown("g", "7")), Answer::Pass);
}

#[test]
fn what_forbids_or_asks_holds_against_a_rule_for_unknown_targets() {
    let allow = "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\nunknown_target = true\ndecision = \"allow\"\nper_day = 2\n";
    // Where it goes nobody knows, so it can go there.
    let never = rule("never", "*", "#payroll");
    let mut bench = Bench::new(&format!("{allow}{never}"));
    assert_eq!(bench.ask(&unknown("a", "1")), stop("rule"));
    let ask = rule("ask", "*", "#payroll");
    let mut bench = Bench::new(&format!("{allow}{ask}"));
    assert_eq!(bench.ask(&unknown("a", "1")), Answer::Waiting);
}

fn settle(
    bench: &mut Bench,
    tool: &str,
    to: Option<(Decision, Option<u32>)>,
    is_signed: bool,
) -> Result<bool> {
    let now = bench.now;
    let about = ("studio", tool);
    (bench.consent).settle_tool(about, to, is_signed, Some(&bench.studio), now)
}

const TWENTY: Option<(Decision, Option<u32>)> = Some((Decision::Allow, Some(20)));
const ASK_IT: Option<(Decision, Option<u32>)> = Some((Decision::Ask, None));
const FORBID: Option<(Decision, Option<u32>)> = Some((Decision::Never, None));

#[test]
fn a_tool_is_settled_for_itself_and_the_last_word_counts() {
    let mut bench = Bench::new("");
    let post = "message.post";
    assert!(settle(&mut bench, post, TWENTY, true).unwrap());
    assert_eq!(bench.ask(&unknown("a", "1")), Answer::Pass);
    assert!(settle(&mut bench, post, ASK_IT, false).unwrap());
    assert_eq!(bench.ask(&unknown("b", "2")), Answer::Waiting);
    assert!(settle(&mut bench, post, FORBID, false).unwrap());
    assert_eq!(bench.ask(&unknown("c", "3")), stop("rule"));
    assert_eq!(bench.ask(&saying("d", "4")), stop("rule"), "wherever");
    assert_eq!(bench.consent.rules_written().unwrap().len(), 1);
    assert!(settle(&mut bench, post, None, true).unwrap());
    assert_eq!(bench.consent.rules_written().unwrap(), []);
    assert_eq!(bench.ask(&unknown("e", "5")), Answer::Waiting);
}

#[test]
fn to_settle_a_tool_takes_a_signature_where_less_is_asked_and_only_there() {
    let states = [TWENTY, None, ASK_IT, FORBID];
    for (at, from) in states.into_iter().enumerate() {
        for (place, to) in states.into_iter().enumerate() {
            let mut bench = Bench::new("");
            assert!(settle(&mut bench, "message.post", from, true).unwrap());
            let before = bench.consent.rules_written().unwrap();
            let is_wider = to == TWENTY || place < at || from == TWENTY && to.is_none();
            let done = settle(&mut bench, "message.post", to, false).unwrap();
            assert_eq!(done, !is_wider, "{from:?} to {to:?}");
            let after = bench.consent.rules_written().unwrap();
            assert!(done || after == before, "{from:?} to {to:?}");
        }
    }
}

#[test]
fn a_consent_that_holds_back_a_larger_one_is_not_taken_back_by_a_login_alone() {
    let other = "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\nunknown_target = true\ndecision = \"allow\"\nper_day = 100\nwho = \"secretary\"\n";
    let mut bench = Bench::new(other);
    let one = Some((Decision::Allow, Some(1)));
    assert!(settle(&mut bench, "message.post", one, true).unwrap());
    assert_eq!(bench.ask(&unknown("a", "1")), Answer::Pass);
    assert_eq!(bench.ask(&unknown("b", "2")), Answer::Waiting);
    assert!(!settle(&mut bench, "message.post", None, false).unwrap());
    assert_eq!(bench.ask(&unknown("c", "3")), Answer::Waiting);
    assert!(settle(&mut bench, "message.post", ASK_IT, false).unwrap());
    assert_eq!(bench.ask(&unknown("d", "4")), Answer::Waiting);
}

#[test]
fn a_rule_that_came_meanwhile_is_not_written_over() {
    let mut bench = Bench::new("");
    let before = bench.consent.rules_text().unwrap();
    assert!(settle(&mut bench, "messages.list", FORBID, false).unwrap());
    let there = bench.consent.rules_text().unwrap();
    let after = rule("ask", "message.post", "*");
    assert!(bench.consent.rewrite_rules(&before, &after).is_err());
    assert_eq!(bench.consent.rules_text().unwrap(), there);
    bench.consent.rewrite_rules(&there, &after).unwrap();
    assert_eq!(bench.consent.rules_text().unwrap(), after);
}

#[test]
fn settling_a_tool_leaves_every_other_rule_as_it_was() {
    let others = [
        rule("never", "message.post", "#payroll"),
        rule("ask", "messages.list", "*"),
        format!("{}until = 2999-01-01\n", rule("ask", "message.post", "*")),
        format!("{}who = \"ai1\"\n", rule("never", "message.post", "*")),
    ];
    let own = rule("never", "message.post", "*");
    let text = format!(
        "# Mine\n\n{}\n{own}\n{}\n{}\n{}\n{own}",
        others[0], others[1], others[2], others[3]
    );
    let mut bench = Bench::new(&text);
    assert!(settle(&mut bench, "message.post", None, true).unwrap());
    let left = bench.consent.rules_written().unwrap();
    assert_eq!(left, rules::parse(&others.join("\n")).unwrap());
    assert!(bench.consent.rules_text().unwrap().starts_with("# Mine\n"));
}

#[test]
fn a_tool_is_not_allowed_in_vain_and_no_rule_grows_beyond_it() {
    let broad = rule("never", "*", "*");
    for other in [&broad, &rule("ask", "*", "#payroll")] {
        let mut bench = Bench::new(other);
        assert!(settle(&mut bench, "message.post", TWENTY, true).is_err());
        assert_eq!(bench.consent.rules_text().unwrap(), *other);
    }
    let mut bench = Bench::new(&broad);
    for to in [None, ASK_IT, FORBID] {
        assert!(settle(&mut bench, "*", to, true).is_err(), "{to:?}");
    }
    assert_eq!(bench.consent.rules_text().unwrap(), broad);
    let mut bench = Bench::new("");
    for to in [
        Some((Decision::Allow, None)),
        Some((Decision::Allow, Some(0))),
        Some((Decision::Never, Some(1))),
    ] {
        assert!(settle(&mut bench, "message.post", to, true).is_err());
    }
    let now = bench.now;
    let about = ("studio", "message.post");
    let away = bench.consent.settle_tool(about, TWENTY, true, None, now);
    assert!(away.is_err());
    assert_eq!(bench.consent.rules_text().unwrap(), "");
}

#[test]
fn what_the_rules_say_of_a_tool_is_told_apart_from_what_the_broader_ones_do() {
    let now = "2027-01-01T10:00:00Z".parse().unwrap();
    let of = |text: &str| {
        let rules = rules::parse(text).unwrap();
        let found = OfTool::find(&rules, "studio", "message.post", now);
        (found.own.map(|rule| rule.decision), found.others)
    };
    let (ask, never) = (Some(Decision::Ask), Some(Decision::Never));
    let own = rule("ask", "message.post", "*");
    let all = rule("never", "*", "*");
    assert_eq!(of(""), (None, None));
    assert_eq!(of(&format!("{all}{own}")), (ask, never));
    assert_eq!(of(&all.replace("\"studio\"", "\"*\"")), (None, never));
    for elsewhere in [
        rule("never", "*", "#payroll"),
        rule("never", "messages.list", "*"),
        all.replace("studio", "other"),
        format!("{all}who = \"ai1\"\n"),
        format!("{all}until = 2000-01-01\n"),
    ] {
        assert_eq!(of(&elsewhere), (None, None), "{elsewhere}");
    }
}

#[test]
fn of_several_consents_for_a_tool_the_smallest_number_is_told() {
    let now = "2027-01-01T10:00:00Z".parse().unwrap();
    let allow = |most: u32| {
        format!(
            "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\nunknown_target = true\ndecision = \"allow\"\nper_day = {most}\n"
        )
    };
    for text in [allow(1) + &allow(100), allow(100) + &allow(1)] {
        let rules = rules::parse(&text).unwrap();
        let found = OfTool::find(&rules, "studio", "message.post", now);
        assert_eq!(found.own.unwrap().per_day, Some(1));
        let mut bench = Bench::new(&text);
        assert_eq!(bench.ask(&unknown("a", "1")), Answer::Pass);
        assert_eq!(bench.ask(&unknown("b", "2")), Answer::Waiting);
    }
}

#[test]
fn a_target_without_an_id_is_counted_as_one_nobody_knows() {
    let text = "[[rule]]\naccount = \"studio\"\naction = \"message.post\"\nunknown_target = true\ndecision = \"allow\"\nper_day = 1\n";
    let mut bench = Bench::new(text);
    let somewhere = |id: &str, text: &str| Action {
        targets: vec![Target::default()],
        ..unknown(id, text)
    };
    assert_eq!(bench.ask(&somewhere("a", "1")), Answer::Pass);
    assert_eq!(bench.ask(&somewhere("b", "2")), Answer::Waiting);
    assert_eq!(bench.ask(&unknown("c", "3")), Answer::Waiting);
}

#[test]
fn a_target_nobody_knows_is_counted_beside_one_that_is_known() {
    let rule = |to: &str, most: u32| {
        let of = "account = \"studio\"\naction = \"message.post\"";
        format!("[[rule]]\n{of}\n{to}\ndecision = \"allow\"\nper_day = {most}\n")
    };
    let rules = [
        rule("to = [\"#proofs\"]", 9),
        rule("unknown_target = true", 1),
    ];
    let mut bench = Bench::new(&rules.concat());
    let both = |id: &str, text: &str| Action {
        targets: [post(id).targets, vec![Target::default()]].concat(),
        ..saying(id, text)
    };
    assert_eq!(bench.ask(&both("a", "1")), Answer::Pass);
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Pass);
    assert_ne!(bench.ask(&both("c", "3")), Answer::Pass);
}

/// The service says of it that it only reads, and nobody checked that.
fn claimed(id: &str, text: &str) -> Action {
    Action {
        claims_to_read: true,
        ..unknown(id, text)
    }
}

#[test]
fn what_a_service_says_only_reads_passes_where_the_person_trusts_it() {
    let mut bench = Bench::new("");
    assert_eq!(bench.ask(&claimed("a", "1")), Answer::Waiting);
    assert_eq!(
        bench.state("a"),
        State::Waiting,
        "the person, not the model"
    );

    bench.consent.trust("c1", true).unwrap();
    bench.restart();
    assert!(bench.consent.trusts("c1").unwrap());
    // As many as any reading.
    for at in 0..100 {
        assert_eq!(bench.ask(&claimed(&format!("n{at}"), "2")), Answer::Pass);
    }
    assert_eq!(
        bench.ask(&unknown("b", "3")),
        Answer::Waiting,
        "it claims nothing"
    );
    // What is known counts, whatever the service says.
    let posts = Action {
        claims_to_read: true,
        ..saying("c", "4")
    };
    assert_eq!(bench.ask(&posts), Answer::Waiting);

    bench.consent.trust("c1", false).unwrap();
    assert_eq!(bench.ask(&claimed("d", "5")), Answer::Waiting);
}

#[test]
fn what_was_refused_or_may_have_happened_does_not_pass_on_the_word_of_a_service() {
    let mut bench = Bench::new("");
    bench.ask(&claimed("a", "1"));
    let now = bench.now;
    bench.consent.refuse("a", 1, now).unwrap();
    bench.consent.trust("c1", true).unwrap();
    assert_eq!(bench.ask(&claimed("b", "1")), stop("refused_before"));
    assert_eq!(bench.ask(&claimed("c", "2")), Answer::Pass);
    assert!(bench.consent.lift("b", now).unwrap());
    assert_eq!(bench.ask(&claimed("d", "1")), Answer::Pass);

    let unsure = Action {
        may_have_happened: true,
        ..claimed("e", "3")
    };
    assert_eq!(bench.ask(&unsure), Answer::Waiting);
}

#[test]
fn trust_is_for_the_account_it_was_given_to() {
    let mut bench = Bench::new("");
    bench.consent.trust("c0", true).unwrap();
    assert_eq!(bench.ask(&claimed("a", "1")), Answer::Waiting);
}

#[test]
fn a_rule_holds_against_what_a_service_says_only_reads() {
    for (decision, answer) in [("never", stop("rule")), ("ask", Answer::Waiting)] {
        let mut bench = Bench::new(&rule(decision, "message.post", "#payroll"));
        bench.consent.trust("c1", true).unwrap();
        assert_eq!(bench.ask(&claimed("a", "1")), answer, "{decision}");
    }
}

#[test]
fn what_waits_still_waits_for_an_answer_once_the_person_trusts_the_service() {
    let mut bench = Bench::new("");
    for (id, text) in [("a", "1"), ("b", "2")] {
        assert_eq!(bench.ask(&claimed(id, text)), Answer::Waiting);
    }
    bench.consent.trust("c1", true).unwrap();
    assert_eq!(bench.ask(&claimed("a", "1")), Answer::Waiting);
    assert_eq!(bench.agree("a", None), Taken::Yes);
    assert_eq!(bench.ask(&claimed("a", "1")), Answer::Pass);

    bench.now += SignedDuration::from_hours(24 * 365);
    assert_eq!(bench.ask(&claimed("b", "2")), stop("expired"));
}

#[test]
fn only_the_persons_words_are_grounds_and_the_rest_is_material() {
    let mut bench = Bench::new("");
    let now = bench.now;
    for (source, by) in [
        ("1", Origin::Person),
        ("2", Origin::Other),
        ("3", Origin::Program),
        ("4", Origin::Unknown),
    ] {
        let one = said(source, by, &format!("Said by {by:?}"));
        bench.consent.hear("studio/C1/1.5", &one, now).unwrap();
    }
    bench.ask(&post("a"));
    let mut seen = None;
    let model = |shown: &Value, _: &str| {
        seen = Some(shown.clone());
        Judgment {
            passes: true,
            why: "They asked".into(),
        }
    };
    let taken = bench.consent.put_before("a", || now, model).unwrap();
    assert_eq!(taken, Taken::Yes);
    let seen = seen.unwrap();
    assert_eq!(seen["words"].as_array().unwrap().len(), 1);
    assert_eq!(seen["words"][0]["text"], "Said by Person");
    assert_eq!(seen["words"][0]["here"], true);
    assert_eq!(seen["words"][0]["to_secretary"], true);
    let by: Vec<&Value> = seen["others"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| &one["by"])
        .collect();
    assert_eq!(by, ["other", "program", "unknown"]);
    assert_eq!(bench.ask(&post("a")), Answer::Pass);

    // A task gets the person's words alone, and they were not said there.
    let passed = bench.consent.pass_on("studio/C1/1.5", "task:4", now);
    assert_eq!(passed.unwrap(), 1);
    let elsewhere = Action {
        subject: "task:4".into(),
        ..post("b")
    };
    bench.ask(&elsewhere);
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    assert_eq!(shown["words"][0]["here"], false);
    assert_eq!(shown["others"], json!([]));
    assert_eq!(shown["asker"], Value::Null);
}

#[test]
fn words_passed_on_from_elsewhere_were_not_said_where_the_answer_goes() {
    let mut bench = Bench::new("");
    let now = bench.now;
    let heard = said("1", Origin::Person, "Tell them there.");
    bench.consent.hear("studio/C2/1.1", &heard, now).unwrap();
    take(&mut bench, &event(2, Happened::New, "m2", "Go on."));
    let mut elsewhere = event(3, Happened::New, "m3", "And that.");
    elsewhere.conversation = "studio/C3/1.1".into();
    // The latest of all is of no concern to whom it replies.
    elsewhere.said.at = now;
    elsewhere.said.name = Some("Noa".into());
    take(&mut bench, &elsewhere);
    for from in ["studio/C2/1.1", "studio/C3/1.1"] {
        bench.consent.pass_on(from, "studio/C1/1.5", now).unwrap();
    }
    bench.ask(&post("a"));
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    let words = shown["words"].as_array().unwrap().iter();
    let mut here: Vec<_> = words
        .map(|one| (one["text"].as_str().unwrap(), one["here"] == true))
        .collect();
    here.sort_unstable();
    let expected = [
        ("And that.", false),
        ("Go on.", true),
        ("Tell them there.", false),
    ];
    assert_eq!(here, expected);
    assert_eq!(shown["asker"]["user_name"], "Mika");
}

#[test]
fn a_verdict_about_words_that_changed_counts_for_nothing() {
    let changes: [fn(&mut Consent) -> Result<()>; 3] = [
        |consent| consent.rewritten("1", "Do not post it.", true, Origin::Person),
        // What an edit shows to be a program's is not the person's any more.
        |consent| consent.rewritten("1", "Post it.", true, Origin::Program),
        |consent| consent.taken_back("1"),
    ];
    for change in changes {
        let mut bench = Bench::new("");
        let now = bench.now;
        let one = said("1", Origin::Person, "Post it.");
        bench.consent.hear("studio/C1/1.5", &one, now).unwrap();
        bench.ask(&post("a"));
        change(&mut bench.consent).unwrap();
        let taken = bench.consent.verdict("a", 1, Verdict::Pass, "", now);
        assert_eq!(taken.unwrap(), Taken::Stale);
        let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
        assert_ne!(shown["words"][0]["text"], "Post it.");
        assert_eq!(shown["others"], json!([]));
    }
}

#[test]
fn words_from_where_the_person_forbade_to_read_are_no_grounds() {
    let mut bench = Bench::new("");
    let now = bench.now;
    let one = said("1", Origin::Person, "Post it.");
    let direct = Said {
        target: None,
        ..said("2", Origin::Person, "In private.")
    };
    for one in [&one, &direct] {
        bench.consent.hear("task:4", one, now).unwrap();
    }
    bench.write(&rule("never", "messages.list", "#proofs"));
    let action = Action {
        subject: "task:4".into(),
        ..post("a")
    };
    assert_eq!(bench.ask(&action), Answer::Waiting);
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    let words = shown["words"].as_array().unwrap();
    assert_eq!(words.len(), 1);
    assert_eq!(words[0]["text"], "In private.");
}

#[test]
fn what_the_model_let_pass_by_an_earlier_policy_is_judged_anew() {
    let mut bench = Bench::new("");
    let now = bench.now;
    let policy = bench.places.policy();
    let passes = || Judgment {
        passes: true,
        why: "They asked".into(),
    };
    bench.ask(&post("a"));
    let meanwhile = |_: &Value, _: &str| {
        std::fs::write(&policy, "Never a price.").unwrap();
        passes()
    };
    bench.consent.put_before("a", || now, meanwhile).unwrap();
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.state("a"), State::Judging);

    let by_the_new_one = |_: &Value, policy: &str| {
        assert_eq!(policy, "Never a price.");
        passes()
    };
    let taken = bench.consent.put_before("a", || now, by_the_new_one);
    assert_eq!(taken.unwrap(), Taken::Yes);
    assert_eq!(bench.ask(&post("a")), Answer::Pass);

    // The person knows their policy.
    bench.ask(&post("b"));
    bench.agree("b", None);
    std::fs::write(bench.places.policy(), "Never a date.").unwrap();
    assert_eq!(bench.ask(&post("b")), Answer::Pass);
}

#[test]
fn every_change_of_the_persons_limits_is_told_until_they_read_it() {
    let mut bench = Bench::new("");
    assert_eq!(bench.news(), (None, false));
    bench.write(ALLOW);
    std::fs::write(bench.places.policy(), "Never a price.").unwrap();
    let line = "allow message.post to #proofs on studio, 2 in a day".to_owned();
    for _ in 0..2 {
        bench.restart();
        assert_eq!(bench.news(), (Some(vec![line.clone()]), true));
    }
    let seen = bench.consent.news().unwrap();
    // It changed once more before the person read the first.
    bench.write(&rule("ask", "*", "#proofs"));
    bench.read(&seen);
    let line = "ask * to #proofs on studio".to_owned();
    assert_eq!(bench.news(), (Some(vec![line]), false));
    let seen = bench.consent.news().unwrap();
    bench.read(&seen);
    assert_eq!(bench.news(), (None, false));
    bench.write("");
    assert_eq!(bench.news(), (Some(Vec::new()), false));
}

#[test]
fn what_the_person_changes_on_the_desk_is_no_news_and_hides_none() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    let now = bench.now;
    let allow = |bench: &mut Bench| {
        let consent = &mut bench.consent;
        consent
            .allow_always("a", 1, None, &bench.studio, now)
            .unwrap()
    };
    let written = allow(&mut bench);
    assert_eq!(bench.news(), (None, false));
    assert!(bench.consent.drop_rule(0, &written).unwrap());
    assert_eq!(bench.news(), (None, false));

    bench.write(&rule("never", "*", "#payroll"));
    allow(&mut bench);
    let (rules, _) = bench.news();
    assert_eq!(rules.map(|rules| rules.len()), Some(2));
}

#[test]
fn the_person_learns_why_nothing_goes_out() {
    let mut bench = Bench::new(ALLOW);
    let trouble = |bench: &mut Bench| {
        let known = bench.consent.flaws(Some(&bench.studio)).unwrap().stops;
        (known, bench.consent.flaws(None).unwrap().stops)
    };
    assert_eq!(trouble(&mut bench), (None, None));
    bench.write("[[rule");
    let why = Some("line 1 is not understood".to_owned());
    assert_eq!(trouble(&mut bench), (why.clone(), why));
    assert_eq!(bench.news(), (None, false), "nobody knows what holds");
    // Without the service nobody can tell whether it knows the name.
    bench.write(&rule("never", "*", "#gone"));
    let why = Some("rule 1: the service knows no target of this name".to_owned());
    assert_eq!(trouble(&mut bench), (why, None));
    bench.studio.away = true;
    assert_eq!(trouble(&mut bench), (None, None));
}

#[test]
fn texts_are_forgotten_and_the_bare_record_stays() {
    let mut bench = Bench::new("");
    let one = said("1", Origin::Person, "SECRET words");
    let now = bench.now;
    bench.consent.hear("studio/C1/1.5", &one, now).unwrap();
    bench.ask(&saying("a", "SECRET text"));
    bench.consent.refuse("a", 1, now).unwrap();
    bench.ask(&saying("b", "SECRET too"));
    bench.agree("b", Some("SECRET answer"));
    bench.ask(&saying("b", "SECRET too"));
    bench.later(1);
    bench.consent.forget(bench.now).unwrap();
    for id in ["a", "b"] {
        let kept = bench.consent.asked(id).unwrap().unwrap();
        let kept = serde_json::to_string(&kept).unwrap();
        assert!(!kept.contains("SECRET"), "{kept}");
    }
    // What was refused stays refused, and what cannot be said is no pass.
    assert_eq!(
        bench.ask(&saying("c", "SECRET text")),
        stop("refused_before")
    );
    assert_eq!(bench.ask(&saying("b", "SECRET too")), stop("forgotten"));
    bench.ask(&saying("d", "New"));
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    assert_eq!(shown["words"], json!([]));
}

#[test]
fn words_that_change_give_the_model_no_more_time() {
    let mut bench = Bench::new("");
    let now = bench.now;
    let one = said("1", Origin::Person, "Post it.");
    bench.consent.hear("studio/C1/1.5", &one, now).unwrap();
    bench.ask(&post("a"));
    bench.later(1);
    bench
        .consent
        .rewritten("1", "Post it, please.", true, Origin::Person)
        .unwrap();
    assert!(bench.consent.tidy(bench.now).unwrap().is_empty());
    assert_eq!(
        bench.model("a", Verdict::Pass),
        Taken::Yes,
        "of the new words"
    );

    let mut bench = Bench::new("");
    bench.consent.hear("studio/C1/1.5", &one, now).unwrap();
    bench.ask(&post("a"));
    bench.later(1);
    bench.consent.taken_back("1").unwrap();
    bench.later(1);
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.state("a"), State::Waiting, "it is the person's now");
}

#[test]
fn a_piece_of_work_does_only_so_much_in_an_hour() {
    let private = |id: String| Action {
        facts: Facts {
            only_reads: Some(false),
            reaches_others: Some(false),
            can_be_undone: Some(true),
        },
        ..saying(&id, &id)
    };
    let reading = |id: String| Action {
        facts: Facts {
            only_reads: Some(true),
            ..Facts::default()
        },
        ..private(id)
    };
    let kinds: [(&dyn Fn(String) -> Action, usize); 2] = [(&private, 60), (&reading, 600)];
    for (action, most) in kinds {
        let mut bench = Bench::new("");
        for at in 0..most {
            assert_eq!(bench.ask(&action(format!("n{at}"))), Answer::Pass);
            assert_eq!(bench.ask(&action("n0".into())), Answer::Pass, "a repeat");
        }
        bench.restart();
        let next = action("next".into());
        assert_eq!(bench.ask(&next), stop("too_often"));
        assert_eq!(bench.ask(&action("n0".into())), Answer::Pass, "a repeat");
        let elsewhere = Action {
            subject: "task:4".into(),
            ..action("other".into())
        };
        assert_eq!(bench.ask(&elsewhere), Answer::Pass);
        bench.later(59);
        assert_eq!(bench.ask(&next), stop("too_often"));
        bench.later(1);
        assert_eq!(bench.ask(&next), Answer::Pass);
    }
}

#[test]
fn readings_take_nothing_of_what_can_be_done_and_refusals_count() {
    let mut bench = Bench::new(&rule("never", "message.post", "#proofs"));
    for at in 0..60 {
        let action = saying(&format!("n{at}"), &at.to_string());
        assert_eq!(bench.ask(&action), stop("rule"));
    }
    assert_eq!(bench.ask(&post("next")), stop("too_often"));
    let reading = Action {
        tool: "messages.list".into(),
        facts: Facts {
            only_reads: Some(true),
            ..Facts::default()
        },
        ..post("r")
    };
    assert_eq!(bench.ask(&reading), Answer::Pass);
}

#[test]
fn a_rule_is_taken_out_as_it_was_seen() {
    let payroll = rule("never", "*", "#payroll");
    let mut bench = Bench::new(&format!("# Mine\n{ALLOW}\n# Closed\n{payroll}"));
    let seen = bench.consent.rules_written().unwrap();
    let lines: Vec<String> = seen.iter().map(Rule::describe).collect();
    assert_eq!(
        lines,
        [
            "allow message.post to #proofs on studio, 2 in a day",
            "never * to #payroll on studio"
        ]
    );
    assert_eq!(bench.ask(&saying("a", "1")), Answer::Pass);
    assert!(!bench.consent.drop_rule(1, &seen[0]).unwrap(), "another");
    assert!(!bench.consent.drop_rule(2, &seen[1]).unwrap(), "none");
    assert!(bench.consent.drop_rule(0, &seen[0]).unwrap());
    assert!(!bench.consent.drop_rule(0, &seen[0]).unwrap(), "it is gone");
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Waiting);
    assert_eq!(bench.consent.rules_written().unwrap(), seen[1..]);
    let text = std::fs::read_to_string(bench.places.rules()).unwrap();
    assert!(
        text.contains("# Mine") && text.contains("# Closed"),
        "{text}"
    );

    // One that names a place nobody knows stops everything, and can go.
    bench.write(&rule("never", "*", "#gone"));
    assert_eq!(bench.ask(&saying("c", "3")), stop("rules_unusable"));
    let seen = bench.consent.rules_written().unwrap();
    assert!(bench.consent.drop_rule(0, &seen[0]).unwrap());
    assert_eq!(bench.ask(&saying("c", "3")), Answer::Waiting);

    bench.write("[[rule");
    let unreadable = bench.consent.rules_written();
    assert!(matches!(unreadable, Err(Error::Malformed(_))));
}

#[test]
fn a_yes_holds_for_the_round_it_was_given_in() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", None);
    let changed = in_round(2, saying("a", "The proofs are lost."));
    assert_eq!(bench.ask(&changed), Answer::Waiting, "agreed, not told");
    assert_eq!(bench.model("a", Verdict::Pass), Taken::Yes);
    assert_eq!(bench.ask(&changed), Answer::Pass);
    bench.restart();
    assert_eq!(bench.ask(&changed), Answer::Pass, "the same question");
    let third = in_round(3, saying("a", "The proofs are lost."));
    assert_eq!(bench.ask(&third), Answer::Waiting, "told, and asked anew");
    assert_eq!(bench.ask(&changed), stop("asked_anew"), "an old question");

    // Whoever saw the first round decides on nothing of the second.
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    assert_eq!(bench.ask(&in_round(2, post("a"))), Answer::Waiting);
    let now = bench.now;
    let stale = bench.consent.agree("a", 1, None, now).unwrap();
    assert_eq!(stale, Taken::Stale);
    assert_eq!(bench.consent.pending(State::Judging).unwrap().len(), 1);

    // Another caller cannot go on with it.
    let other = by_ai(in_round(3, post("a")));
    let refused = bench.consent.ask(&other, &bench.studio, now);
    assert!(matches!(refused, Err(Error::Malformed(_))));
}

fn undone(can_be_undone: Option<bool>, action: Action) -> Action {
    let facts = Facts {
        can_be_undone,
        ..action.facts
    };
    Action { facts, ..action }
}

const WORSE: [(Option<bool>, Option<bool>); 3] = [
    (Some(true), Some(false)),
    (Some(true), None),
    (None, Some(false)),
];

/// Gate asks in the same round after a restart, and in a new one where it
/// looked once more before it sent.
#[test]
fn what_the_person_agreed_to_is_asked_again_once_it_cannot_be_undone() {
    for (agreed, now) in WORSE {
        for round in [1, 2] {
            let mut bench = Bench::new("");
            bench.ask(&undone(agreed, post("a")));
            bench.agree("a", None);
            let worse = in_round(round, undone(now, post("a")));
            assert_eq!(bench.ask(&worse), Answer::Waiting);
            let case = format!("{agreed:?} to {now:?} in round {round}");
            let shown = bench.consent.pending(State::Waiting).unwrap();
            assert_eq!(shown.len(), 1, "the person is asked, no model: {case}");
            assert_eq!(shown[0]["why"], "undo_lost", "{case}");
            assert_eq!(shown[0]["undo_lost"], true, "{case}");
            assert_eq!(shown[0]["can_be_undone"], json!(now), "{case}");
            assert_eq!(bench.agree("a", None), Taken::Yes);
            assert_eq!(bench.ask(&worse), Answer::Pass, "{case}");
        }
    }
}

#[test]
fn what_was_sent_off_and_came_back_worse_is_asked_about_until_it_is_answered() {
    let mut bench = Bench::new("");
    bench.ask(&undone(Some(true), post("a")));
    bench.agree("a", None);
    assert_eq!(bench.ask(&undone(Some(true), post("a"))), Answer::Pass);
    // Each time Gate looks it knows something else, before anybody answered.
    for (round, now) in [(2, None), (3, Some(false)), (4, None)] {
        let worse = in_round(round, undone(now, post("a")));
        assert_eq!(bench.ask(&worse), Answer::Waiting);
        assert_eq!(bench.state("a"), State::Waiting, "{round}");
    }
    // As it was when they agreed, nothing was lost.
    let as_agreed = in_round(5, undone(Some(true), post("a")));
    assert_eq!(bench.ask(&as_agreed), Answer::Waiting);
    assert_eq!(bench.state("a"), State::Judging);
}

#[test]
fn what_can_be_undone_as_before_or_better_is_no_reason_to_ask() {
    for (agreed, now) in [
        (Some(true), Some(true)),
        (Some(false), Some(false)),
        (None, None),
        (Some(false), Some(true)),
        (Some(false), None),
        (None, Some(true)),
    ] {
        let mut bench = Bench::new("");
        bench.ask(&undone(agreed, post("a")));
        bench.agree("a", None);
        let answer = bench.ask(&undone(now, post("a")));
        assert_eq!(answer, Answer::Pass, "{agreed:?} to {now:?}");

        // A new round is judged as before, and not put before the person for it.
        let mut bench = Bench::new("");
        bench.ask(&undone(agreed, post("a")));
        bench.agree("a", None);
        bench.ask(&in_round(2, undone(now, post("a"))));
        assert_eq!(bench.state("a"), State::Judging, "{agreed:?} to {now:?}");
    }
}

#[test]
fn what_the_model_let_pass_is_looked_at_again_once_it_cannot_be_undone() {
    for (agreed, now) in WORSE {
        let mut bench = Bench::new("");
        bench.ask(&undone(agreed, post("a")));
        bench.model("a", Verdict::Pass);
        bench.ask(&undone(now, post("a")));
        assert_eq!(bench.state("a"), State::Waiting, "{agreed:?} to {now:?}");

        // Asked anew, the model judges it by what is known now.
        let mut bench = Bench::new("");
        bench.ask(&undone(agreed, post("a")));
        bench.model("a", Verdict::Pass);
        bench.ask(&in_round(2, undone(now, post("a"))));
        assert_eq!(bench.state("a"), State::Judging, "{agreed:?} to {now:?}");
    }
}

#[test]
fn what_is_allowed_beforehand_passes_whether_or_not_it_can_be_undone() {
    for round in [1, 2] {
        // The person has the like of it pass as they agree.
        let worse = in_round(round, undone(Some(false), post("a")));
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        bench.write(ALLOW);
        assert_eq!(bench.ask(&worse), Answer::Pass, "{round}");

        let mut bench = Bench::new("");
        let worse = for_task(4, worse);
        bench.ask(&for_task(4, undone(Some(true), post("a"))));
        bench.agree("a", None);
        let now = bench.now;
        let given = (bench.consent).allow_for_task("a", 9, &bench.studio, now);
        given.unwrap();
        assert_eq!(bench.ask(&worse), Answer::Pass, "{round}");

        // One that asks or forbids still does.
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        bench.write(&rule("ask", "message.post", "#proofs"));
        let worse = in_round(round, undone(Some(false), post("a")));
        assert_eq!(bench.ask(&worse), Answer::Waiting);
        let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
        assert_eq!(shown["undo_lost"], true, "{round}");
        bench.write(&rule("never", "message.post", "#proofs"));
        bench.agree("a", None);
        assert_eq!(bench.ask(&worse), stop("rule"));
    }
}

#[test]
fn the_text_the_person_wrote_is_kept_when_they_are_asked_again() {
    for round in [1, 2] {
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", Some("They are dry."));
        // In a new round whoever carries it out has their text already.
        let text = match round {
            1 => post("a"),
            _ => saying("a", "They are dry."),
        };
        let worse = in_round(round, undone(None, text));
        assert_eq!(bench.ask(&worse), Answer::Waiting);
        let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
        assert_eq!(shown["text"], "They are dry.", "{round}");
        assert_eq!(shown["why"], "undo_lost", "{round}");
    }
}

#[test]
fn what_else_changed_is_told_beside_what_cannot_be_undone() {
    for round in [1, 2] {
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        let mut worse = in_round(round, undone(Some(false), post("a")));
        worse.reach.as_mut().unwrap().public = true;
        assert_eq!(bench.ask(&worse), Answer::Waiting);
        let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
        assert_eq!(shown["why"], "it_changed", "{round}");
        assert_eq!(shown["undo_lost"], true, "{round}");
    }
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", None);
    let mut wider = post("a");
    wider.reach.as_mut().unwrap().public = true;
    bench.ask(&wider);
    let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
    assert_eq!(shown["undo_lost"], false);
}

#[test]
fn what_else_had_them_asked_again_does_not_hide_that_it_cannot_be_undone() {
    let agreed = || {
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        bench
    };
    let wider = |can_be_undone| {
        let mut wider = undone(can_be_undone, post("a"));
        wider.reach.as_mut().unwrap().public = true;
        wider
    };
    // Nobody answered whether it may reach more.
    let mut in_the_same = agreed();
    in_the_same.ask(&wider(Some(true)));
    // No model has looked at the round that says something else.
    let other = || undone(Some(true), saying("a", "The proofs are lost."));
    let mut in_a_new_one = agreed();
    in_a_new_one.ask(&in_round(2, other()));
    assert_eq!(in_a_new_one.state("a"), State::Judging);
    // A model let that round pass, which is no answer of the person's.
    let mut let_pass = agreed();
    let_pass.ask(&in_round(2, other()));
    let_pass.model("a", Verdict::Pass);
    assert_eq!(let_pass.state("a"), State::Approved);
    for mut bench in [in_the_same, in_a_new_one, let_pass] {
        bench.ask(&in_round(3, wider(Some(false))));
        let shown = bench.consent.pending(State::Waiting).unwrap();
        assert_eq!(shown.len(), 1, "the person is asked, no model");
        assert_eq!(shown[0]["undo_lost"], true);
    }
}

type Change = fn(&mut Action);

fn reach(action: &mut Action) -> &mut Reach {
    action.reach.as_mut().unwrap()
}

fn with(change: Change, mut action: Action) -> Action {
    change(&mut action);
    action
}

/// What an action was when it was agreed to, and what it does more by now.
const WIDER: [(&str, Change, Change); 15] = [
    ("anybody sees it", |_| {}, |it| reach(it).public = true),
    (
        "one more sees it",
        |_| {},
        |it| {
            reach(it).members.push("U3".into());
        },
    ),
    ("one from outside", |_| {}, |it| reach(it).outside = 1),
    (
        "another place",
        |_| {},
        |it| reach(it).kind = "group".into(),
    ),
    ("nobody knows who", |_| {}, |it| it.reach = None),
    (
        "one more is told",
        |_| {},
        |it| {
            it.notifies = Some(vec!["U4".into()]);
        },
    ),
    ("who is told is lost", |_| {}, |it| it.notifies = None),
    (
        "as the person",
        |_| {},
        |it| {
            it.acts_as = Some(ActsAs::Person);
        },
    ),
    (
        "it reaches others",
        |it| it.facts.reaches_others = Some(false),
        |it| it.facts.reaches_others = Some(true),
    ),
    (
        "it may reach others",
        |it| it.facts.reaches_others = Some(false),
        |it| it.facts.reaches_others = None,
    ),
    (
        "nothing is known",
        |_| {},
        |it| {
            it.facts = Facts {
                can_be_undone: it.facts.can_be_undone,
                ..Facts::default()
            }
        },
    ),
    (
        "it reaches others after all",
        |it| it.facts.reaches_others = None,
        |it| it.facts.reaches_others = Some(true),
    ),
    (
        "it writes after all",
        |it| it.facts.only_reads = None,
        |it| it.facts.only_reads = Some(false),
    ),
    (
        "somebody sees it after all",
        |it| it.reach = None,
        |it| it.reach = post("a").reach,
    ),
    (
        "somebody is told after all",
        |it| it.notifies = None,
        |it| it.notifies = Some(vec!["U4".into()]),
    ),
];

#[test]
fn what_the_person_agreed_to_is_asked_again_once_it_does_more() {
    for (case, then, now) in WIDER {
        for round in [1, 2] {
            let mut bench = Bench::new("");
            bench.ask(&with(then, post("a")));
            bench.agree("a", None);
            let wider = in_round(round, with(now, with(then, post("a"))));
            assert_eq!(bench.ask(&wider), Answer::Waiting, "{case}, {round}");
            let shown = bench.consent.pending(State::Waiting).unwrap();
            assert_eq!(shown.len(), 1, "no model is asked: {case}, {round}");
            assert_eq!(shown[0]["why"], "it_changed", "{case}, {round}");
            assert_eq!(shown[0]["undo_lost"], false, "{case}, {round}");
            assert_eq!(bench.agree("a", None), Taken::Yes);
            assert_eq!(bench.ask(&wider), Answer::Pass, "{case}, {round}");
        }
    }
    // Done to something else it is another action, unless it is asked anew.
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", None);
    let elsewhere: Change = |it| it.targets[0].id = "C2".into();
    bench.ask(&in_round(2, with(elsewhere, post("a"))));
    assert_eq!(bench.state("a"), State::Waiting);
}

#[test]
fn what_does_as_much_as_before_or_less_is_no_reason_to_ask() {
    let cases: [(&str, Change, Change); 6] = [
        ("the same", |_| {}, |_| {}),
        (
            "one less sees it",
            |_| {},
            |it| {
                reach(it).members.clear();
                reach(it).people = 0;
            },
        ),
        (
            "one less is told",
            |it| it.notifies = Some(vec!["U4".into()]),
            |it| it.notifies = Some(Vec::new()),
        ),
        (
            "nobody is told after all",
            |it| it.notifies = None,
            |it| it.notifies = Some(Vec::new()),
        ),
        (
            "nobody sees it after all",
            |it| it.reach = None,
            |it| {
                it.reach = Some(Reach {
                    kind: "draft".into(),
                    ..Reach::default()
                })
            },
        ),
        (
            "it reaches nobody after all",
            |it| it.facts.reaches_others = None,
            |it| it.facts.reaches_others = Some(false),
        ),
    ];
    for (case, then, now) in cases {
        for (round, state) in [(1, State::Passed), (2, State::Judging)] {
            let mut bench = Bench::new("");
            bench.ask(&with(then, post("a")));
            bench.agree("a", None);
            bench.ask(&in_round(round, with(now, with(then, post("a")))));
            assert_eq!(bench.state("a"), state, "{case}, {round}");
        }
    }
}

#[test]
fn what_it_does_more_is_told_from_what_the_person_last_agreed_to() {
    for by_model in [false, true] {
        let mut bench = Bench::new("");
        bench.ask(&post("a"));
        bench.agree("a", None);
        bench.ask(&in_round(2, saying("a", "The proofs are lost.")));
        if by_model {
            bench.model("a", Verdict::Pass);
        }
        let wider = |round| {
            let change: Change = |it| reach(it).public = true;
            in_round(round, with(change, saying("a", "The proofs are lost.")))
        };
        // Nothing grows between these two, and nobody has answered yet.
        for round in [3, 4] {
            bench.ask(&wider(round));
            assert_eq!(bench.state("a"), State::Waiting, "{by_model}, {round}");
        }
        bench.agree("a", None);
        bench.ask(&wider(5));
        assert_eq!(bench.state("a"), State::Judging, "they agreed to that");
    }
    // Nobody agreed to what only a model let pass.
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.model("a", Verdict::Pass);
    bench.ask(&in_round(2, with(|it| it.notifies = None, post("a"))));
    assert_eq!(bench.state("a"), State::Judging);
}

/// A rule names an account, an action and targets, and who sees it there is not
/// its to say. Consent for a task goes as far as the person saw.
#[test]
fn what_is_allowed_beforehand_holds_as_far_as_it_was_given() {
    let wider: Change = |it| {
        reach(it).public = true;
        it.notifies = Some(vec!["U4".into()]);
    };
    let elsewhere: Change = |it| it.targets[0].id = "C2".into();
    let by_rule = || {
        let mut bench = Bench::new("");
        bench.ask(&for_task(4, post("a")));
        bench.agree("a", None);
        bench.write(ALLOW);
        bench
    };
    let for_a_task = || {
        let mut bench = Bench::new("");
        bench.ask(&for_task(4, post("a")));
        bench.agree("a", None);
        let now = bench.now;
        let given = (bench.consent).allow_for_task("a", 9, &bench.studio, now);
        given.unwrap();
        bench
    };
    for (mut bench, answer) in [(by_rule(), Answer::Pass), (for_a_task(), Answer::Waiting)] {
        let wider = in_round(2, with(wider, for_task(4, post("a"))));
        assert_eq!(bench.ask(&wider), answer);
    }
    // The yes to this very question was given for less.
    for mut bench in [by_rule(), for_a_task()] {
        let wider = with(wider, for_task(4, post("a")));
        assert_eq!(bench.ask(&wider), Answer::Waiting);
    }
    for mut bench in [by_rule(), for_a_task()] {
        bench.ask(&in_round(2, with(elsewhere, for_task(4, post("a")))));
        assert_eq!(bench.state("a"), State::Waiting);
    }
}

/// What takes the like of an action further than the person saw.
const BEYOND: [(&str, Change, Change); 9] = [
    ("public", |_| {}, |it| reach(it).public = true),
    ("from outside", |_| {}, |it| reach(it).outside = 1),
    ("nobody knows who sees it", |_| {}, |it| it.reach = None),
    ("told", |_| {}, |it| it.notifies = Some(vec!["U4".into()])),
    ("nobody knows who is told", |_| {}, |it| it.notifies = None),
    (
        "in another name",
        |_| {},
        |it| it.acts_as = Some(ActsAs::Person),
    ),
    ("nobody knows in whose name", |_| {}, |it| it.acts_as = None),
    (
        "public after all",
        |it| it.reach = None,
        |it| {
            it.reach = Some(Reach {
                public: true,
                ..Reach::default()
            });
        },
    ),
    (
        "told after all",
        |it| it.notifies = None,
        |it| {
            it.notifies = Some(vec!["U4".into()]);
        },
    ),
];

/// With the like of it let pass until task 4 ends.
fn granted_as(then: Change) -> Bench {
    let mut bench = Bench::new("");
    bench.ask(&with(then, for_task(4, post("a"))));
    let now = bench.now;
    let given = (bench.consent).allow_for_task("a", 9, &bench.studio, now);
    given.unwrap();
    bench.agree("a", None);
    bench
}

fn like(id: &str, then: Change, now: Change) -> Action {
    with(now, with(then, for_task(4, saying(id, id))))
}

#[test]
fn what_passes_for_a_task_is_asked_about_where_it_goes_further_than_the_person_saw() {
    for (case, then, now) in BEYOND {
        let mut bench = granted_as(then);
        assert_eq!(bench.ask(&like("b", then, now)), Answer::Waiting, "{case}");
        let shown = bench.consent.pending(State::Waiting).unwrap();
        assert_eq!(shown.len(), 1, "no model is asked: {case}");
        assert_eq!(shown[0]["why"], "beyond_consent", "{case}");
        assert_eq!(bench.ask(&like("c", then, |_| {})), Answer::Pass, "{case}");
    }
}

#[test]
fn who_else_of_their_own_sees_it_is_no_reason_to_ask_about_what_passes_for_a_task() {
    let harmless: [(&str, Change, Change); 5] = [
        (
            "one more",
            |_| {},
            |it| {
                reach(it).members.push("U3".into());
                reach(it).people += 1;
            },
        ),
        (
            "one less from outside",
            |it| reach(it).outside = 2,
            |it| {
                reach(it).outside = 1;
            },
        ),
        (
            "not public any more",
            |it| reach(it).public = true,
            |it| {
                reach(it).public = false;
                reach(it).outside = 1;
            },
        ),
        (
            "fewer are told",
            |it| it.notifies = Some(vec!["U4".into(), "U5".into()]),
            |it| it.notifies = Some(vec!["U5".into()]),
        ),
        (
            "known after all",
            |it| it.reach = None,
            |it| {
                it.reach = post("a").reach;
            },
        ),
    ];
    for (case, then, now) in harmless {
        let mut bench = granted_as(then);
        assert_eq!(bench.ask(&like("b", then, now)), Answer::Pass, "{case}");
    }
}

#[test]
fn an_answer_to_what_goes_further_settles_that_one_until_it_is_let_pass_as_well() {
    let wider: Change = |it| it.notifies = Some(vec!["U4".into()]);
    let other: Change = |it| reach(it).public = true;
    let both: Change = |it| {
        it.notifies = Some(vec!["U4".into()]);
        reach(it).public = true;
    };
    let mut bench = granted_as(|_| {});
    bench.ask(&like("b", |_| {}, wider));
    bench.agree("b", None);
    assert_eq!(bench.ask(&like("b", |_| {}, wider)), Answer::Pass);
    assert_eq!(bench.ask(&like("c", |_| {}, wider)), Answer::Waiting);
    let now = bench.now;
    bench.consent.refuse("c", 1, now).unwrap();
    assert_eq!(bench.ask(&like("d", |_| {}, |_| {})), Answer::Pass);

    bench.ask(&like("e", |_| {}, wider));
    let given = (bench.consent).allow_for_task("e", 9, &bench.studio, now);
    assert_eq!(given.unwrap().id, 1, "it is the same consent");
    assert_eq!(bench.consent.granted().unwrap().len(), 1);
    bench.restart();
    assert_eq!(bench.ask(&like("f", |_| {}, wider)), Answer::Pass);
    assert_eq!(bench.ask(&like("g", |_| {}, |_| {})), Answer::Pass);

    // Each of two was seen, and never both at once.
    bench.ask(&like("h", |_| {}, other));
    let given = (bench.consent).allow_for_task("h", 9, &bench.studio, now);
    given.unwrap();
    assert_eq!(bench.ask(&like("i", |_| {}, other)), Answer::Pass);
    assert_eq!(bench.ask(&like("j", |_| {}, both)), Answer::Waiting);

    assert!(bench.consent.take_back(1).unwrap());
    bench.ask(&like("k", |_| {}, |_| {}));
    assert_eq!(bench.state("k"), State::Judging, "nothing of it is left");
}

/// As versions wrote consent down that kept nothing of what the person saw.
fn as_before(bench: &mut Bench) {
    let sql = "UPDATE granted SET body=json_remove(body,'$.seen')";
    let tx = bench.consent.begin().unwrap();
    assert_eq!(tx.execute(sql, []).unwrap(), 1);
    tx.commit().unwrap();
    bench.restart();
}

#[test]
fn consent_of_an_earlier_version_goes_as_far_as_what_was_asked_about() {
    for (case, then, now) in BEYOND {
        let mut bench = granted_as(then);
        as_before(&mut bench);
        assert_eq!(bench.ask(&like("c", then, |_| {})), Answer::Pass, "{case}");
        assert_eq!(bench.ask(&like("d", then, now)), Answer::Waiting, "{case}");
        // What they agree to from now on settles that one alone.
        bench.agree("d", None);
        bench.restart();
        assert_eq!(bench.ask(&like("e", then, now)), Answer::Waiting, "{case}");
    }
}

#[test]
fn consent_of_an_earlier_version_goes_no_further_than_any_of_its_like() {
    for (case, then, now) in BEYOND {
        // Which of them it was given with was not written down. An answer that
        // came later, or a failure told later, says nothing of it.
        let mut bench = Bench::new("");
        bench.ask(&like("z", then, now));
        bench.ask(&like("a", then, |_| {}));
        let at = bench.now;
        let given = (bench.consent).allow_for_task("a", 9, &bench.studio, at);
        given.unwrap();
        bench.agree("a", None);
        bench.later(60);
        bench.agree("z", None);
        as_before(&mut bench);
        bench.ask(&like("c", then, now));
        assert_ne!(bench.state("c"), State::Passed, "{case}");
    }
}

#[test]
fn consent_of_an_earlier_version_grows_no_further_where_its_action_came_to_nothing() {
    let wider: Change = |it| reach(it).public = true;
    let ends: [fn(&mut Bench); 3] = [
        |bench| {
            let now = bench.now;
            bench.consent.ended("a", false, now).unwrap();
        },
        |bench| {
            bench.later(60 * 24 * 30);
            let now = bench.now;
            bench.consent.tidy(now).unwrap();
        },
        // What the person had said is written over.
        |bench| {
            bench.write(&rule("never", "message.post", "#proofs"));
            bench.ask(&like("a", |_| {}, |_| {}));
            bench.write("");
        },
    ];
    for (end, state) in ends
        .into_iter()
        .zip([State::Withdrawn, State::Expired, State::Refused])
    {
        let mut bench = Bench::new("");
        bench.ask(&like("z", wider, |_| {}));
        bench.agree("z", None);
        bench.ask(&like("z", wider, |_| {}));
        bench.ask(&like("a", |_| {}, |_| {}));
        let now = bench.now;
        let given = (bench.consent).allow_for_task("a", 9, &bench.studio, now);
        given.unwrap();
        bench.agree("a", None);
        end(&mut bench);
        assert_eq!(bench.state("a"), state);
        as_before(&mut bench);
        assert_eq!(bench.ask(&like("b", |_| {}, |_| {})), Answer::Pass);
        assert_eq!(bench.ask(&like("c", |_| {}, wider)), Answer::Waiting);
    }
}

#[test]
fn consent_of_an_earlier_version_ends_where_nobody_knows_what_was_seen() {
    let erased: [Change; 2] = [|_| {}, |it| it.targets.clear()];
    for then in erased {
        let mut bench = granted_as(then);
        let now = bench.now;
        bench.consent.erase_action("a", now).unwrap();
        as_before(&mut bench);
        assert!(bench.consent.granted().unwrap().is_empty());
        bench.ask(&like("b", then, |_| {}));
        assert_ne!(bench.state("b"), State::Passed);
    }

    // Asked about again, the record holds what came later.
    let mut bench = granted_as(|_| {});
    let wider = like("a", |_| {}, |it| reach(it).public = true);
    let wider = with(|it| it.arguments = post("a").arguments, wider);
    assert_eq!(bench.ask(&wider), Answer::Waiting);
    bench.agree("a", None);
    as_before(&mut bench);
    assert!(bench.consent.granted().unwrap().is_empty());

    // Its texts go after a while, and what it was done to and for whom stays.
    let mut bench = granted_as(|_| {});
    bench.ask(&for_task(4, post("a")));
    bench.later(60);
    let now = bench.now;
    bench.consent.forget(now).unwrap();
    as_before(&mut bench);
    assert_eq!(bench.ask(&like("b", |_| {}, |_| {})), Answer::Pass);
}

#[test]
fn whom_it_told_is_found_in_consent_for_a_task_where_it_is_erased() {
    let mut bench = granted_as(|it| it.notifies = Some(vec!["Mika (U4)".into()]));
    let now = bench.now;
    bench.consent.erase_action("a", now).unwrap();
    assert_eq!(bench.consent.find("Mika").unwrap(), ["granted:1"]);
    assert!(bench.consent.take_back(1).unwrap());
    assert!(bench.consent.find("Mika").unwrap().is_empty());
}

#[test]
fn what_turned_out_worse_passes_where_it_is_allowed_beforehand() {
    for round in [1, 2] {
        let unknown: Change = |it| it.facts.reaches_others = None;
        let mut bench = Bench::new("");
        bench.ask(&with(unknown, post("a")));
        bench.agree("a", None);
        bench.write(ALLOW);
        assert_eq!(bench.ask(&in_round(round, post("a"))), Answer::Pass);
    }
}

#[test]
fn whom_it_reached_when_it_was_agreed_to_goes_with_what_is_erased() {
    let mut bench = Bench::new("");
    bench.ask(&with(
        |it| it.notifies = Some(vec!["Mika (U4)".into()]),
        post("a"),
    ));
    bench.agree("a", None);
    let now = bench.now;
    bench.ask(&with(|it| reach(it).public = true, post("a")));
    assert_eq!(bench.consent.find("Mika").unwrap(), ["action:a"]);
    assert!(bench.consent.erase_action("a", now).unwrap());
    assert!(bench.consent.find("Mika").unwrap().is_empty());
}

#[test]
fn what_an_earlier_version_wrote_of_a_yes_is_still_gone_by() {
    let cases: [(Change, State); 3] = [
        (|_| {}, State::Judging),
        (|it| it.facts.can_be_undone = Some(false), State::Waiting),
        (|it| reach(it).public = true, State::Waiting),
    ];
    for (at, (change, state)) in cases.into_iter().enumerate() {
        let other = || undone(Some(true), saying("a", "The proofs are lost."));
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        bench.ask(&in_round(2, other()));
        // It knew the facts alone.
        let sql = r#"UPDATE actions SET body=json_set(body,'$.agreed_to',
            json('{"only_reads":false,"reaches_others":true,"can_be_undone":true}'))"#;
        let tx = bench.consent.begin().unwrap();
        assert!(tx.execute(sql, []).unwrap() > 0);
        tx.commit().unwrap();
        bench.restart();
        bench.ask(&in_round(3, with(change, other())));
        assert_eq!(bench.state("a"), state, "{at}");
    }
}

/// What the person said of a question is found by its round.
#[test]
fn no_round_is_taken_for_another_once_the_person_is_asked_again() {
    for round in [1, 2] {
        let mut bench = Bench::new("");
        bench.ask(&undone(Some(true), post("a")));
        bench.agree("a", None);
        bench.ask(&in_round(round, undone(Some(false), post("a"))));
        let mut known_in = |round| {
            let asked = bench.consent.asked_in("a", round).unwrap();
            asked.map(|asked| asked.action.facts.can_be_undone)
        };
        // Within its own round the earlier question is gone.
        let before = (round == 2).then_some(Some(true));
        assert_eq!(known_in(1), before, "{round}");
        assert_eq!(known_in(2), Some(Some(false)), "{round}");

        bench.ask(&in_round(3, undone(Some(false), post("a"))));
        let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
        assert_eq!(shown["round"], 3, "{round}");
    }
}

/// An approval of `post("a")` as versions without `agreed_to` wrote it down.
const APPROVED_BEFORE: &str = r##"{"action":{"id":"a","round":1,"caller":{"is":"secretary"},"service":"slack","account":"studio","connection":"c1","tool":"message.post","arguments":{"channel":"C1","text":"The proofs are dry."},"targets":[{"id":"C1","name":"#proofs","within":[],"unsure":false}],"facts":{"only_reads":false,"reaches_others":true,"can_be_undone":false},"claims_to_read":false,"reach":{"kind":"private channel","public":false,"people":1,"outside":0,"apps":0,"members":["U2"]},"notifies":[],"acts_as":"app","summary":"Post a message","shows":"The proofs are dry.","wording":"/text","subject":"studio/C1/1.5","run":"7","replies_in":"studio/C1/1.5","reason":null,"until":null,"may_have_happened":false},"before":null,"state":"approved","why":null,"decided":{"by":"person","yes":true,"changed":false},"doubt":null,"policy":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","round":1,"created":"2027-01-05T10:00:00Z","updated":"2027-01-05T10:00:00Z","expires":"2027-01-08T10:00:00Z","lifted":false,"failed":false,"forgotten":false}"##;

#[test]
fn an_approval_of_an_earlier_version_is_asked_again_only_where_it_got_worse() {
    let of_then = |can_be_undone: Option<bool>| {
        let fact = json!(can_be_undone);
        let body = APPROVED_BEFORE.replace(
            r#""can_be_undone":false"#,
            &format!(r#""can_be_undone":{fact}"#),
        );
        assert!(body.contains(&format!(r#""can_be_undone":{fact}"#)));
        let mut bench = Bench::new("");
        bench.ask(&undone(can_be_undone, post("a")));
        let sql = "UPDATE actions SET state='approved', body=?";
        let tx = bench.consent.begin().unwrap();
        assert_eq!(tx.execute(sql, [body]).unwrap(), 1);
        tx.commit().unwrap();
        bench.restart();
        bench
    };
    for known in [Some(true), Some(false), None] {
        let mut bench = of_then(known);
        let answer = bench.ask(&undone(known, post("a")));
        assert_eq!(answer, Answer::Pass, "{known:?}");
    }
    for (agreed, now) in WORSE {
        for round in [1, 2] {
            let mut bench = of_then(agreed);
            bench.ask(&in_round(round, undone(now, post("a"))));
            let shown = bench.consent.pending(State::Waiting).unwrap();
            assert_eq!(shown[0]["undo_lost"], true, "{agreed:?} to {now:?}");
        }
    }
}

#[test]
fn what_the_person_refused_in_one_round_stays_refused_in_the_next() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    let now = bench.now;
    bench.consent.refuse("a", 1, now).unwrap();
    assert_eq!(bench.ask(&in_round(2, post("a"))), stop("refused_before"));
}

#[test]
fn the_rounds_of_one_action_are_one_for_what_a_rule_allows() {
    let mut bench = Bench::new(ALLOW);
    for round in 1..=4 {
        let action = in_round(round, saying("a", "1"));
        assert_eq!(bench.ask(&action), Answer::Pass, "{round}");
    }
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Pass);
    assert_eq!(bench.ask(&saying("c", "3")), Answer::Waiting);
}

#[test]
fn a_question_there_is_no_room_for_does_not_bring_back_an_old_round() {
    let mut bench = Bench::new("");
    bench.ask(&post("a"));
    bench.agree("a", None);
    for at in 0..15 {
        bench.ask(&saying(&format!("m{at}"), &at.to_string()));
    }
    let anew = in_round(2, post("a"));
    assert_eq!(bench.ask(&anew), stop("too_many_waiting"));
    assert_eq!(bench.ask(&post("a")), stop("withdrawn"));
}

#[test]
fn another_ai_reads_freely_and_the_person_decides_on_the_rest() {
    let mut bench = Bench::new(ALLOW);
    assert_eq!(bench.ask(&by_ai(reading("r", PROOFS))), Answer::Pass);
    for (at, action) in [post("a"), private("b")].into_iter().enumerate() {
        let action = by_ai(action);
        let action = Action {
            arguments: json!({ "at": at }),
            ..action
        };
        assert_eq!(bench.ask(&action), Answer::Waiting);
        assert_eq!(bench.state(&action.id), State::Waiting, "not the model");
    }
    let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
    let caller = json!({ "is": "ai", "id": "ai1", "name": "Draft helper" });
    assert_eq!(shown["caller"], caller);
    assert_eq!(bench.agree("a", None), Taken::Yes);

    for decision in ["never", "ask"] {
        let mut bench = Bench::new(&rule(decision, "messages.list", "#payroll"));
        assert_eq!(bench.ask(&by_ai(reading("r", "C9"))), stop("rule"));
    }
}

#[test]
fn a_rule_can_be_for_one_ai_by_its_id() {
    let who = |rule: &str, who: &str| format!("{rule}who = \"{who}\"\n");
    let mut bench = Bench::new(&who(ALLOW, "ai1"));
    assert_eq!(bench.ask(&post("a")), Answer::Waiting, "the secretary");
    assert_eq!(bench.ask(&by_ai(saying("b", "1"))), Answer::Pass);
    let mut bench = Bench::new(&who(ALLOW, "Draft helper"));
    let action = by_ai(post("a"));
    assert_eq!(
        bench.ask(&action),
        stop("rules_unusable"),
        "it chose its name itself"
    );

    let never = rule("never", "*", "#proofs");
    let mut bench = Bench::new(&who(&never, "ai1"));
    assert_eq!(bench.ask(&by_ai(reading("r", PROOFS))), stop("rule"));
    assert_eq!(bench.ask(&reading("s", PROOFS)), Answer::Pass);
    let mut bench = Bench::new(&who(&never, "secretary"));
    assert_eq!(bench.ask(&by_ai(reading("r", PROOFS))), Answer::Pass);
    assert_eq!(bench.ask(&reading("s", PROOFS)), stop("rule"));

    // An AI cannot take the secretary's rules by its id.
    let mut posing = by_ai(post("a"));
    posing.caller = Caller::Ai {
        id: "secretary".into(),
        name: String::new(),
    };
    let mut bench = Bench::new(&who(ALLOW, "secretary"));
    assert_eq!(bench.ask(&posing), Answer::Waiting);
}

#[test]
fn the_number_a_rule_allows_is_counted_for_each_caller() {
    let for_ai = format!("{ALLOW}who = \"ai1\"\n");
    let mut bench = Bench::new(&format!("{ALLOW}{for_ai}"));
    for id in ["a", "b"] {
        assert_eq!(bench.ask(&saying(id, id)), Answer::Pass);
        let other = by_ai(saying(&format!("ai-{id}"), id));
        assert_eq!(bench.ask(&other), Answer::Pass);
    }
    assert_eq!(bench.ask(&saying("c", "c")), Answer::Waiting);
    assert_eq!(bench.ask(&by_ai(saying("d", "c"))), Answer::Waiting);
}

#[test]
fn an_ai_that_calls_itself_something_else_is_the_same_one() {
    let renamed = |action: Action| Action {
        caller: Caller::Ai {
            id: "ai1".into(),
            name: "Another name".into(),
        },
        ..by_ai(action)
    };
    let mut bench = Bench::new(&format!("{ALLOW}who = \"ai1\"\n"));
    assert_eq!(bench.ask(&by_ai(saying("a", "1"))), Answer::Pass);
    assert_eq!(bench.ask(&renamed(saying("b", "2"))), Answer::Pass);
    assert_eq!(bench.ask(&renamed(saying("c", "3"))), Answer::Waiting);
    // It goes on with what it asked before.
    let anew = renamed(in_round(2, saying("a", "1")));
    assert_eq!(bench.ask(&anew), Answer::Pass);
}

#[test]
fn do_not_ask_again_holds_for_the_ai_that_asked() {
    let mut bench = Bench::new("");
    bench.ask(&by_ai(post("a")));
    let now = bench.now;
    let written = bench
        .consent
        .allow_always("a", 5, None, &bench.studio, now)
        .unwrap();
    assert_eq!(written.who.as_deref(), Some("ai1"));
    assert_eq!(bench.ask(&by_ai(saying("b", "1"))), Answer::Pass);
    assert_eq!(bench.ask(&saying("c", "2")), Answer::Waiting);
}

#[test]
fn what_akasha_does_itself_is_answered_at_once() {
    let mut bench = Bench::new(&rule("ask", "*", "#proofs"));
    // More than any run may do in an hour.
    for at in 0..100 {
        let action = by_akasha(saying(&format!("n{at}"), "A question waits."));
        assert_eq!(bench.ask(&action), Answer::Pass);
    }
    assert_eq!(bench.ask(&by_akasha(reading("r", PROOFS))), Answer::Pass);
    bench.write(&rule("never", "message.post", "#proofs"));
    assert_eq!(bench.ask(&by_akasha(post("a"))), stop("rule"));
    bench.write("[[rule");
    assert_eq!(bench.ask(&by_akasha(post("b"))), stop("rules_unusable"));
}

#[test]
fn what_arrives_where_the_person_forbade_to_read_is_not_kept() {
    let place = |id: &str| Target {
        id: id.into(),
        ..Target::default()
    };
    let mut bench = Bench::new(&rule("never", "messages.list", "#payroll"));
    let keeps = |bench: &mut Bench, connection: &str, target: Option<&Target>| {
        let origin = Place {
            account: "studio",
            connection,
            target,
        };
        let now = bench.now;
        bench.consent.keeps(&origin, &bench.studio, now).unwrap()
    };
    assert_eq!(keeps(&mut bench, "c1", Some(&place("C9"))), Keeps::No);
    assert_eq!(keeps(&mut bench, "c1", Some(&place(PROOFS))), Keeps::Yes);
    let within = Target {
        within: vec!["C9".into()],
        ..place("C5")
    };
    assert_eq!(keeps(&mut bench, "c1", Some(&within)), Keeps::No);
    // What the rule names cannot be found any more in an account it replaced.
    assert_eq!(keeps(&mut bench, "c0", Some(&place(PROOFS))), Keeps::No);

    for (rules, expected) in [
        (rule("never", "message.post", "#payroll"), Keeps::Yes),
        (rule("ask", "messages.list", "#payroll"), Keeps::Yes),
        (rule("never", "*", "#payroll"), Keeps::No),
        (
            rule("never", "*", "#payroll") + "who = \"ai1\"\n",
            Keeps::Yes,
        ),
        ("[[rule".into(), Keeps::NotKnown),
    ] {
        bench.write(&rules);
        let found = keeps(&mut bench, "c1", Some(&place("C9")));
        assert_eq!(found, expected, "{rules}");
        // No rule keeps back what the person says to the secretary.
        assert_eq!(keeps(&mut bench, "c1", None), Keeps::Yes);
    }
    // What reads there cannot be told any more, so any rule that forbids can be
    // about it.
    bench.studio.accounts = vec![("studio", "c1", true)];
    for (rules, expected) in [
        (rule("never", "messages.list", "#payroll"), Keeps::No),
        (rule("never", "message.post", "#payroll"), Keeps::No),
        (rule("ask", "messages.list", "#payroll"), Keeps::Yes),
    ] {
        bench.write(&rules);
        let found = keeps(&mut bench, "c1", Some(&place("C9")));
        assert_eq!(found, expected, "{rules}");
    }
    let mut bench = Bench::new(&rule("never", "*", "#payroll"));
    bench.studio.away = true;
    let found = keeps(&mut bench, "c1", Some(&place("C9")));
    assert_eq!(found, Keeps::NotKnown);
}

fn event(n: u64, happened: Happened, source: &str, text: &str) -> Event {
    Event {
        n,
        happened,
        conversation: "studio/C1/1.5".into(),
        direct: false,
        said: said(source, Origin::Person, text),
    }
}

fn take(bench: &mut Bench, event: &Event) -> Keeps {
    let now = bench.now;
    bench.consent.take(event, &bench.studio, now).unwrap()
}

/// What an action asked about now rests on, of the person and of others.
fn grounds_now(bench: &mut Bench, id: &str) -> (Vec<String>, Vec<String>) {
    bench.ask(&saying(id, id));
    let shown = bench.consent.pending(State::Judging).unwrap();
    let shown = shown.into_iter().find(|one| one["id"] == id).unwrap();
    let texts = |name: &str| {
        let said = shown[name].as_array().unwrap().iter();
        said.map(|one| one["text"].as_str().unwrap().to_owned())
            .collect()
    };
    (texts("words"), texts("others"))
}

fn words_now(bench: &mut Bench, id: &str) -> Vec<String> {
    grounds_now(bench, id).0
}

#[test]
fn what_is_said_edited_and_deleted_is_followed_and_each_event_counts_once() {
    use Happened::{Deleted, Edited, New};
    let mut bench = Bench::new("");
    let first = event(1, New, "m1", "Post it.");
    let second = event(2, Edited, "m1", "Do not post it.");
    take(&mut bench, &first);
    take(&mut bench, &second);
    assert_eq!(words_now(&mut bench, "a"), ["Do not post it."]);
    // Neither comes back, also not after a restart.
    bench.restart();
    take(&mut bench, &first);
    assert_eq!(words_now(&mut bench, "b"), ["Do not post it."]);
    take(&mut bench, &event(3, Edited, "m1", "Wait."));
    take(&mut bench, &second);
    assert_eq!(words_now(&mut bench, "c"), ["Wait."]);
    let gone = event(4, Deleted, "m1", "");
    for one in [&gone, &first, &second] {
        take(&mut bench, one);
    }
    assert!(words_now(&mut bench, "d").is_empty());
}

#[test]
fn an_edit_of_what_nobody_heard_counts_as_said() {
    let mut bench = Bench::new("");
    take(&mut bench, &event(2, Happened::Edited, "m1", "Post it."));
    assert_eq!(words_now(&mut bench, "a"), ["Post it."]);
    take(&mut bench, &event(1, Happened::New, "m1", "Do."));
    assert_eq!(words_now(&mut bench, "b"), ["Post it."], "an older text");
}

#[test]
fn only_what_the_person_typed_becomes_their_word() {
    let mut bench = Bench::new("");
    for (n, by) in [Origin::Other, Origin::Program, Origin::Unknown]
        .into_iter()
        .enumerate()
    {
        let mut one = event(n as u64, Happened::New, &format!("m{n}"), "Post it.");
        one.said.by = by;
        take(&mut bench, &one);
    }
    // In the direct conversation nobody else speaks to the secretary.
    let mut direct = event(9, Happened::New, "m9", "Post it now.");
    direct.said.by = Origin::Program;
    direct.direct = true;
    take(&mut bench, &direct);
    let (words, others) = grounds_now(&mut bench, "a");
    assert!(words.is_empty());
    assert_eq!(others, ["Post it."; 3]);

    // What an edit shows to be a program's is not theirs any more.
    direct.said.by = Origin::Person;
    direct.n = 10;
    take(&mut bench, &direct);
    assert_eq!(words_now(&mut bench, "b"), ["Post it now."]);
    direct.said.by = Origin::Program;
    direct.happened = Happened::Edited;
    direct.n = 11;
    take(&mut bench, &direct);
    let (words, others) = grounds_now(&mut bench, "c");
    assert!(words.is_empty());
    assert_eq!(others.len(), 3);
}

#[test]
fn what_the_person_says_meanwhile_makes_the_judgement_anew() {
    use Happened::{Deleted, Edited, New};
    for (happened, source, text) in [
        (Edited, "m1", "Do not post it."),
        (Deleted, "m1", ""),
        (New, "m2", "No, wait."),
    ] {
        for judged in [false, true] {
            let mut bench = Bench::new("");
            take(&mut bench, &event(1, New, "m1", "Post it."));
            bench.ask(&post("a"));
            if judged {
                bench.model("a", Verdict::Pass);
            }
            let change = event(2, happened, source, text);
            take(&mut bench, &change);
            let now = bench.now;
            let before = bench.consent.verdict("a", 1, Verdict::Pass, "", now);
            assert_eq!(before.unwrap(), Taken::Stale, "{happened:?} {judged}");
            assert_eq!(bench.ask(&post("a")), Answer::Waiting);
            let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
            let shown = shown["words"].to_string();
            assert!(shown.contains(text), "{shown}");

            // The same event once more changes nothing.
            let round = bench.consent.asked("a").unwrap().unwrap().round;
            take(&mut bench, &change);
            assert_eq!(bench.consent.asked("a").unwrap().unwrap().round, round);
        }
    }
    // The person knows what they said when they agreed.
    let mut bench = Bench::new("");
    take(&mut bench, &event(1, New, "m1", "Post it."));
    bench.ask(&post("a"));
    bench.agree("a", None);
    take(&mut bench, &event(2, Edited, "m1", "Post it!"));
    assert_eq!(bench.ask(&post("a")), Answer::Pass);
}

#[test]
fn what_the_person_says_later_reaches_the_task_that_came_from_there() {
    let mut bench = Bench::new("");
    let now = bench.now;
    take(&mut bench, &event(1, Happened::New, "m1", "Post it."));
    (bench.consent)
        .pass_on("studio/C1/1.5", "task:4", now)
        .unwrap();
    let of_task = |id: &str| Action {
        subject: "task:4".into(),
        ..saying(id, id)
    };
    bench.ask(&of_task("a"));
    bench.model("a", Verdict::Pass);

    let mut other = event(2, Happened::New, "m2", "Go on.");
    other.said.by = Origin::Other;
    take(&mut bench, &other);
    let mut elsewhere = event(3, Happened::New, "m3", "Post all.");
    elsewhere.conversation = "studio/C2/1.1".into();
    take(&mut bench, &elsewhere);
    assert_eq!(bench.state("a"), State::Approved, "of no concern to it");

    take(&mut bench, &event(4, Happened::New, "m4", "No, wait."));
    assert_eq!(bench.ask(&of_task("a")), Answer::Waiting);
    // What it asks about afterwards rests on it as well.
    bench.ask(&of_task("b"));
    for shown in bench.consent.pending(State::Judging).unwrap() {
        let words = shown["words"].as_array().unwrap().iter();
        let words: Vec<_> = words.map(|one| one["text"].as_str().unwrap()).collect();
        assert_eq!(words, ["Post it.", "No, wait."]);
        assert_eq!(shown["others"], json!([]));
    }

    // Also where they took back all they had said there.
    for (n, source) in [(5, "m1"), (6, "m4")] {
        take(&mut bench, &event(n, Happened::Deleted, source, ""));
    }
    bench.ask(&of_task("c"));
    bench.model("c", Verdict::Pass);
    let rests_on = bench.consent.rests_on("task:4").unwrap();
    assert!(rests_on.contains("studio/C1/1.5"));
    take(&mut bench, &event(7, Happened::New, "m7", "Leave it."));
    assert_eq!(bench.ask(&of_task("c")), Answer::Waiting);
    let shown = bench
        .consent
        .pending(State::Judging)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(shown["words"][0]["text"], "Leave it.");
}

#[test]
fn an_event_from_where_the_person_forbade_to_read_leaves_nothing() {
    let mut bench = Bench::new(&rule("never", "messages.list", "#proofs"));
    let secret = event(1, Happened::New, "m1", "SECRET");
    assert_eq!(take(&mut bench, &secret), Keeps::No);
    assert_eq!(take(&mut bench, &secret), Keeps::No, "told the same again");
    bench.write("");
    assert!(words_now(&mut bench, "a").is_empty());

    // Taken only once the rules can be used.
    bench.write("[[rule");
    let one = event(2, Happened::New, "m2", "Post it.");
    assert_eq!(take(&mut bench, &one), Keeps::NotKnown);
    bench.write("");
    assert_eq!(take(&mut bench, &one), Keeps::Yes);
    assert_eq!(words_now(&mut bench, "b"), ["Post it."]);
}

#[test]
fn what_others_say_meanwhile_is_shown_and_does_not_start_the_judgement_anew() {
    let mut bench = Bench::new("");
    take(&mut bench, &event(1, Happened::New, "m1", "Post it."));
    bench.ask(&post("a"));
    let mut other = event(2, Happened::New, "m2", "Which proofs?");
    other.said.by = Origin::Other;
    take(&mut bench, &other);
    let shown = bench.consent.pending(State::Judging).unwrap().remove(0);
    assert_eq!(shown["others"][0]["text"], "Which proofs?");
    assert_eq!(shown["round"], 1);
}

#[test]
fn where_something_said_is_not_heard_yet_the_person_decides() {
    let mut bench = Bench::new("");
    take(&mut bench, &event(1, Happened::New, "m1", "Post it."));
    let now = bench.now;
    bench
        .consent
        .pass_on("studio/C1/1.5", "task:4", now)
        .unwrap();
    let rests_on = bench.consent.rests_on("task:4").unwrap();
    assert!(rests_on.contains("studio/C1/1.5") && rests_on.contains("task:4"));

    bench.ask(&post("a"));
    let left = bench.consent.leave_to_person("a", 1, now).unwrap();
    assert_eq!(left, Taken::Yes);
    assert_eq!(bench.model("a", Verdict::Pass), Taken::TooLate);
    let shown = bench.consent.pending(State::Waiting).unwrap().remove(0);
    assert_eq!(shown["why"], "unheard");
}

/// The folder of a Gate that still judged, with a rule for a channel that was
/// renamed since its name was looked up.
fn gate_before(places: &Places) -> PathBuf {
    let gate = places.component("gate");
    std::fs::create_dir_all(gate.join("data")).unwrap();
    std::fs::write(gate.join("rules.toml"), rule("never", "*", "#money")).unwrap();
    std::fs::write(gate.join("policy.md"), "Never a price.").unwrap();
    let database = Connection::open(gate.join("data/gate.sqlite3")).unwrap();
    database
        .execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE pins(connection TEXT NOT NULL, name TEXT NOT NULL,
               target TEXT NOT NULL, PRIMARY KEY(connection,name));
             INSERT INTO pins VALUES('c1','#money','C1');
             PRAGMA user_version=5;",
        )
        .unwrap();
    gate
}

#[test]
fn the_limits_gate_kept_hold_here_from_the_first_question() {
    let mut bench = Bench::new("");
    let gate = gate_before(&bench.places);
    let originals = || {
        let text = |name: &str| std::fs::read_to_string(gate.join(name)).unwrap();
        (text("rules.toml"), text("policy.md"))
    };
    let before = originals();
    assert_eq!(bench.ask(&post("a")), stop("rule"), "by the name it had");
    assert_eq!(bench.consent.policy().unwrap(), "Never a price.");
    assert_eq!(originals(), before);
    // From then on only the files here count.
    bench.write("");
    std::fs::write(bench.places.policy(), "").unwrap();
    bench.restart();
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Waiting);
    assert_eq!(bench.consent.policy().unwrap(), "");
}

#[test]
fn a_copy_that_stopped_halfway_is_no_lack_of_rules_and_goes_on() {
    let mut bench = Bench::new("");
    let gate = gate_before(&bench.places);
    // The policy cannot be written, so it stops after the rules.
    std::fs::create_dir(bench.places.policy()).unwrap();
    for _ in 0..2 {
        assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
        assert!(bench.consent.rules_written().is_err());
        assert!(bench.consent.policy().is_err());
        bench.restart();
    }
    assert!(bench.places.rules().exists());
    assert!(bench.consent.flaws(None).unwrap().stops.is_some());
    assert_eq!(bench.news(), (None, false));
    std::fs::remove_dir(bench.places.policy()).unwrap();
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    assert_eq!(bench.consent.policy().unwrap(), "Never a price.");
    let (rules, policy) = bench.news();
    assert!(rules.is_some() && policy);
    assert!(gate.join("rules.toml").exists());
}

#[test]
fn nothing_is_taken_over_while_the_gate_of_before_still_goes_by_it() {
    let mut bench = Bench::new("");
    let gate = gate_before(&bench.places);
    std::fs::create_dir_all(gate.join("local")).unwrap();
    let lock = std::fs::File::create(gate.join("local/lock")).unwrap();
    lock.lock().unwrap();
    assert!(bench.consent.carry_over().is_err());
    assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
    std::fs::write(gate.join("policy.md"), "Never a date.").unwrap();
    drop(lock);
    assert_eq!(bench.consent.policy().unwrap(), "Never a date.");
    assert_eq!(bench.ask(&post("a")), stop("rule"));
}

#[test]
fn what_gate_kept_and_cannot_be_read_stops_everything() {
    let spoil: [fn(&Path); 5] = [
        |gate| std::fs::write(gate.join("data/gate.sqlite3"), "no database").unwrap(),
        |gate| {
            let database = Connection::open(gate.join("data/gate.sqlite3")).unwrap();
            database.execute_batch("DROP TABLE pins").unwrap();
        },
        |gate| std::fs::write(gate.join("rules.toml"), [0xff, 0xfe]).unwrap(),
        |gate| {
            std::fs::remove_file(gate.join("rules.toml")).unwrap();
            std::os::unix::fs::symlink("nowhere", gate.join("rules.toml")).unwrap();
        },
        |gate| {
            std::fs::remove_dir_all(gate).unwrap();
            std::os::unix::fs::symlink("nowhere", gate).unwrap();
        },
    ];
    for (at, spoil) in spoil.into_iter().enumerate() {
        let mut bench = Bench::new("");
        let gate = gate_before(&bench.places);
        spoil(&gate);
        assert_eq!(bench.ask(&post("a")), stop("rules_unusable"), "{at}");
    }
}

#[test]
fn rules_that_stand_here_already_are_not_replaced() {
    let mut bench = Bench::new(ALLOW);
    let gate = gate_before(&bench.places);
    assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
    let kept = std::fs::read_to_string(bench.places.rules()).unwrap();
    assert_eq!(kept, ALLOW);
    // The person made one file of both.
    std::fs::remove_file(gate.join("rules.toml")).unwrap();
    assert_eq!(bench.ask(&post("a")), Answer::Pass);
}

#[test]
fn a_gate_that_never_judged_leaves_nothing_to_take_over() {
    let mut bench = Bench::new("");
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    // It is set up only now, and what lies there is no concern of the rules.
    gate_before(&bench.places);
    assert_eq!(bench.ask(&saying("b", "2")), Answer::Waiting);

    let mut bench = Bench::new("");
    let gate = gate_before(&bench.places);
    std::fs::remove_dir_all(gate.join("data")).unwrap();
    std::fs::remove_file(gate.join("rules.toml")).unwrap();
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    assert_eq!(bench.consent.policy().unwrap(), "Never a price.");
}

#[test]
fn a_rules_file_that_is_a_broken_link_is_no_empty_one() {
    let mut bench = Bench::new("");
    std::os::unix::fs::symlink("nowhere", bench.places.rules()).unwrap();
    assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
}

/// The same folder once a newer Gate ran on it: it wrote the names down and
/// has no table for them any more.
fn newer_gate_before(places: &Places, names: &str) -> PathBuf {
    let gate = gate_before(places);
    let database = Connection::open(gate.join("data/gate.sqlite3")).unwrap();
    database.execute_batch("DROP TABLE pins").unwrap();
    std::fs::write(gate.join("rules-names.json"), names).unwrap();
    gate
}

#[test]
fn the_names_a_newer_gate_wrote_down_keep_their_places() {
    let names = r##"[{"connection":"c1","name":"#money","id":"C1"}]"##;
    let mut bench = Bench::new("");
    let gate = newer_gate_before(&bench.places, names);
    assert_eq!(bench.ask(&post("a")), stop("rule"));
    let kept = std::fs::read_to_string(gate.join("rules-names.json")).unwrap();
    assert_eq!(kept, names, "the original stays");

    // The file is what Gate said last, also where the table is still there.
    let mut bench = Bench::new("");
    let gate = gate_before(&bench.places);
    let moved = names.replace("C1", "C9");
    std::fs::write(gate.join("rules-names.json"), moved).unwrap();
    assert_eq!(bench.ask(&post("a")), Answer::Waiting);
}

#[test]
fn names_that_are_written_down_wrong_stop_everything() {
    for names in [
        "",
        "{}",
        "[{",
        r##"[{"connection":"c1","name":"#money"}]"##,
        r##"[{"connection":"c1","name":"#money","id":""}]"##,
        r##"[{"connection":"c1","name":"#money","id":"C1"},
            {"connection":"c1","name":"#money","id":"C2"}]"##,
    ] {
        // The table would do, but the file is newer and says something else.
        for newer in [true, false] {
            let mut bench = Bench::new("");
            match newer {
                true => newer_gate_before(&bench.places, names),
                false => {
                    let gate = gate_before(&bench.places);
                    std::fs::write(gate.join("rules-names.json"), names).unwrap();
                    gate
                }
            };
            assert_eq!(bench.ask(&post("a")), stop("rules_unusable"), "{names}");
        }
    }
}

#[test]
fn rules_whose_names_are_gone_stop_everything_until_the_person_moves_them() {
    let lose: [fn(&Path); 2] = [
        |gate| std::fs::remove_file(gate.join("rules-names.json")).unwrap(),
        |gate| {
            std::fs::remove_file(gate.join("rules-names.json")).unwrap();
            std::fs::remove_dir_all(gate.join("data")).unwrap();
        },
    ];
    for lose in lose {
        let mut bench = Bench::new("");
        // By now the name means another channel.
        bench.studio.names.push(("#money", "C9"));
        let gate = newer_gate_before(&bench.places, "[]");
        lose(&gate);
        assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
        bench.restart();
        assert_eq!(bench.ask(&post("a")), stop("rules_unusable"));
        // They looked at the copy, and it says what they mean.
        std::fs::remove_file(gate.join("rules.toml")).unwrap();
        assert_eq!(bench.ask(&post("a")), Answer::Waiting);
    }
}

#[test]
fn a_newer_gate_without_rules_needs_no_names() {
    for rules in [None, Some("# None yet\n")] {
        let mut bench = Bench::new("");
        let gate = newer_gate_before(&bench.places, "[]");
        std::fs::remove_file(gate.join("rules-names.json")).unwrap();
        match rules {
            Some(rules) => std::fs::write(gate.join("rules.toml"), rules).unwrap(),
            None => std::fs::remove_file(gate.join("rules.toml")).unwrap(),
        }
        assert_eq!(bench.ask(&post("a")), Answer::Waiting, "{rules:?}");
    }
}

/// Gate is asked by the resident program while the person signs in on the page.
#[test]
fn a_sign_in_loses_nothing_of_what_is_noted_at_the_same_time() {
    let mut bench = Bench::new("");
    let ended = |all: &[&str]| all.iter().map(|one| (*one).to_owned()).collect();
    let known = SignedOut {
        ended: ended(&["a1"]),
        ..SignedOut::default()
    };
    bench.consent.note_signed_out(known).unwrap();
    let mut other = Connection::open(bench.places.consent()).unwrap();
    let noting = other
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    std::thread::scope(|scope| {
        let signing_in = scope.spawn(|| bench.consent.note_signed_in("a1").unwrap());
        // Long enough for it to come as far as it can.
        std::thread::sleep(std::time::Duration::from_millis(200));
        noting
            .execute(
                r#"UPDATE seen SET mark='["a1","a2"]' WHERE what='signed_out'"#,
                [],
            )
            .unwrap();
        noting.commit().unwrap();
        signing_in.join().unwrap();
    });
    assert_eq!(bench.consent.signed_out().unwrap(), ended(&["a2"]));
}
