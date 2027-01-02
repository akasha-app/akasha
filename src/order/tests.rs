use super::*;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Instant;

/// How a model behaves.
#[derive(Clone, Debug)]
enum Is {
    Well,
    /// Fails with the code, whatever it is asked.
    Away(&'static str),
    /// Says nothing for as long as it may.
    Silent,
    /// Fails at everything after so many seconds.
    Slow(u64),
    /// Fails at every question but the probe.
    Beaten(&'static str),
    Saying(&'static str),
}

/// Models that stand in, which are named for how the test calls them.
struct Stage(Mutex<Scene>);

struct Scene {
    now: Timestamp,
    is: HashMap<String, Is>,
    asked: Vec<(String, bool)>,
    given: Vec<u64>,
}

impl Reach for Stage {
    fn put(&self, agent: &Agent, question: &str, limit: Duration) -> Result<String> {
        let mut scene = self.0.lock().unwrap();
        let name = agent.model.clone().unwrap();
        let probes = question == PROBE;
        scene.asked.push((name.clone(), probes));
        scene.given.push(limit.as_secs());
        let away = |code| Err(failed(Role::Triage, code));
        match scene.is.get(&name).cloned().unwrap_or(Is::Well) {
            Is::Well => Ok(format!("by {name}")),
            Is::Beaten(_) if probes => Ok("ready".into()),
            Is::Away(code) | Is::Beaten(code) => away(code),
            Is::Silent => {
                scene.now += SignedDuration::try_from(limit).unwrap();
                away("no_answer")
            }
            Is::Slow(seconds) => {
                let taken = limit.min(Duration::from_secs(seconds));
                scene.now += SignedDuration::try_from(taken).unwrap();
                away("agent_failed")
            }
            Is::Saying(words) => Ok(words.into()),
        }
    }

    fn now(&self) -> Timestamp {
        self.0.lock().unwrap().now
    }
}

struct Lab {
    _dir: tempfile::TempDir,
    order: Order,
    stage: Arc<Stage>,
}

impl Lab {
    /// Models of Triage, each written as its name and what else is set.
    fn of(models: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let models = models
            .iter()
            .map(|(name, rest)| format!("{{ kind = \"pi\", model = \"{name}\"{rest} }}"));
        let models = models.collect::<Vec<_>>().join(", ");
        let text = format!("[models]\nsecretary.kind = \"claude\"\ntriage = [{models}]");
        let stage = Arc::new(Stage(Mutex::new(Scene {
            now: Timestamp::now(),
            is: HashMap::new(),
            asked: Vec::new(),
            given: Vec::new(),
        })));
        let order = Order {
            places,
            config: Config::parse(&text).unwrap(),
            role: Role::Triage,
            limit: ask::LIMIT,
            reach: stage.clone(),
        };
        Self {
            _dir: dir,
            order,
            stage,
        }
    }

    fn new() -> Self {
        Self::of(&[("one", ""), ("two", "")])
    }

    fn scene(&self) -> MutexGuard<'_, Scene> {
        self.stage.0.lock().unwrap()
    }

    fn set(&self, model: &str, is: Is) {
        self.scene().is.insert(model.into(), is);
    }

    /// Who answers, or the code of why nobody does, and which were asked.
    fn ask(&self) -> (std::result::Result<String, String>, String) {
        self.scene().asked.clear();
        let answer = self.order.ask("What is it worth?");
        let asked = self.scene().asked.clone();
        let asked = asked.iter().map(|(name, probes)| match probes {
            true => format!("{name}?"),
            false => name.clone(),
        });
        let asked = asked.collect::<Vec<_>>().join(" ");
        let who = answer.map(|answer| answer.by.trim_start_matches("pi ").into());
        (who.map_err(|error| code(&error)), asked)
    }

    fn expect(&self, who: std::result::Result<&str, &str>, asked: &str) {
        let (answered, of) = self.ask();
        let answered = answered.as_ref().map(String::as_str);
        assert_eq!(
            (answered.map_err(|code| code.as_str()), of.as_str()),
            (who, asked)
        );
    }

    fn pass(&self, time: SignedDuration) {
        self.scene().now += time;
    }

    fn pause(&self, place: usize) -> Option<Pause> {
        let records = Records::open(&self.order.places).unwrap();
        let model = standing::digest_of(&self.order.models()[place]);
        records.pause_of(Role::Triage, &model).unwrap()
    }

    /// How long the model is passed over from its last failure on.
    fn paused(&self, place: usize) -> Option<i64> {
        let pause = self.pause(place)?;
        Some(pause.until.duration_since(pause.last).as_mins())
    }

    /// Asks once more, and waits until what is tried beside that is done.
    fn ask_beside(&self, who: &str) {
        let before = self.pause(0).unwrap();
        let (answered, asked) = self.ask();
        assert_eq!(answered.as_deref(), Ok(who));
        let real = asked.split(' ').any(|one| one == "one");
        assert!(!real, "the question itself tries nobody out: {asked}");
        let began = Instant::now();
        // A claim lasts a minute and the shortest pause five.
        while self.pause(0).is_some_and(|now| now.times == before.times) {
            assert!(began.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
    }
}

#[test]
fn the_first_that_works_answers_and_no_other_is_asked() {
    let lab = Lab::new();
    lab.expect(Ok("one"), "one");
    lab.set("two", Is::Away("signed_out"));
    lab.expect(Ok("one"), "one");
}

#[test]
fn what_an_answer_says_never_has_another_one_asked() {
    let lab = Lab::new();
    for words in ["I would rather not", "{\"verdicts\":[]}", "{"] {
        lab.set("one", Is::Saying(words));
        lab.expect(Ok("one"), "one");
    }
    lab.set("one", Is::Away(ask::UNREADABLE));
    lab.expect(Err(ask::UNREADABLE), "one");
}

#[test]
fn a_question_that_one_fails_at_goes_to_no_other_while_it_answers_the_probe() {
    let lab = Lab::new();
    for code in ["no_answer", "agent_failed"] {
        lab.set("one", Is::Beaten(code));
        lab.expect(Err(code), "one one?");
        assert_eq!(lab.pause(0), None, "nor does a later one");
    }
}

#[test]
fn one_that_answers_nothing_at_all_is_passed_over_for_a_while() {
    for is in [Is::Away("agent_failed"), Is::Silent, Is::Saying(" ")] {
        let lab = Lab::new();
        lab.set("one", is.clone());
        lab.expect(Ok("two"), "one one? two");
        lab.expect(Ok("two"), "two");
        assert_eq!(lab.paused(0), Some(5), "{is:?}");
    }
}

#[test]
fn a_clear_reason_needs_no_probe() {
    for (code, minutes) in [
        ("signed_out", 60),
        ("unpaid", 60),
        ("usage_limit", 60),
        ("no_program", 5),
    ] {
        let lab = Lab::new();
        lab.set("one", Is::Away(code));
        lab.expect(Ok("two"), "one two");
        assert_eq!(lab.paused(0), Some(minutes), "{code}");
    }
}

#[test]
fn one_that_answers_the_probe_again_gets_the_next_question() {
    let lab = Lab::new();
    lab.set("one", Is::Away("agent_failed"));
    lab.ask().0.unwrap();
    lab.set("one", Is::Well);
    lab.expect(Ok("two"), "two");
    lab.pass(SignedDuration::from_mins(5));
    lab.ask_beside("two");
    assert_eq!(lab.pause(0), None);
    lab.expect(Ok("one"), "one");
}

#[test]
fn one_that_stays_away_is_tried_ever_less_often() {
    let lab = Lab::new();
    lab.set("one", Is::Away("agent_failed"));
    lab.ask().0.unwrap();
    let since = lab.pause(0).unwrap().since;
    for minutes in [10, 20, 30, 30] {
        lab.pass(SignedDuration::from_mins(lab.paused(0).unwrap()));
        lab.ask_beside("two");
        assert_eq!(lab.paused(0), Some(minutes));
    }
    assert_eq!(lab.pause(0).unwrap().since, since);
}

#[test]
fn questions_that_fail_side_by_side_count_as_one_failure() {
    let lab = Lab::new();
    let records = Records::open(&lab.order.places).unwrap();
    let began = lab.scene().now;
    lab.pass(SignedDuration::from_secs(1));
    for _ in 0..2 {
        let first = &lab.order.models()[0];
        lab.order
            .pause(&records, first, "agent_failed", began)
            .unwrap();
    }
    assert_eq!(lab.paused(0), Some(5));
}

#[test]
fn one_that_answers_after_it_failed_beside_is_passed_over_no_longer() {
    for is in [Is::Well, Is::Away(ask::UNREADABLE)] {
        let lab = Lab::new();
        lab.set("one", is);
        let records = Records::open(&lab.order.places).unwrap();
        let now = lab.scene().now;
        let first = &lab.order.models()[0];
        lab.order
            .pause(&records, first, "agent_failed", now)
            .unwrap();
        // It was chosen before the other question failed.
        let tried = lab.order.try_one(&records, 0, "And this?", now + TOTAL);
        assert!(matches!(tried, Ok(Tried::Settled(_))));
        assert_eq!(lab.pause(0), None);
    }
}

#[test]
fn one_without_calls_left_is_passed_over_for_the_day_alone() {
    let lab = Lab::of(&[("one", ", per_day = 1"), ("two", ", per_day = 2")]);
    lab.expect(Ok("one"), "one");
    lab.expect(Ok("two"), "two");
    lab.expect(Ok("two"), "two");
    assert_eq!(lab.pause(0), None);
    lab.expect(Err(ask::SPENT), "");
}

#[test]
fn the_calls_of_a_model_stay_its_own_in_another_place() {
    let mut lab = Lab::of(&[("one", ", per_day = 1"), ("two", ", per_day = 1")]);
    lab.expect(Ok("one"), "one");
    lab.order.config.models.triage.swap(0, 1);
    lab.expect(Ok("two"), "two");
    lab.expect(Err(ask::SPENT), "");
}

#[test]
fn the_probe_counts_as_a_call() {
    let lab = Lab::of(&[("one", ", per_day = 2"), ("two", "")]);
    lab.set("one", Is::Beaten("agent_failed"));
    lab.expect(Err("agent_failed"), "one one?");
    lab.expect(Ok("two"), "two");
}

#[test]
fn all_together_get_their_time_and_no_more() {
    let lab = Lab::of(&[("one", ""), ("two", ""), ("three", "")]);
    for model in ["one", "two", "three"] {
        lab.set(model, Is::Silent);
    }
    lab.expect(Err("no_answer"), "one one? two two?");
    assert_eq!(lab.scene().given, [120, 30, 120, 30]);
    assert_eq!(lab.pause(2), None, "it was not asked");
}

#[test]
fn the_time_of_all_holds_the_probe_too() {
    let lab = Lab::of(&[("one", ""), ("two", ""), ("three", "")]);
    for model in ["one", "two", "three"] {
        lab.set(model, Is::Slow(100));
    }
    let began = lab.scene().now;
    lab.expect(Err("agent_failed"), "one one? two two? three three?");
    assert_eq!(lab.scene().given, [120, 30, 120, 30, 10, 30]);
    assert_eq!(lab.scene().now.duration_since(began).as_secs(), 300);
}

#[test]
fn nothing_is_tried_out_beside_a_question_whose_time_is_over() {
    let lab = Lab::of(&[("one", ""), ("two", ""), ("three", "")]);
    let records = Records::open(&lab.order.places).unwrap();
    let (now, third) = (lab.scene().now, &lab.order.models()[2]);
    lab.order
        .pause(&records, third, "agent_failed", now)
        .unwrap();
    lab.pass(SignedDuration::from_mins(5));
    for model in ["one", "two"] {
        lab.set(model, Is::Silent);
    }
    lab.expect(Err("no_answer"), "one one? two two?");
}

#[test]
fn where_all_were_passed_over_one_that_is_back_answers_at_once() {
    let lab = Lab::new();
    lab.set("one", Is::Away("agent_failed"));
    lab.set("two", Is::Away("usage_limit"));
    lab.expect(Err("agent_failed"), "one one? two");
    lab.expect(Err("agent_failed"), "");
    lab.pass(SignedDuration::from_mins(5));
    lab.set("one", Is::Well);
    lab.expect(Ok("one"), "one? one");
}

#[test]
fn that_trying_soon_is_of_no_use_is_told_only_where_it_holds_for_all() {
    let told = |codes: &[&str]| {
        let codes: Vec<String> = codes.iter().map(|code| (*code).into()).collect();
        reason(&codes).to_owned()
    };
    assert_eq!(told(&["signed_out", "agent_failed"]), "agent_failed");
    assert_eq!(told(&[ask::SPENT, "signed_out"]), "signed_out");
    assert_eq!(told(&[ask::SPENT, ask::SPENT]), ask::SPENT);
}

#[test]
fn those_that_share_a_login_are_passed_over_together() {
    let text = r#"
        [models]
        secretary.kind = "claude"
        triage = [
          { kind = "claude", model = "one" },
          { kind = "claude", model = "two" },
          { kind = "claude", model = "three", env = ["OTHER"] },
        ]
    "#;
    for code in ["signed_out", "unpaid"] {
        let mut lab = Lab::new();
        lab.order.config = Config::parse(text).unwrap();
        lab.set("one", Is::Away(code));
        let (who, asked) = lab.ask();
        assert_eq!(
            (who.unwrap().as_str(), asked.as_str()),
            ("claude three", "one three")
        );
        assert_eq!(lab.paused(1), Some(60));
    }
    // A plan can have a limit for one model alone.
    for code in ["usage_limit", "agent_failed"] {
        let mut lab = Lab::new();
        lab.order.config = Config::parse(text).unwrap();
        lab.set("one", Is::Away(code));
        let (who, _) = lab.ask();
        assert_eq!(who.unwrap(), "claude two", "{code}");
        assert_eq!(lab.pause(1), None);
    }
}

#[test]
fn a_new_login_is_looked_at_before_the_time_is_over() {
    let lab = Lab::new();
    lab.scene().now -= SignedDuration::from_mins(5);
    lab.set("one", Is::Away("signed_out"));
    lab.ask().0.unwrap();
    lab.set("one", Is::Well);
    lab.expect(Ok("two"), "two");
    let agent = &lab.order.models()[0];
    let state = lab.order.places.agent(Role::Triage, agent.kind);
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("auth.json"), "{}").unwrap();
    lab.ask_beside("two");
    lab.expect(Ok("one"), "one");
}

#[test]
fn other_settings_begin_anew() {
    let mut lab = Lab::new();
    lab.set("one", Is::Away("agent_failed"));
    lab.ask().0.unwrap();
    lab.set("one", Is::Well);
    lab.order.config.models.triage[0].hosts = vec!["m5.example:8000".into()];
    lab.expect(Ok("one"), "one");
    lab.order.config.models.triage[0].hosts.clear();
    lab.order.config.models.triage.swap(0, 1);
    lab.expect(Ok("two"), "two");
    assert!(lab.pause(1).is_some(), "another place changes nothing");
}
