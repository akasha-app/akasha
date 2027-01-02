//! Shows the person what runs, what waits and why nothing happens.

use crate::config::{Config, Role};
use crate::error::Result;
use crate::inbox::{Inbox, State};
use crate::outside;
use crate::places::Places;
use crate::records::{Job, Records, Run, Usage, Whose};
use crate::run::midnight;
use crate::serve::Report;
use crate::service::{self, Registered};
use crate::standing::{self, Unable};
use crate::tasks::Tasks;
use crate::wake::{Waiting, Why};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

const LATEST: u32 = 10;

/// The check of what others wrote, among the problems.
pub(crate) const SCREENING: &str = "screening";

#[derive(Serialize)]
pub struct Status {
    /// Since when `akasha serve` runs, or null when it does not.
    pub serving: Option<Timestamp>,
    /// How it is registered to start when the person logs in, or null.
    pub at_login: Option<Registered>,
    /// What does not work, with the code of its error. An agent in `unable`
    /// stands here as well.
    pub problems: BTreeMap<String, String>,
    /// The agents that cannot work.
    pub unable: Vec<Unable>,
    /// How many messages of the person wait for an answer of the secretary,
    /// with none under way.
    pub unanswered: usize,
    pub today: BTreeMap<&'static str, Today>,
    /// Each model of a role that has several, in the order they are tried.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<OneOf>,
    pub running: Vec<Shown>,
    pub waiting: Vec<Waiting>,
    /// How many questions wait for the person on the Desk, or null when
    /// `akasha serve` does not run to count them.
    pub questions: Option<usize>,
    /// How many items of the Inbox are in each state.
    pub inbox: BTreeMap<&'static str, u32>,
    /// How many reports of finished work the person has not read.
    pub unread_reports: usize,
    pub latest: Vec<Shown>,
    /// How much of the usage limits the latest turn of the secretary and the
    /// latest errand of the crew found spent, of each that told.
    pub usage: BTreeMap<&'static str, Spent>,
}

/// How often a role was started today, and how often it may be, if a number
/// holds it.
#[derive(Clone, Copy, Serialize)]
pub struct Today {
    pub used: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// One of several models of a role.
#[derive(Serialize)]
pub struct OneOf {
    pub role: &'static str,
    /// Where it stands among them, from 1 on.
    pub place: usize,
    pub model: String,
    #[serde(flatten)]
    pub today: Today,
    /// Why it is passed over, where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub passed_over: Option<PassedOver>,
}

#[derive(Serialize)]
pub struct PassedOver {
    pub code: String,
    /// When it first failed since it last answered.
    pub since: Timestamp,
    /// Until when nothing is tried, after which the next question has it tried
    /// again.
    pub until: Timestamp,
}

/// A reading of the usage limits, with the share past which only the
/// person's words get a turn.
#[derive(Serialize)]
pub struct Spent {
    #[serde(flatten)]
    pub usage: Usage,
    pub share: f64,
}

#[derive(Serialize)]
pub struct Shown {
    pub run: i64,
    #[serde(flatten)]
    pub job: Job,
    pub started: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<Timestamp>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub result: Option<crate::records::Ended>,
}

impl From<Run> for Shown {
    fn from(run: Run) -> Self {
        let (ended, result) = run.ended.unzip();
        Self {
            run: run.id,
            job: run.job,
            started: run.created,
            ended,
            result,
        }
    }
}

pub fn status(places: &Places) -> Result<Status> {
    let config = Config::read(&places.config())?;
    let records = Records::open(places)?;
    let report = report(places);
    let midnight = midnight();
    let mut today = BTreeMap::new();
    let mut models = Vec::new();
    for role in Role::ALL {
        let agents = config.models.of(role);
        let mut of_role = Vec::new();
        for (place, agent) in agents.iter().enumerate() {
            let model = standing::digest_of(agent);
            let used = match role {
                Role::Secretary => records.created_since(midnight)?,
                Role::Triage | Role::Gate => records.calls_since(role, &model, midnight)?,
            };
            let limit = agent.per_day;
            let pause = records.pause_of(role, &model)?;
            let pause = pause.filter(|pause| {
                !standing::is_renewed(places, role, agent, &pause.code, pause.last)
            });
            of_role.push(OneOf {
                role: role.name(),
                place: place + 1,
                model: agent.name(),
                today: Today { used, limit },
                passed_over: pause.map(|pause| PassedOver {
                    code: pause.code,
                    since: pause.since,
                    until: pause.until,
                }),
            });
        }
        if of_role.is_empty() {
            continue;
        }
        let used = of_role.iter().map(|one| one.today.used).sum();
        // One without a number leaves them all without.
        let limits = of_role.iter().map(|one| one.today.limit);
        let limit = limits.sum();
        today.insert(role.name(), Today { used, limit });
        if of_role.len() > 1 {
            models.append(&mut of_role);
        }
    }
    if let Some(crew) = &config.models.crew {
        let used = records.errands_since(midnight)?;
        let limit = crew.per_day;
        today.insert("crew", Today { used, limit });
    }
    let running = records
        .open_ended()?
        .into_iter()
        .filter(|run| run.process.is_none_or(|p| p.runs()));
    let inbox = Inbox::open(&places.inbox())?;
    let counts = inbox.counts()?;
    let waiting_items = inbox.waiting()?;
    let unanswered = waiting_items
        .iter()
        .filter(|item| item.said_to_secretary && item.state != State::Running);
    let unable = standing::unable(places, &config, &records)?;
    let share = config.runs.share;
    let mut usage = BTreeMap::new();
    let whose = [
        (
            "secretary",
            Whose::Secretary,
            Some(config.models.secretary.kind),
        ),
        (
            "crew",
            Whose::Crew,
            config.models.crew.as_ref().map(|crew| crew.kind),
        ),
    ];
    for (name, whose, kind) in whose {
        let Some(kind) = kind else { continue };
        if let Some(read) = records.usage(whose, kind)? {
            usage.insert(name, Spent { usage: read, share });
        }
    }
    let questions = report.as_ref().and_then(|report| report.questions);
    let (serving, mut problems, waiting) = match report {
        Some(report) => (Some(report.since), report.problems, report.waiting),
        None => Default::default(),
    };
    // That it was not even asked, with why, says more.
    if !config.models.triage.is_empty() && inbox.check_keeps_failing()? {
        let screening = problems.entry(SCREENING.into());
        screening.or_insert_with(|| "failing".into());
    }
    problems.extend(
        unable
            .iter()
            .map(|one| (one.problem().into(), one.code.clone())),
    );
    Ok(Status {
        serving,
        at_login: service::registered(places),
        problems,
        unable,
        unanswered: unanswered.count(),
        today,
        models,
        running: running.map(Shown::from).collect(),
        waiting,
        questions,
        inbox: counts
            .into_iter()
            .map(|(state, n)| (state.name(), n))
            .collect(),
        unread_reports: unread(places)?,
        latest: records
            .latest(LATEST)?
            .into_iter()
            .map(Shown::from)
            .collect(),
        usage,
    })
}

/// What `akasha serve` says about itself, if it runs.
pub(crate) fn report(places: &Places) -> Option<Report> {
    let report = std::fs::read(places.report()).ok()?;
    let report: Report = serde_json::from_slice(&report).ok()?;
    // What an ended one said last is not true any more.
    report.process.runs().then_some(report)
}

/// That an agent cannot work, since when, and what the person can do.
pub(crate) fn unable(one: &Unable, messages: usize, time: impl Fn(Timestamp) -> String) -> String {
    let (who, login) = match one.who.as_str() {
        standing::SECRETARY => ("The secretary".into(), "`akasha agent`".into()),
        standing::CREW => ("The crew".into(), "its own command".into()),
        role => (
            format!("The {role} model"),
            format!("`akasha agent {role}`"),
        ),
    };
    let (why, what) = match one.code.as_str() {
        "signed_out" => ("its login has ended", format!("Sign it in with {login}.")),
        "unpaid" => (
            "its plan has ended or a payment is due",
            "Renew or pay where you have the plan.".into(),
        ),
        "usage_limit" => (
            "its usage limit is reached",
            "Wait until the limit starts anew, or raise it.".into(),
        ),
        "no_program" => (
            "its program is not there",
            "Install it, or name it under `program` in config.toml.".into(),
        ),
        code => {
            return format!(
                "{who} cannot work since {}: it fails each time ({code}). It is tried again.{}",
                time(one.since),
                unanswered(one, messages)
            );
        }
    };
    let again = match one.who.as_str() {
        standing::SECRETARY => {
            " It is tried again within an hour, and at once when `akasha serve` is started again."
        }
        _ => "",
    };
    format!(
        "{who} cannot work since {}: {why}. {what}{again}{}",
        time(one.since),
        unanswered(one, messages)
    )
}

fn unanswered(one: &Unable, messages: usize) -> String {
    match messages {
        _ if one.who != standing::SECRETARY => String::new(),
        0 => String::new(),
        1 => " 1 message waits for its answer.".into(),
        n => format!(" {n} messages wait for its answer."),
    }
}

/// What does not work, in words where a code would not tell the person what
/// they miss or can do.
pub(crate) fn trouble(what: &str, code: &str) -> String {
    if what == outside::BOARD {
        let why = match code {
            "refused" => "the rules forbid it",
            "waiting" => "it waits for a decision",
            "missing_permission" => {
                "its account was connected without the permission for boards, so sign in to it again under Accounts in the settings"
            }
            "unknown_answer" => {
                "it answers in a form this version of Akasha does not know, which only a newer one can mend"
            }
            "unknown_board" => {
                "no open board of its owner has the title in the settings, so look at `board` and `owner` of `tracker` there"
            }
            "several_boards" => {
                "its owner has several open boards with the title in the settings, so give the right one a title of its own"
            }
            _ => "look at `tracker` in the settings and at the account",
        };
        return format!("The board of the tasks cannot be read ({code}): {why}.");
    }
    if what == SCREENING {
        let why = match code {
            "daily_limit" => "the Triage model has no questions left today",
            _ => "the check kept failing, also when it was tried again",
        };
        return format!(
            "What others wrote lately could not be checked for words meant to mislead the secretary ({code}): {why}. It reaches the secretary all the same, which is told so. This goes with the next check that works."
        );
    }
    if what != outside::PART {
        return format!("Problem with {what}: {code}");
    }
    let why = match code {
        outside::STARTING => {
            return "Gate is starting. The system may be asking you whether Akasha may use its key."
                .into();
        }
        outside::ASKS => {
            return "Your Mac is probably asking whether Akasha may use the key of Gate. Answer it on the screen of your Mac: until then nothing reaches you from outside and nothing goes out. With “Always Allow” it does not ask again before the next update."
                .into();
        }
        outside::PART_ENDED => {
            return "A part of Gate ended. Start `akasha serve` again.".into();
        }
        "already_running" => "another Gate holds its folder. Stop that one.".into(),
        "master_key" if cfg!(target_os = "macos") => {
            "its key could not be had from the keychain, or AKASHA_GATE_KEY is set, which is not safe here. Then start `akasha serve` again.".into()
        }
        "master_key" => {
            "its key is missing or wrong. Set AKASHA_GATE_KEY and start `akasha serve` again."
                .into()
        }
        code => format!("it failed with {code}. Its log may tell more."),
    };
    format!("Gate does not run, so nothing reaches you from outside and nothing goes out: {why}")
}

fn unread(places: &Places) -> Result<usize> {
    let tasks = Tasks::open(&places.tasks())?.unread(Timestamp::now())?;
    let unread = tasks.iter().filter_map(|task| task["unread"].as_array());
    Ok(unread.map(Vec::len).sum())
}

impl Status {
    /// Whether it is an agent that `unable` tells more about.
    pub(crate) fn is_unable(&self, what: &str) -> bool {
        self.unable.iter().any(|one| one.problem() == what)
    }

    pub fn text(&self) -> String {
        self.text_in(&TimeZone::system())
    }

    fn text_in(&self, zone: &TimeZone) -> String {
        let time = |at: Timestamp| {
            at.to_zoned_datetime(zone.clone())
                .strftime("%b %d %H:%M")
                .to_string()
        };
        let mut text = String::new();
        let mut line = |words: String| writeln!(text, "{words}").expect("into a string");
        match self.serving {
            None => {
                line("Akasha does not run, so nothing starts. Start it with `akasha serve`.".into())
            }
            Some(since) => line(format!("Akasha runs since {}.", time(since))),
        }
        line(match &self.at_login {
            Some(one) if one.works => "Akasha starts when you log in.".into(),
            Some(one) => format!(
                "Akasha cannot start when you log in, since {} is gone. Run `akasha install service` again.",
                one.program.display()
            ),
            None => "Akasha does not start by itself when you log in. `akasha install service` has it do so.".into(),
        });
        for one in &self.unable {
            line(unable(one, self.unanswered, time));
        }
        for (what, code) in &self.problems {
            if !self.is_unable(what) {
                line(trouble(what, code));
            }
        }
        for (role, today) in &self.today {
            let calls = match *role {
                "crew" => "errands of the crew".into(),
                "secretary" => "runs of the secretary model".into(),
                role => format!("questions of the {role} model"),
            };
            match today.limit {
                Some(limit) => line(format!("Today: {} of {limit} {calls}.", today.used)),
                None => line(format!("Today: {} {calls}.", today.used)),
            }
        }
        for one in &self.models {
            line(one.text(time));
        }
        for (whose, spent) in &self.usage {
            line(format!(
                "Usage of the {whose} as read at {}, held back past {}%:",
                time(spent.usage.at),
                spent.share * 100.0
            ));
            for limit in &spent.usage.limits {
                let until = limit.resets.map(|at| format!(", until {}", time(at)));
                line(format!(
                    "  {}% of a window spent{}",
                    limit.percent,
                    until.unwrap_or_default()
                ));
            }
        }
        for run in &self.running {
            line(format!(
                "Running since {}: {}",
                time(run.started),
                about(&run.job)
            ));
        }
        for held in held_errands(&self.waiting) {
            line(held.text(time));
        }
        for waiting in self.waiting.iter().filter(|one| !is_held_errand(one)) {
            let what = what_waits(waiting);
            let until = waiting.until.map(|at| format!(", until {}", time(at)));
            line(format!(
                "Waiting: {what}, {}{}",
                waiting.why.map_or("", explain),
                until.unwrap_or_default()
            ));
        }
        if let Some(n) = self.inbox.get(State::Unread.name()) {
            line(format!("{n} unread in the Inbox."));
        }
        match self.questions {
            None | Some(0) => {}
            Some(1) => line("1 question waits for you on the Desk.".into()),
            Some(n) => line(format!("{n} questions wait for you on the Desk.")),
        }
        match self.unread_reports {
            0 => {}
            1 => line("1 report to read on the Desk.".into()),
            n => line(format!("{n} reports to read on the Desk.")),
        }
        if self.serving.is_some()
            && self.running.is_empty()
            && self.waiting.is_empty()
            && self.questions == Some(0)
            && self.unread_reports == 0
        {
            line("Nothing waits.".into());
        }
        for run in &self.latest {
            let Some(result) = &run.result else { continue };
            let mut words = format!(
                "Run {} at {}: {}, {}",
                run.run,
                time(run.started),
                about(&run.job),
                result.outcome.name().replace('_', " ")
            );
            if let Some(error) = &result.error {
                write!(words, " ({error})").expect("into a string");
            }
            if result.refused > 0 {
                write!(
                    words,
                    "; {} refused, see `allow` in config.toml",
                    result.refused
                )
                .expect("into a string");
            }
            if !result.hosts.is_empty() {
                write!(words, "; not let through to {}", result.hosts.join(", "))
                    .expect("into a string");
            }
            line(words);
        }
        text.truncate(text.trim_end().len());
        text
    }
}

impl OneOf {
    fn text(&self, time: impl Fn(Timestamp) -> String) -> String {
        let Today { used, limit } = self.today;
        let of = limit.map_or_else(String::new, |limit| format!(" of {limit}"));
        let mut text = format!(
            "  {} model {}, {}: {used}{of} questions today",
            self.role, self.place, self.model
        );
        if let Some(why) = &self.passed_over {
            write!(
                text,
                "; passed over since {} ({}), tried again from {} on",
                time(why.since),
                why.code,
                time(why.until)
            )
            .expect("into a string");
        }
        text + "."
    }
}

pub(crate) fn about(job: &Job) -> String {
    match job {
        Job::Items { sources, .. } => format!("items from {}", sources.join(", ")),
        Job::Conversation { conversation, .. } => format!("conversation {conversation}"),
        Job::Task { task, .. } => format!("task {task}"),
        Job::Errand { errand, task } => format!("errand {errand} of task {task}"),
    }
}

/// Errands that all wait for the same: a time, or that the person changes
/// something.
#[derive(Debug, PartialEq)]
pub(crate) struct HeldErrands {
    pub why: Why,
    pub until: Option<Timestamp>,
    pub errands: Vec<i64>,
}

/// Whether nothing the crew does now lets the errand start. One that only
/// waits for another to end is none.
fn is_held_errand(waiting: &Waiting) -> bool {
    let holds = [Why::UsageShare, Why::DailyLimit, Why::NoCrew];
    waiting.errand.is_some() && waiting.why.is_some_and(|why| holds.contains(&why))
}

pub(crate) fn held_errands(waiting: &[Waiting]) -> Vec<HeldErrands> {
    let mut all: Vec<HeldErrands> = Vec::new();
    for one in waiting.iter().filter(|one| is_held_errand(one)) {
        let (Some(errand), Some(why)) = (one.errand, one.why) else {
            continue;
        };
        let same = |held: &&mut HeldErrands| (held.why, held.until) == (why, one.until);
        match all.iter_mut().find(same) {
            Some(held) => held.errands.push(errand),
            None => all.push(HeldErrands {
                why,
                until: one.until,
                errands: vec![errand],
            }),
        }
    }
    all
}

impl HeldErrands {
    pub fn text(&self, time: impl Fn(Timestamp) -> String) -> String {
        let numbers: Vec<String> = self.errands.iter().map(i64::to_string).collect();
        let who = match self.errands.len() {
            1 => format!("Errand {} waits", numbers[0]),
            _ => format!("Errands {} wait", numbers.join(", ")),
        };
        let until = self.until.map(|at| format!(" until {}", time(at)));
        let why = match self.why {
            Why::UsageShare => {
                "more of the usage limits of your crew's agent is spent than `runs.share` in config.toml allows"
            }
            Why::DailyLimit => {
                "as many errands started today as `models.crew.per_day` in config.toml allows"
            }
            why => explain(why),
        };
        format!("{who}{}: {why}.", until.unwrap_or_default())
    }
}

fn what_waits(waiting: &Waiting) -> String {
    if let Some(errand) = waiting.errand {
        return format!("errand {errand}");
    }
    match (waiting.task, &waiting.conversation) {
        (Some(task), _) => format!("task {task}"),
        (None, Some(conversation)) => format!("conversation {conversation}"),
        (None, None) => match waiting.items {
            1 => "1 item".into(),
            n => format!("{n} items"),
        },
    }
}

fn explain(why: Why) -> &'static str {
    match why {
        Why::Later => "read together once a day",
        Why::Running => "after the run that is busy with the same",
        Why::ParallelLimit => "as many tasks as allowed are in work",
        Why::Clerks => "every clerk that may work has a turn",
        Why::DailyLimit => "the limit of runs for today is reached",
        Why::RetryLater => "the last run moved nothing",
        Why::SignedOut => "the agent is signed out; sign it in with `akasha agent`",
        Why::Unable => "the agent cannot work",
        Why::NoCrew => "config.toml names no crew",
        Why::Quiet => "it waits until no conversation with your words waits",
        Why::UsageShare => {
            "more of the agent's usage limits is spent than the share set in `runs.share`"
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_agent_that_cannot_work_is_told_with_since_when_why_and_what_to_do() {
        let (_dir, places) = places();
        let records = Records::open(&places).unwrap();
        let fails = |code| {
            let at = Timestamp::UNIX_EPOCH;
            records.note_failure("secretary", code, at, at).unwrap();
            let status = status(&places).unwrap();
            assert_eq!(status.problems["secretary"], code);
            let text = status.text_in(&TimeZone::UTC);
            let mut lines = text
                .lines()
                .filter(|line| line.contains("secretary cannot"));
            let line = lines.next().unwrap().to_owned();
            assert!(!text.contains("Problem with"), "{text}");
            line
        };
        let line = fails("unpaid");
        assert!(
            line.starts_with("The secretary cannot work since Jan 01 00:00: its plan has ended")
        );
        assert!(line.contains("Renew or pay"));
        assert!(fails("signed_out").contains("`akasha agent`"));
        assert!(fails("usage_limit").contains("limit starts anew"));
        assert!(fails("no_program").contains("Install it"));
        assert!(fails("agent_failed").contains("fails each time (agent_failed)"));
        // The model that judges for Gate is not Gate.
        let mut told = idle(Process::current().unwrap());
        told.problems
            .insert("gate".into(), "already_running".into());
        write(&places, &told);
        let at = Timestamp::UNIX_EPOCH;
        records.note_failure("gate", "unpaid", at, at).unwrap();
        std::fs::write(
            places.config(),
            "models.secretary.kind = \"claude\"\nmodels.gate.kind = \"claude\"",
        )
        .unwrap();
        let both = status(&places).unwrap();
        assert_eq!(both.problems["gate"], "already_running");
        assert_eq!(both.problems["gate_model"], "unpaid");
        assert!(both.text().contains("Gate does not run"));
        records.note_works("gate", at, at).unwrap();
        std::fs::remove_file(places.report()).unwrap();

        let one = Unable {
            who: "secretary".into(),
            code: "unpaid".into(),
            since: Timestamp::UNIX_EPOCH,
            last: Timestamp::UNIX_EPOCH,
        };
        let line = unable(&one, 3, |_| "then".into());
        assert!(line.ends_with("3 messages wait for its answer."));
        records
            .note_works("secretary", Timestamp::UNIX_EPOCH, Timestamp::UNIX_EPOCH)
            .unwrap();
        assert!(status(&places).unwrap().problems.is_empty());
    }

    use super::*;
    use crate::config::AgentKind;
    use crate::inbox::Check;
    use crate::process::Process;
    use crate::records::{Ended, Limit, Outcome, Usage, Whose};
    use crate::tasks::Moment;
    use serde_json::json;

    fn places() -> (tempfile::TempDir, Places) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let config = "models.secretary = { kind = \"claude\", per_day = 5 }";
        std::fs::write(places.config(), config).unwrap();
        (dir, places)
    }

    fn idle(process: Process) -> Report {
        Report {
            process,
            since: Timestamp::UNIX_EPOCH,
            problems: BTreeMap::new(),
            waiting: Vec::new(),
            questions: None,
        }
    }

    fn write(places: &Places, report: &Report) {
        std::fs::write(places.report(), serde_json::to_vec(report).unwrap()).unwrap();
    }

    fn report(places: &Places, process: Process) {
        let waiting = vec![Waiting {
            task: Some(7),
            why: Some(Why::DailyLimit),
            until: Some(Timestamp::UNIX_EPOCH),
            ..Waiting::default()
        }];
        let idle = idle(process);
        write(places, &Report { waiting, ..idle });
    }

    #[test]
    fn each_of_several_models_is_told_of_and_is_no_problem_while_another_answers() {
        let (_dir, places) = places();
        let text = r#"
            [models]
            secretary.kind = "claude"
            triage = [{ kind = "pi", model = "near", per_day = 9 }, { kind = "claude" }]
        "#;
        std::fs::write(places.config(), text).unwrap();
        let records = Records::open(&places).unwrap();
        let config = Config::read(&places.config()).unwrap();
        let digest = |place: usize| standing::digest_of(&config.models.triage[place]);
        let (near, other) = (digest(0), digest(1));
        let (now, began) = (Timestamp::now(), midnight());
        for (model, times) in [(&near, 1), (&other, 2)] {
            for _ in 0..times {
                assert!(records.call(Role::Triage, model, 9, began, now).unwrap());
            }
        }
        let hour = jiff::SignedDuration::from_hours(1);
        records
            .pause(Role::Triage, &near, "usage_limit", now, now, |_| hour)
            .unwrap();

        let status = status(&places).unwrap();
        assert!(status.problems.is_empty());
        let told = serde_json::to_value(&status).unwrap();
        assert_eq!(told["today"]["triage"], json!({ "used": 3 }));
        let first = &told["models"][0];
        assert_eq!(
            (&first["place"], &first["model"]),
            (&json!(1), &json!("pi near"))
        );
        assert_eq!((&first["used"], &first["limit"]), (&json!(1), &json!(9)));
        assert_eq!(first["passed_over"]["code"], "usage_limit");
        assert_eq!(told["models"][1]["used"], 2);
        assert!(told["models"][1].get("passed_over").is_none());
        let text = status.text();
        assert!(text.contains("triage model 1, pi near: 1 of 9 questions today; passed over"));
        assert!(
            text.contains("triage model 2, claude: 2 questions today."),
            "{text}"
        );
    }

    #[test]
    fn a_role_with_one_model_is_shown_as_ever() {
        let (_dir, places) = places();
        let told = serde_json::to_value(status(&places).unwrap()).unwrap();
        assert!(told.get("models").is_none());
    }

    #[test]
    fn the_person_is_told_whether_akasha_starts_at_login() {
        let (_dir, places) = places();
        let mut status = status(&places).unwrap();
        assert!(status.text().contains("`akasha install service`"));
        let mut told = |works| {
            status.at_login = Some(Registered {
                file: "/studio/akasha.service".into(),
                program: "/studio/akasha".into(),
                works,
            });
            status.text()
        };
        assert!(told(true).contains("Akasha starts when you log in."));
        assert!(told(false).contains("/studio/akasha is gone"));
    }

    #[test]
    fn nothing_waits_only_when_no_question_waits_for_the_person() {
        let (_dir, places) = places();
        let told = |questions| {
            let idle = idle(Process::current().unwrap());
            write(&places, &Report { questions, ..idle });
            status(&places).unwrap().text()
        };
        assert!(told(Some(0)).contains("Nothing waits."));
        assert!(!told(None).contains("Nothing waits."));
        for (n, words) in [
            (1, "1 question waits for you on the Desk."),
            (2, "2 questions wait for you on the Desk."),
        ] {
            let told = told(Some(n));
            assert!(
                told.contains(words) && !told.contains("Nothing waits"),
                "{told}"
            );
        }
    }

    #[test]
    fn the_person_is_told_in_words_that_nothing_goes_out_without_gate() {
        let (_dir, places) = places();
        let told = |code: &str| {
            let problems = BTreeMap::from([("gate".to_owned(), code.to_owned())]);
            let idle = idle(Process::current().unwrap());
            write(&places, &Report { problems, ..idle });
            status(&places).unwrap().text()
        };
        assert!(told("already_running").contains("Gate does not run, so nothing reaches you"));
        assert!(told("storage_error").contains("failed with storage_error"));
        assert!(told("starting").contains("Gate is starting"));
        let asks = told("asks_for_key");
        assert!(asks.contains("nothing reaches you") && asks.contains("Answer it"));
        assert!(asks.contains("screen of your Mac"), "{asks}");
    }

    #[test]
    fn the_person_is_told_once_that_the_check_of_what_others_write_keeps_failing() {
        let (_dir, places) = places();
        let inbox = Inbox::open(&places.inbox()).unwrap();
        for n in 1..=3 {
            assert!(status(&places).unwrap().problems.is_empty());
            inbox.screen(n, Check::Failed).unwrap();
        }
        // Without a model nobody expects the check.
        assert!(status(&places).unwrap().problems.is_empty());
        let config = std::fs::read_to_string(places.config()).unwrap_or_default();
        let triage = "\nmodels.triage = { kind = \"pi\" }\n";
        std::fs::write(places.config(), config + triage).unwrap();
        let told = status(&places).unwrap();
        assert_eq!(told.problems["screening"], "failing");
        let told = told.text();
        assert_eq!(told.matches("could not be checked").count(), 1, "{told}");
    }

    #[test]
    fn the_person_is_told_how_to_let_akasha_use_the_board() {
        let told = trouble(outside::BOARD, "missing_permission");
        assert!(told.contains("sign in to it again"), "{told}");
    }

    #[test]
    fn the_person_is_told_whether_there_is_no_such_board_or_several() {
        let told = trouble(outside::BOARD, "unknown_board");
        assert!(told.contains("no open board"), "{told}");
        let told = trouble(outside::BOARD, "unknown_answer");
        assert!(told.contains("this version"), "{told}");
        let told = trouble(outside::BOARD, "several_boards");
        assert!(told.contains("several open boards"), "{told}");
    }

    #[test]
    fn the_person_is_told_which_errands_wait_why_and_until_when() {
        let (_dir, places) = places();
        let until = Timestamp::from_second(3 * 3600).unwrap();
        let errand = |id, why, until| Waiting {
            errand: Some(id),
            why: Some(why),
            until,
            ..Waiting::default()
        };
        let waiting = vec![
            errand(4, Why::UsageShare, Some(until)),
            errand(5, Why::Running, None),
            errand(6, Why::UsageShare, Some(until)),
        ];
        let idle = idle(Process::current().unwrap());
        write(&places, &Report { waiting, ..idle });
        let told = status(&places).unwrap().text_in(&TimeZone::UTC);
        assert!(
            told.contains(
                "Errands 4, 6 wait until Jan 01 03:00: more of the usage limits of your crew's agent is spent than `runs.share` in config.toml allows."
            ),
            "{told}"
        );
        assert!(told.contains("Waiting: errand 5, after the run"), "{told}");
        let told = |why, until| held_errands(&[errand(4, why, until)])[0].text(|_| "noon".into());
        assert!(
            told(Why::DailyLimit, Some(until)).starts_with("Errand 4 waits until noon: as many")
        );
        assert_eq!(
            told(Why::NoCrew, None),
            "Errand 4 waits: config.toml names no crew."
        );
    }

    #[test]
    fn an_ended_program_is_not_believed() {
        let (_dir, places) = places();
        let mut process = Process::current().unwrap();
        process.started += 1;
        report(&places, process);
        let status = status(&places).unwrap();
        assert!(status.serving.is_none() && status.waiting.is_empty());
        assert_eq!(status.questions, None, "nobody counted them");
        assert!(status.text().contains("nothing starts"));
    }

    #[test]
    fn unread_reports_are_counted_and_not_repeated() {
        let (_dir, places) = places();
        let process = Process::current().unwrap();
        report(&places, process);
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        let mut ask = |op: &str, request: serde_json::Value| {
            let request = request.as_object().unwrap().clone();
            tasks.handle(op, request, Moment::current).unwrap();
        };
        let add = json!({ "title": "Count", "brief": true, "at": "now", "every": "day" });
        ask("add", add);
        ask("done", json!({ "task": "1@1", "report": "Two crates" }));
        let shown = status(&places).unwrap();
        assert!(shown.text().contains("1 report to read on the Desk."));
        ask("done", json!({ "task": "1@2", "report": "One crate" }));
        let shown = status(&places).unwrap();
        assert!(shown.text().contains("2 reports to read on the Desk."));
        let json = serde_json::to_string(&shown).unwrap();
        assert!(json.contains(r#""unread_reports":2"#) && !json.contains("crate"));
    }

    #[test]
    fn the_person_sees_what_waits_and_why() {
        let (_dir, places) = places();
        report(&places, Process::current().unwrap());
        let records = Records::open(&places).unwrap();
        let hold = "3.1".to_owned();
        let id = records
            .create(
                &Job::Task {
                    task: 3,
                    hold,
                    items: Vec::new(),
                },
                Timestamp::UNIX_EPOCH,
            )
            .unwrap();
        let mut ended = Ended::with(Outcome::TimedOut);
        ended.refused = 2;
        records.end(id, &ended, Timestamp::UNIX_EPOCH).unwrap();
        let status = status(&places).unwrap();
        assert_eq!(
            status.text_in(&TimeZone::UTC),
            "Akasha runs since Jan 01 00:00.\n\
             Akasha does not start by itself when you log in. `akasha install service` has it do so.\n\
             Today: 0 of 5 runs of the secretary model.\n\
             Waiting: task 7, the limit of runs for today is reached, until Jan 01 00:00\n\
             Run 1 at Jan 01 00:00: task 3, timed out; 2 refused, see `allow` in config.toml"
        );
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["waiting"][0]["why"], "daily_limit");
        assert!(json["at_login"].is_null());
        assert_eq!(json["latest"][0]["outcome"], "timed_out");
        assert_eq!(json["latest"][0]["for"], "task");
    }

    #[test]
    fn the_secretary_is_counted_without_a_limit_unless_one_is_set() {
        let (_dir, places) = places();
        std::fs::write(places.config(), "models.secretary = { kind = \"claude\" }").unwrap();
        let status = status(&places).unwrap();
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["today"]["secretary"], json!({ "used": 0 }));
        assert!(
            status
                .text()
                .contains("Today: 0 runs of the secretary model.")
        );
    }

    #[test]
    fn the_person_sees_how_much_of_the_usage_limits_is_spent() {
        let (_dir, places) = places();
        assert!(
            status(&places).unwrap().usage.is_empty(),
            "nothing was read"
        );
        let at: Timestamp = "2026-12-21T09:00:00Z".parse().unwrap();
        let resets: Timestamp = "2026-12-21T14:00:00Z".parse().unwrap();
        let usage = Usage {
            at,
            limits: vec![
                Limit {
                    percent: 62.0,
                    resets: Some(resets),
                },
                Limit {
                    percent: 8.5,
                    resets: None,
                },
            ],
        };
        let records = Records::open(&places).unwrap();
        records
            .note_usage(Whose::Secretary, AgentKind::Claude, &usage)
            .unwrap();
        let crew = Usage {
            at,
            limits: vec![Limit {
                percent: 30.0,
                resets: None,
            }],
        };
        records
            .note_usage(Whose::Crew, AgentKind::Codex, &crew)
            .unwrap();
        let status = status(&places).unwrap();
        let json = serde_json::to_value(&status).unwrap();
        assert!(json["usage"]["crew"].is_null(), "no crew is set");
        let json = json["usage"]["secretary"].clone();
        let expected = json!({
            "at": "2026-12-21T09:00:00Z", "share": 0.5,
            "limits": [
                { "percent": 62.0, "resets": "2026-12-21T14:00:00Z" },
                { "percent": 8.5, "resets": null },
            ],
        });
        assert_eq!(json, expected);
        let text = status.text_in(&TimeZone::UTC);
        for words in [
            "Usage of the secretary as read at Dec 21 09:00, held back past 50%:",
            "62% of a window spent, until Dec 21 14:00",
            "8.5% of a window spent",
        ] {
            assert!(text.contains(words), "{text}");
        }
        let both = "models.secretary = { kind = \"claude\" }\nmodels.crew = { kind = \"codex\" }";
        std::fs::write(places.config(), both).unwrap();
        let shown = super::status(&places).unwrap();
        let json = serde_json::to_value(&shown).unwrap();
        assert_eq!(json["usage"]["crew"]["limits"][0]["percent"], 30.0);
        let text = shown.text_in(&TimeZone::UTC);
        assert!(
            text.contains("Usage of the crew as read at Dec 21 09:00, held back past 50%:"),
            "{text}"
        );
    }
}
