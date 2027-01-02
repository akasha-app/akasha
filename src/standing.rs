//! Whether an agent can work at all, and what keeps it from that. An agent
//! says why it failed in words alone: the adapter hands them on behind one
//! code, apart from a missing login. They are read here for the kind of
//! failure and go no further.

use crate::config::{Agent, AgentKind, Config, Role};
use crate::error::{Error, Result};
use crate::places::Places;
use crate::records::{Failure, Records, Standing};
use crate::variables;
use acp_adapter::acp::{self, ErrorCode};
use jiff::Timestamp;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::SystemTime;

pub const SECRETARY: &str = "secretary";
pub const CREW: &str = "crew";

/// An agent that cannot work.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unable {
    /// Its role, or `crew`.
    pub who: String,
    /// The code of what keeps it.
    pub code: String,
    /// When it first failed since it last worked.
    pub since: Timestamp,
    /// When it last failed.
    pub last: Timestamp,
}

impl Unable {
    /// Its name among the problems, where `gate` is Gate itself.
    pub fn problem(&self) -> &str {
        match self.who.as_str() {
            "gate" => "gate_model",
            who => who,
        }
    }
}

/// What an agent's failure is, without its words.
pub fn error_of(error: &acp::Error) -> Error {
    if error.code == ErrorCode::AUTH_REQUIRED {
        return Error::SignedOut;
    }
    let words = error.data.as_ref().and_then(|data| data.as_str());
    kind_of(words.unwrap_or(&error.message))
}

/// Claude Code and Codex have several wordings for each. What is missed here
/// counts as any other failure.
fn kind_of(words: &str) -> Error {
    let words = words.to_lowercase();
    let says = |any: &[&str]| any.iter().any(|part| words.contains(part));
    let reached = says(&["hit your "]) && says(&["limit", "spend cap"]);
    if reached || says(&["usage limit reached", "out of extra usage"]) {
        return Error::UsageLimit;
    }
    let unpaid = [
        "can't use your claude subscription",
        "credit balance is too low",
        "payment is past due",
        "out of credits",
        "out of usage credits",
        "org is out of usage",
    ];
    match says(&unpaid) {
        true => Error::Unpaid,
        false => Error::Agent("it ended with an error".into()),
    }
}

/// Whether only the person, or a long time, can change it, so that trying
/// again soon is of no use and they are told at once.
pub fn lasts(code: &str) -> bool {
    let lasting = [
        Error::SignedOut,
        Error::Unpaid,
        Error::UsageLimit,
        Error::NoProgram(String::new()),
    ];
    lasting.iter().any(|error| error.code() == code)
}

/// The agents that cannot work. One that failed in a way that may pass counts
/// only once what started after the failure failed as well.
pub fn unable(places: &Places, config: &Config, records: &Records) -> Result<Vec<Unable>> {
    let standings = records.standings()?;
    let found = standings.iter().filter_map(|one| {
        // One the settings no longer name does not have to work.
        let login = login_of_standing(config, one)?;
        let failure = one.failure.as_ref()?;
        let is_told = lasts(&failure.code) || failure.times >= 2;
        if !is_told || is_over(failure, &login, places, config, &standings) {
            return None;
        }
        Some(Unable {
            who: one.who.clone(),
            code: failure.code.clone(),
            since: failure.since,
            last: failure.last,
        })
    });
    Ok(found.collect())
}

/// Whether the login that failed is in order by now, as its use by another
/// agent or a new file with it shows.
fn is_over(
    failure: &Failure,
    login: &Login,
    places: &Places,
    config: &Config,
    standings: &[Standing],
) -> bool {
    if login.is_renewed(places, &failure.code, failure.last) {
        return true;
    }
    if !needs_login(&failure.code) {
        return false;
    }
    // One that is set for `akasha serve` alone is not seen by `akasha status`,
    // and so is not counted on.
    let kept = variables::read(places).unwrap_or_default();
    let has_token = kept.get(TOKEN).is_some_and(|token| !token.is_empty());
    let works = |other: &Standing| {
        login_of_standing(config, other).is_some_and(|other| other.is(login, has_token))
            && other.worked.is_some_and(|at| at > failure.last)
    };
    standings.iter().any(works)
}

/// Whether a login that was renewed or paid for changes it.
pub(crate) fn needs_login(code: &str) -> bool {
    [Error::SignedOut.code(), Error::Unpaid.code()].contains(&code)
}

/// Whether the login, or what its plan gives, is the reason.
pub(crate) fn is_of_login(code: &str) -> bool {
    needs_login(code) || code == Error::UsageLimit.code()
}

/// Whether the login or key of the model changed since it failed with the
/// code, where that can be the reason.
pub(crate) fn is_renewed(
    places: &Places,
    role: Role,
    agent: &Agent,
    code: &str,
    since: Timestamp,
) -> bool {
    Login::Ours(role, std::slice::from_ref(agent)).is_renewed(places, code, since)
}

/// Whether both models of the role certainly use the same login.
pub(crate) fn share_login(role: Role, one: &Agent, other: &Agent) -> bool {
    let login = |agent| Login::Ours(role, std::slice::from_ref(agent));
    login(one).is(&login(other), false)
}

/// Forgets the failures that are over though the agent itself did not work
/// since, so that the next one begins anew and is told of again. What came of
/// other settings is over as well.
pub fn forget_over(places: &Places, config: &Config, records: &Records) -> Result<()> {
    for who in Role::ALL.map(Role::name).into_iter().chain([CREW]) {
        let Some(settings) = settings_of(config, who) else {
            continue;
        };
        let standings = records.standings()?;
        let noted = standings.iter().find(|one| one.who == who);
        if noted.and_then(|one| one.settings.as_ref()) != Some(&settings) {
            records.note_settings(who, &settings, Timestamp::now())?;
        }
    }
    let standings = records.standings()?;
    for one in &standings {
        let login = login_of_standing(config, one);
        let (Some(failure), Some(login)) = (&one.failure, login) else {
            continue;
        };
        if is_over(failure, &login, places, config, &standings) {
            records.forget_failure(&one.who, failure.last)?;
        }
    }
    Ok(())
}

const TOKEN: &str = "CLAUDE_CODE_OAUTH_TOKEN";

/// Whose login an agent uses: one of Akasha's, or the person's own.
enum Login<'a> {
    Ours(Role, &'a [Agent]),
    Persons,
}

fn login_of<'a>(config: &'a Config, who: &str) -> Option<Login<'a>> {
    if who == CREW {
        return config.models.crew.as_ref().map(|_| Login::Persons);
    }
    let role = Role::parse(who)?;
    let agents = config.models.of(role);
    (!agents.is_empty()).then_some(Login::Ours(role, agents))
}

/// Nothing where the agent was started by other settings than it is now.
fn login_of_standing<'a>(config: &'a Config, one: &Standing) -> Option<Login<'a>> {
    let is_other =
        |noted: &String| settings_of(config, &one.who).is_none_or(|settings| settings != *noted);
    if one.settings.as_ref().is_some_and(is_other) {
        return None;
    }
    login_of(config, &one.who)
}

/// Tells apart by which settings an agent is started, without what they hold.
fn settings_of(config: &Config, who: &str) -> Option<String> {
    let all = if who == CREW {
        let crew = config.models.crew.as_ref()?;
        json!([crew.kind.name(), crew.program(), crew.model])
    } else {
        let told =
            |agent: &Agent| json!([agent.kind.name(), agent.program(), agent.model, agent.env]);
        match config.models.of(Role::parse(who)?) {
            [] => return None,
            [only] => told(only),
            several => several.iter().map(told).collect(),
        }
    };
    Some(digest(&all))
}

/// Tells one model of a role apart from the others, wherever it stands among
/// them.
pub(crate) fn digest_of(agent: &Agent) -> String {
    let Agent {
        kind, model, env, ..
    } = agent;
    digest(&json!([
        kind.name(),
        agent.program(),
        model,
        env,
        agent.hosts
    ]))
}

fn digest(value: &Value) -> String {
    let digest = Sha256::digest(value.to_string());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Login<'_> {
    /// Whether all of these certainly use one of the others. A variable can hold another
    /// key, and Pi has one for each provider, which the model names. Who
    /// judges is signed in apart from the secretary, unless both are given the
    /// token that Claude Code prefers to a login.
    fn is(&self, other: &Self, has_token: bool) -> bool {
        let (Self::Ours(role, ones), Self::Ours(as_role, others)) = (self, other) else {
            return false;
        };
        let is_judge = |role: &Role| *role != Role::Secretary;
        let is_same = |one: &Agent, other: &Agent| {
            let is_told = one.kind == AgentKind::Claude && one.env.iter().any(|name| name == TOKEN);
            one.kind == other.kind
                && (is_judge(role) == is_judge(as_role) || (has_token && is_told))
                && one.env == other.env
                && (one.kind != AgentKind::Pi || one.model == other.model)
        };
        let is_among = |one: &Agent| others.iter().any(|other| is_same(one, other));
        ones.iter().all(is_among)
    }

    fn is_renewed(&self, places: &Places, code: &str, since: Timestamp) -> bool {
        // A login is written anew each time it is renewed, which gives no
        // further usage. Another key does.
        (needs_login(code) && self.is_new(places, since))
            || (is_of_login(code) && self.has_new_variables(places, since))
    }

    fn is_new(&self, places: &Places, since: Timestamp) -> bool {
        let Self::Ours(role, agents) = self else {
            return false;
        };
        let is_new = |agent: &Agent| {
            let state = places.agent(*role, agent.kind);
            let mut files = [".credentials.json", "auth.json"].iter();
            files.any(|name| is_newer(&state.join(name), since))
        };
        agents.iter().any(is_new)
    }

    /// Whether the variables changed, one of which can hold its key.
    fn has_new_variables(&self, places: &Places, since: Timestamp) -> bool {
        let Self::Ours(_, agents) = self else {
            return false;
        };
        agents.iter().any(|agent| !agent.env.is_empty()) && is_newer(&places.variables(), since)
    }
}

fn is_newer(file: &Path, since: Timestamp) -> bool {
    let changed = std::fs::metadata(file).and_then(|meta| meta.modified());
    let at = changed
        .ok()
        .and_then(|at| at.duration_since(SystemTime::UNIX_EPOCH).ok());
    at.is_some_and(|at| i128::from(at.as_secs()) > i128::from(since.as_second()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::{Ended, Job, Outcome};

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn failed(words: &str) -> acp::Error {
        acp::Error::internal_error().data(words)
    }

    struct Lab {
        _dir: tempfile::TempDir,
        places: Places,
        config: Config,
        records: Records,
    }

    /// Long ago, since a change of the file lets what failed be tried anew.
    fn write_token(places: &Places) {
        std::fs::write(places.variables(), "CLAUDE_CODE_OAUTH_TOKEN=made-up").unwrap();
        let mut options = std::fs::File::options();
        let file = options.append(true).open(places.variables()).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    }

    impl Lab {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path()).unwrap();
            write_token(&places);
            let models = "[models]\nsecretary = { kind = \"claude\", env = [\"CLAUDE_CODE_OAUTH_TOKEN\"] }\ntriage = { kind = \"claude\", env = [\"CLAUDE_CODE_OAUTH_TOKEN\"] }\ngate.kind = \"codex\"\ncrew.kind = \"claude\"";
            Self {
                config: Config::parse(models).unwrap(),
                records: Records::open(&places).unwrap(),
                places,
                _dir: dir,
            }
        }

        /// A run that began and ended then, with the error.
        fn run(&self, job: &Job, began: i64, ended: i64, error: Option<&str>) {
            let id = self.records.create(job, at(began)).unwrap();
            let outcome = match error {
                Some("signed_out") => Outcome::SignedOut,
                Some(_) => Outcome::Failed,
                None => Outcome::Finished,
            };
            let end = Ended {
                error: error.filter(|code| *code != "signed_out").map(Into::into),
                ..Ended::with(outcome)
            };
            self.records.end(id, &end, at(ended)).unwrap();
        }

        fn unable(&self) -> Vec<(String, String, i64)> {
            let all = unable(&self.places, &self.config, &self.records).unwrap();
            let all = all.into_iter();
            all.map(|one| (one.who, one.code, one.since.as_second()))
                .collect()
        }
    }

    fn talk() -> Job {
        Job::Conversation {
            conversation: "studio/D1/1.5".into(),
            items: Vec::new(),
            person: true,
            reports: Vec::new(),
        }
    }

    fn one(who: &str, code: &str, since: i64) -> Vec<(String, String, i64)> {
        vec![(who.into(), code.into(), since)]
    }

    fn one_of(code: &str) -> Vec<(String, String, i64)> {
        one("secretary", code, 2)
    }

    #[test]
    fn a_failure_is_told_by_its_kind_and_never_by_its_words() {
        // As Claude Code 2.1.358 and Codex 0.174.0 hold them.
        let all = [
            (
                "Claude Code can't use your Claude subscription, usually because your plan has ended or a payment is past due \u{b7} Pay or renew at https://claude.ai/settings/billing (if you just paid, try again shortly)",
                "unpaid",
            ),
            (
                "Claude Code can't use your Claude subscription, usually because your organization's payment is past due, its plan has ended, or you don't have a seat that includes Claude Code",
                "unpaid",
            ),
            ("Credit balance is too low", "unpaid"),
            (
                "Your workspace is out of credits. Add credits to continue.",
                "unpaid",
            ),
            (
                "You've hit your session limit \u{b7} resets 3pm",
                "usage_limit",
            ),
            (
                "You've hit your monthly spend limit \u{b7} /usage-credits to raise it",
                "usage_limit",
            ),
            ("You're out of extra usage", "usage_limit"),
            (
                "You\u{2019}ve hit your usage limit. Visit https://chatgpt.com/settings/usage to purchase more credits",
                "usage_limit",
            ),
            (
                "You hit your spend cap set in your workspace. Increase your spend cap to continue.",
                "usage_limit",
            ),
            (
                "Server is temporarily limiting requests (not your usage limit)",
                "agent_failed",
            ),
            ("SECRET", "agent_failed"),
        ];
        for (words, code) in all {
            let error = error_of(&failed(words));
            assert_eq!(error.code(), code, "{words}");
            assert!(!error.to_string().contains(words));
        }
        let login = acp::Error::auth_required().data("SECRET");
        assert_eq!(error_of(&login).code(), "signed_out");
    }

    #[test]
    fn what_trying_again_does_not_change_is_told_at_once_until_it_works() {
        for code in ["signed_out", "unpaid", "usage_limit", "no_program"] {
            let lab = Lab::new();
            lab.run(&talk(), 1, 2, Some(code));
            assert_eq!(lab.unable(), one("secretary", code, 2));
            lab.run(&talk(), 10, 11, Some(code));
            assert_eq!(lab.unable(), one("secretary", code, 2), "since the first");
            lab.run(&talk(), 20, 21, None);
            assert_eq!(lab.unable(), []);
        }
    }

    #[test]
    fn what_may_pass_is_told_once_trying_again_failed_too() {
        let lab = Lab::new();
        lab.run(&talk(), 1, 5, Some("agent_failed"));
        // It was under way when the first failed.
        lab.run(&talk(), 2, 6, Some("agent_failed"));
        assert_eq!(lab.unable(), []);
        lab.run(&talk(), 10, 11, Some("agent_failed"));
        assert_eq!(lab.unable(), one("secretary", "agent_failed", 5));
        lab.run(&talk(), 20, 21, None);
        lab.run(&talk(), 30, 31, Some("agent_failed"));
        assert_eq!(lab.unable(), [], "it worked in between");
    }

    #[test]
    fn the_small_models_and_the_crew_are_told_of_too() {
        let lab = Lab::new();
        for role in ["gate", "triage"] {
            lab.records
                .note_failure(role, "unpaid", at(1), at(2))
                .unwrap();
        }
        let errand = Job::Errand { errand: 1, task: 1 };
        // What the errand asks for is wrong, not the crew.
        lab.run(&errand, 1, 2, Some("no_folder"));
        lab.run(&errand, 3, 4, Some("no_folder"));
        let who = |lab: &Lab| {
            let all = lab.unable().into_iter().map(|(who, ..)| who);
            all.collect::<Vec<_>>()
        };
        assert_eq!(who(&lab), ["gate", "triage"]);
        lab.run(&errand, 5, 6, Some("usage_limit"));
        assert_eq!(who(&lab), ["crew", "gate", "triage"]);
        // The secretary shares the token of Triage, but not the login of Gate.
        lab.run(&talk(), 7, 8, None);
        assert_eq!(who(&lab), ["crew", "gate"]);
    }

    #[test]
    fn what_fails_after_the_login_was_in_order_fails_anew() {
        let lab = Lab::new();
        lab.run(&talk(), 1, 2, Some("unpaid"));
        let forget = || forget_over(&lab.places, &lab.config, &lab.records).unwrap();
        forget();
        assert_eq!(lab.unable(), one_of("unpaid"));
        lab.records.note_works("triage", at(5), at(5)).unwrap();
        forget();
        lab.run(&talk(), 8, 9, Some("unpaid"));
        assert_eq!(lab.unable(), one("secretary", "unpaid", 9));
    }

    #[test]
    fn what_came_of_other_settings_says_nothing() {
        let claude = r#"{ kind = "claude", env = ["CLAUDE_CODE_OAUTH_TOKEN"] }"#;
        let codex = r#"{ kind = "codex" }"#;
        let config = |secretary: &str, triage: &str| {
            let config = format!("[models]\nsecretary = {secretary}\ntriage = {triage}");
            Config::parse(&config).unwrap()
        };
        let forget = |lab: &Lab| forget_over(&lab.places, &lab.config, &lab.records).unwrap();
        let mut lab = Lab::new();
        lab.config = config(claude, codex);
        forget(&lab);
        lab.run(&talk(), 1, 2, Some("unpaid"));
        lab.records.note_works("triage", at(5), at(5)).unwrap();

        // The other login worked, not this one.
        lab.config = config(claude, claude);
        assert_eq!(lab.unable(), one_of("unpaid"));
        forget(&lab);
        assert_eq!(lab.unable(), one_of("unpaid"));

        // The person chose another agent instead.
        lab.config = config(codex, claude);
        assert_eq!(lab.unable(), [], "before it was noted");
        forget(&lab);
        assert_eq!(lab.unable(), []);
        lab.run(&talk(), 3, 4, Some("unpaid"));
        assert_eq!(lab.unable(), [], "it was started before the change");
        let later = Timestamp::now().as_second() + 10;
        lab.run(&talk(), later, later + 1, Some("unpaid"));
        assert_eq!(lab.unable(), one("secretary", "unpaid", later + 1));
    }

    #[test]
    fn that_who_judges_is_signed_in_says_nothing_of_the_secretary() {
        for kind in ["claude", "codex", "pi"] {
            let mut lab = Lab::new();
            let config = format!(
                "[models]\nsecretary.kind = {kind:?}\ntriage.kind = {kind:?}\ngate.kind = {kind:?}"
            );
            lab.config = Config::parse(&config).unwrap();
            lab.run(&talk(), 1, 2, Some("signed_out"));
            lab.records.note_works("triage", at(5), at(5)).unwrap();
            let state = lab
                .places
                .agent(Role::Triage, lab.config.models.secretary.kind);
            std::fs::create_dir_all(&state).unwrap();
            std::fs::write(state.join("auth.json"), "{}").unwrap();
            assert_eq!(lab.unable(), one("secretary", "signed_out", 2), "{kind}");

            lab.records
                .note_failure("gate", "signed_out", at(3), at(4))
                .unwrap();
            assert_eq!(
                lab.unable(),
                one("secretary", "signed_out", 2),
                "Triage has its login"
            );
        }
    }

    #[test]
    fn a_token_that_is_named_and_not_there_is_no_login_they_share() {
        let lab = Lab::new();
        std::fs::remove_file(lab.places.variables()).unwrap();
        lab.run(&talk(), 1, 2, Some("signed_out"));
        lab.records.note_works("triage", at(5), at(5)).unwrap();
        assert_eq!(lab.unable(), one_of("signed_out"));
    }

    #[test]
    fn that_one_works_says_nothing_of_another_provider_or_key() {
        let others = [
            r#"{ kind = "pi", model = "a/x" }"#,
            r#"{ kind = "pi", model = "b/x" }"#,
            r#"{ kind = "pi", model = "b/x", env = ["KEY"] }"#,
        ];
        for (one, other) in [(0, 1), (1, 2)] {
            let mut lab = Lab::new();
            let (one, other) = (others[one], others[other]);
            let config = format!("[models]\nsecretary = {one}\ntriage = {other}");
            lab.config = Config::parse(&config).unwrap();
            lab.run(&talk(), 1, 2, Some("unpaid"));
            lab.records.note_works("triage", at(5), at(5)).unwrap();
            assert_eq!(lab.unable(), one_of("unpaid"));
        }
    }

    #[test]
    fn a_role_the_settings_no_longer_name_is_not_missed() {
        let mut lab = Lab::new();
        lab.records
            .note_failure("triage", "unpaid", at(1), at(2))
            .unwrap();
        lab.config = Config::parse("models.secretary.kind = \"claude\"").unwrap();
        assert_eq!(lab.unable(), []);
    }

    #[test]
    fn a_new_login_ends_the_warning_before_the_next_run() {
        let lab = Lab::new();
        lab.run(&talk(), 1, 2, Some("signed_out"));
        let state = lab.places.agent(Role::Secretary, AgentKind::Claude);
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join(".credentials.json"), "{}").unwrap();
        assert_eq!(lab.unable(), []);
    }

    #[test]
    fn a_new_key_among_the_variables_ends_the_warning_of_who_gets_one() {
        for code in ["unpaid", "usage_limit"] {
            let mut lab = Lab::new();
            lab.config = Config::parse("models.secretary.kind = \"claude\"").unwrap();
            lab.run(&talk(), 1, 2, Some(code));
            std::fs::write(lab.places.variables(), "KEY=x").unwrap();
            assert_eq!(lab.unable(), one_of(code));
            let config = r#"models.secretary = { kind = "claude", env = ["KEY"] }"#;
            lab.config = Config::parse(config).unwrap();
            assert_eq!(lab.unable(), []);
        }
    }

    #[test]
    fn a_login_that_was_renewed_gives_no_further_usage() {
        let lab = Lab::new();
        lab.run(&talk(), 1, 2, Some("usage_limit"));
        let state = lab.places.agent(Role::Secretary, AgentKind::Claude);
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(state.join(".credentials.json"), "{}").unwrap();
        assert_eq!(lab.unable(), one_of("usage_limit"));
    }

    #[test]
    fn an_errand_that_was_stopped_says_nothing_of_the_crew() {
        let lab = Lab::new();
        let errand = Job::Errand { errand: 1, task: 1 };
        lab.run(&errand, 1, 2, Some("signed_out"));
        let id = lab.records.create(&errand, at(3)).unwrap();
        let stopped = Ended::with(Outcome::Stopped);
        lab.records.end(id, &stopped, at(4)).unwrap();
        assert_eq!(lab.unable(), one("crew", "signed_out", 2));
    }
}
