use crate::error::{Error, Result};
use crate::permission::Rules;
use crate::places;
use crate::prefilter::Endpoint;
use crate::senses;
use crate::tasks;
use jiff::civil::Time;
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::io::Write;
use std::net::SocketAddr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// What the person set. An unknown key is an error: a limit that was
/// misspelled must not silently be no limit.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub models: Models,
    /// What the person reads, as a BCP 47 tag.
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    pub triage: Triage,
    #[serde(default)]
    pub folders: Folders,
    #[serde(default)]
    pub allow: Rules,
    #[serde(default)]
    pub runs: Runs,
    #[serde(default)]
    pub clerks: Clerks,
    #[serde(default)]
    pub reports: Times,
    #[serde(default)]
    pub web: Web,
    /// Where the items of tasks live.
    #[serde(default)]
    pub tasks: tasks::Settings,
    #[serde(default)]
    sources: Vec<senses::Source>,
    #[serde(default)]
    senses: senses::Limits,
}

/// Who serves each role. Without a model for Triage everything waits until
/// later, and without one for Gate every question goes to the person. Several
/// stand in the order in which they are tried.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Models {
    pub secretary: Agent,
    #[serde(default, deserialize_with = "one_or_more")]
    pub triage: Vec<Agent>,
    #[serde(default)]
    pub gate: Option<Agent>,
    /// Without one the secretary hands no work to others.
    #[serde(default)]
    pub crew: Option<Crew>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Works with tools, and puts reports into words without any.
    Secretary,
    /// Only answers whether an item is worth waking the secretary.
    Triage,
    /// Only answers whether an action may go out.
    Gate,
}

impl Role {
    pub const ALL: [Self; 3] = [Self::Secretary, Self::Triage, Self::Gate];

    pub fn name(self) -> &'static str {
        match self {
            Self::Secretary => "secretary",
            Self::Triage => "triage",
            Self::Gate => "gate",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }
}

impl Models {
    pub fn of(&self, role: Role) -> &[Agent] {
        match role {
            Role::Secretary => std::slice::from_ref(&self.secretary),
            Role::Triage => &self.triage,
            Role::Gate => self.gate.as_slice(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
    Pi,
}

impl AgentKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Pi => "pi",
        }
    }

    /// The hosts a turn and a renewed login need.
    fn hosts(self) -> &'static [&'static str] {
        match self {
            Self::Claude => &["api.anthropic.com", "platform.claude.com"],
            Self::Codex => &["chatgpt.com", "auth.openai.com"],
            // Pi works with whichever provider the person set up.
            Self::Pi => &[],
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub kind: AgentKind,
    /// The agent's program; its usual name on `PATH` without one.
    #[serde(default, deserialize_with = "program")]
    pub program: Option<PathBuf>,
    #[serde(default)]
    pub model: Option<String>,
    /// Further hosts the agent may reach, as `name` or `name:port`.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Names of variables the agent gets from the environment of `akasha
    /// serve`, such as the one with its token.
    #[serde(default)]
    pub env: Vec<String>,
    /// How often the role may be started on one day, if a number is to hold
    /// it besides the share of the usage limits.
    #[serde(default)]
    pub per_day: Option<u32>,
    /// How often the Gate model is asked about one action. No other role has
    /// it.
    #[serde(default)]
    times: Option<u32>,
}

impl Agent {
    pub fn times(&self) -> u32 {
        self.times.unwrap_or(1)
    }

    pub fn program(&self) -> PathBuf {
        self.program
            .clone()
            .unwrap_or_else(|| self.kind.name().into())
    }

    /// What the person calls it in the settings.
    pub fn name(&self) -> String {
        match &self.model {
            Some(model) => format!("{} {model}", self.kind.name()),
            None => self.kind.name().into(),
        }
    }

    pub fn hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self.kind.hosts().iter().map(|h| (*h).into()).collect();
        hosts.extend(self.hosts.iter().cloned());
        hosts
    }
}

/// One table, or a list of them that is not empty.
fn one_or_more<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Agent>, D::Error> {
    struct Listed;

    impl<'de> Visitor<'de> for Listed {
        type Value = Vec<Agent>;

        fn expecting(&self, to: &mut fmt::Formatter) -> fmt::Result {
            to.write_str("a model or a list of models")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Vec<Agent>, A::Error> {
            Agent::deserialize(MapAccessDeserializer::new(map)).map(|one| vec![one])
        }

        fn visit_seq<A: SeqAccess<'de>>(self, seq: A) -> Result<Vec<Agent>, A::Error> {
            let all = Vec::<Agent>::deserialize(SeqAccessDeserializer::new(seq))?;
            match all.is_empty() {
                true => Err(A::Error::invalid_length(0, &self)),
                false => Ok(all),
            }
        }
    }

    from.deserialize_any(Listed)
}

/// The person's own agent, which the secretary hands work to. It runs as the
/// person started it, so nothing here says what it may touch.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crew {
    pub kind: AgentKind,
    #[serde(default, deserialize_with = "program")]
    pub program: Option<PathBuf>,
    #[serde(default)]
    pub model: Option<String>,
    /// How many errands may start on one day, if a number is to hold them.
    #[serde(default)]
    pub per_day: Option<u32>,
    /// How many are carried out at the same time.
    #[serde(default = "Crew::parallel")]
    pub parallel: usize,
    /// How long one may take, without the time the person is waited for.
    #[serde(default = "Crew::limit", deserialize_with = "span::deserialize")]
    pub limit: Duration,
}

impl Crew {
    fn parallel() -> usize {
        2
    }

    fn limit() -> Duration {
        Duration::from_secs(4 * 3600)
    }

    pub fn program(&self) -> PathBuf {
        let name = || self.kind.name().into();
        self.program.clone().unwrap_or_else(name)
    }
}

/// Folders of the person's that the agent may use besides its own.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folders {
    #[serde(default, deserialize_with = "paths")]
    pub read: Vec<PathBuf>,
    #[serde(default, deserialize_with = "paths")]
    pub write: Vec<PathBuf>,
}

/// When what arrived is looked at.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Triage {
    /// How long items are gathered for one question.
    #[serde(with = "span")]
    pub gather: Duration,
    /// The same for what is said in channels and may only be of use, as the
    /// person set it.
    #[serde(deserialize_with = "span::some")]
    gather_channels: Option<Duration>,
    /// The same for what is said in channels and may be said to the
    /// secretary.
    #[serde(with = "span")]
    pub gather_said: Duration,
    /// The time of the day at which the secretary reads what could wait.
    #[serde(with = "clock")]
    pub later: Time,
    /// What people call the secretary besides its name in the service.
    pub names: Vec<String>,
    /// Channels in which nothing but the secretary's name wakes it, as
    /// `#name` or by their ID, after the account and a slash if it matters.
    pub only_mentions: Vec<String>,
    /// The decision model on this computer that prefilters what is said in
    /// channels before the Triage model is asked.
    pub prefilter: Option<Prefilter>,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Prefilter {
    /// Where the server that runs the model listens. Only this computer, as
    /// what is said in channels must not leave it.
    #[serde(deserialize_with = "endpoint")]
    pub url: Endpoint,
    /// The model as the server names it.
    pub model: String,
    /// The probability that a message carries something about work below
    /// which it may be skipped.
    #[serde(default = "Prefilter::cut")]
    pub cut: f64,
    /// The same for being said to the secretary. It is skipped below both.
    #[serde(default = "Prefilter::said")]
    pub said: f64,
}

impl Prefilter {
    fn cut() -> f64 {
        crate::prefilter::CUT
    }

    fn said() -> f64 {
        crate::prefilter::SAID
    }
}

impl Default for Triage {
    fn default() -> Self {
        Self {
            gather: Duration::from_secs(60),
            gather_channels: None,
            gather_said: Duration::from_secs(10),
            later: Time::constant(8, 0, 0, 0),
            names: Vec::new(),
            only_mentions: Vec::new(),
            prefilter: None,
        }
    }
}

impl Triage {
    /// How long what is said in channels and may only be of use is gathered.
    /// The prefilter already sends on at once what may be said to the
    /// secretary, so the rest waits a minute rather than five.
    pub fn gather_channels(&self) -> Duration {
        let unset = match self.prefilter {
            Some(_) => Duration::from_secs(60),
            None => Duration::from_secs(300),
        };
        self.gather_channels.unwrap_or(unset)
    }
}

/// When the person is told of the work, and asked about what can wait.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Times {
    /// Of the reports, which ask. None of them where there is no time.
    #[serde(with = "clocks")]
    pub at: Vec<Time>,
    /// Of the daily reports, which tell of the day.
    #[serde(with = "clocks")]
    pub daily: Vec<Time>,
}

impl Default for Times {
    fn default() -> Self {
        let at = |hour, minute| Time::constant(hour, minute, 0, 0);
        Self {
            at: vec![at(8, 30), at(12, 30), at(18, 0)],
            daily: vec![at(21, 0)],
        }
    }
}

/// The page on this computer.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Web {
    pub port: u16,
    /// The address the person opens it under, when it is published.
    pub link: Option<String>,
}

impl Default for Web {
    fn default() -> Self {
        Self {
            port: 4173,
            link: None,
        }
    }
}

impl Web {
    /// The address without a path, which is the origin a browser names.
    pub fn origin(&self) -> String {
        match &self.link {
            Some(link) => link.trim_end_matches('/').to_owned(),
            None => format!("http://localhost:{}", self.port),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Runs {
    /// How often something is tried without moving before the person is asked.
    pub attempts: u32,
    /// How many tasks are worked on at the same time, each by a worker.
    pub parallel: usize,
    /// How long to wait before something that did not move is tried again,
    /// times the attempts so far.
    #[serde(with = "span")]
    pub retry: Duration,
    /// How long one run of a worker may take.
    #[serde(with = "span")]
    pub limit: Duration,
    /// How much of a window of the agent's usage limits may be spent, from 0
    /// to 1, before only the person's own words get a turn.
    pub share: f64,
}

impl Default for Runs {
    fn default() -> Self {
        Self {
            attempts: 3,
            parallel: 2,
            retry: Duration::from_secs(300),
            limit: Duration::from_secs(3600),
            share: 0.5,
        }
    }
}

/// The agents that take what arrives. Each waits between its turns in a
/// process of its own, which holds a few hundred megabytes of memory.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Clerks {
    /// How many stay however long nothing arrives.
    pub min: usize,
    /// How many take turns at the same time, apart from the workers.
    pub max: usize,
    /// How long one above `min` waits for a turn before it leaves.
    #[serde(with = "span")]
    pub idle: Duration,
    /// How long one turn may take.
    #[serde(with = "span")]
    pub limit: Duration,
}

impl Default for Clerks {
    fn default() -> Self {
        Self {
            min: 2,
            max: 5,
            idle: Duration::from_secs(600),
            limit: Duration::from_secs(300),
        }
    }
}

impl Config {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::configuration(format!(
                "there is no {}; the smallest one is: models.secretary.kind = \"claude\"",
                path.display()
            )),
            kind => Error::Io(kind),
        })?;
        Self::parse(&text)
    }

    pub fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text).map_err(|error| {
            if let Some(gone) = gone(text) {
                return Error::configuration(gone);
            }
            // The message of the parser can quote a value.
            let before = error.span().and_then(|at| text.get(..at.start));
            let line =
                before.map(|before| format!(" at line {}", before.matches('\n').count() + 1));
            Error::configuration(format!("config.toml is wrong{}", line.unwrap_or_default()))
        })?;
        config.check()?;
        Ok(config)
    }

    /// What the person reads, if they said so.
    pub(crate) fn language(&self) -> Option<&str> {
        self.language.as_deref()
    }

    /// Tells an agent which language the person reads, if they said so.
    pub(crate) fn reads(&self) -> Option<String> {
        let tag = self.language.as_ref()?;
        Some(format!(
            "The person reads the language with the BCP 47 tag `{tag}`."
        ))
    }

    /// What Senses reads, and how.
    pub fn senses(&self) -> senses::Config {
        senses::Config {
            sources: self.sources.clone(),
            limits: self.senses.clone(),
            settle: self.triage.gather / 3,
        }
    }

    fn check(&self) -> Result<()> {
        let wrong = |what: &str| Err(Error::configuration(what));
        if self.language.as_ref().is_some_and(|tag| !is_tag(tag)) {
            return wrong("language must be a BCP 47 tag such as ja or pt-BR");
        }
        if self.runs.attempts == 0 || self.runs.parallel == 0 {
            return wrong("runs.attempts and runs.parallel must be at least 1");
        }
        if !(0.0..=1.0).contains(&self.runs.share) {
            return wrong("runs.share must be between 0 and 1");
        }
        if self.runs.limit < Duration::from_secs(1) {
            return wrong("runs.limit must be at least 1s");
        }
        if self.clerks.max == 0 || self.clerks.min > self.clerks.max {
            return wrong("clerks.max must be at least 1, and clerks.min no more than it");
        }
        if self.clerks.limit < Duration::from_secs(1) {
            return wrong("clerks.limit must be at least 1s");
        }
        let is_channel = |name: &String| {
            let name = name
                .rsplit_once('/')
                .map_or(name.as_str(), |(_, name)| name);
            let mut letters = name.chars();
            matches!(letters.next(), Some('#' | 'C' | 'G')) && letters.next().is_some()
        };
        if !self.triage.only_mentions.iter().all(is_channel) {
            return wrong("triage.only_mentions must hold channels such as #proofs or their IDs");
        }
        if self.triage.names.iter().any(|name| name.trim().is_empty()) {
            return wrong("triage.names must hold no empty name");
        }
        if let Some(prefilter) = &self.triage.prefilter {
            if prefilter.model.trim().is_empty() {
                return wrong("triage.prefilter.model must name the model as the server knows it");
            }
            if !(prefilter.cut > 0.0 && prefilter.cut < 1.0) {
                return wrong("triage.prefilter.cut must lie between 0 and 1");
            }
            if !(prefilter.said > 0.0 && prefilter.said < 1.0) {
                return wrong("triage.prefilter.said must lie between 0 and 1");
            }
        }
        let has_times = |role| self.models.of(role).iter().any(|one| one.times.is_some());
        if has_times(Role::Secretary) || has_times(Role::Triage) {
            return wrong("times belongs to models.gate alone");
        }
        let gate = self.models.gate.as_ref();
        if gate.is_some_and(|gate| !(1..=5).contains(&gate.times())) {
            return wrong("models.gate.times must be between 1 and 5");
        }
        let crew = self.models.crew.as_ref();
        if crew.is_some_and(|crew| crew.parallel == 0 || crew.limit < Duration::from_secs(1)) {
            return wrong("models.crew.parallel must be at least 1 and its limit at least 1s");
        }
        self.tasks.check().map_err(Error::configuration)?;
        let mut seen = HashSet::new();
        if !self.sources.iter().all(|source| seen.insert(&source.id)) {
            return wrong("two sources have the same id");
        }
        if let Some(link) = &self.web.link {
            let rest = link.strip_prefix("https://");
            let host = rest.map(|rest| rest.trim_end_matches('/'));
            let plain = |host: &str| {
                let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b':');
                !host.is_empty() && host.bytes().all(allowed)
            };
            if !host.is_some_and(plain) {
                return wrong("web.link must be an address such as https://host.example");
            }
        }
        Ok(())
    }
}

/// What to write instead of a setting that an earlier version read.
fn gone(text: &str) -> Option<&'static str> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let runs = table.get("runs").and_then(toml::Value::as_table);
    if runs.is_some_and(|runs| runs.contains_key("stay")) {
        return Some(
            "runs.stay is no longer read: clerks wait for what arrives as [clerks] sets; remove it",
        );
    }
    let models = table.get("models").and_then(toml::Value::as_table);
    let lists =
        |role: &str| models.is_some_and(|all| all.get(role).is_some_and(|of| of.is_array()));
    if ["secretary", "gate", "crew"].into_iter().any(lists) {
        return Some("only models.triage takes a list of models; name one for each other role");
    }
    let triage = table.get("triage")?.as_table()?;
    if triage.contains_key("gather_attended") {
        return Some("triage.gather_attended is now triage.gather_said");
    }
    if triage.contains_key("attend") {
        return Some(
            "triage.attend is no longer read: every message in a channel is judged in context; remove it",
        );
    }
    None
}

/// Whether it has the form of a language tag. Which languages there are is
/// for the agent to know.
fn is_tag(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let (language, rest) = (parts[0], &parts[1..]);
    let marked = matches!(language, "i" | "I" | "x" | "X") && !rest.is_empty();
    (marked || (2..=8).contains(&language.len()))
        && language.bytes().all(|b| b.is_ascii_alphabetic())
        && rest.iter().all(|part| {
            (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

fn paths<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<PathBuf>, D::Error> {
    let written = Vec::<String>::deserialize(from)?.into_iter();
    written.map(path).collect()
}

/// `unix:` and a path, or `http://` and a loopback address with its port. A
/// name such as `localhost` is refused, as what it resolves to is not
/// written here.
fn endpoint<'de, D: Deserializer<'de>>(from: D) -> Result<Endpoint, D::Error> {
    let written = String::deserialize(from)?;
    if let Some(socket) = written.strip_prefix("unix:") {
        return path(socket.to_owned()).map(Endpoint::Socket);
    }
    let address = written
        .strip_prefix("http://")
        .map(|rest| rest.strip_suffix('/').unwrap_or(rest));
    let address = address.and_then(|address| address.parse::<SocketAddr>().ok());
    address
        .filter(|address| address.ip().is_loopback() && address.port() != 0)
        .map(Endpoint::Loopback)
        .ok_or_else(|| {
            serde::de::Error::custom("not unix: and a path, or http://127.0.0.1 and a port")
        })
}

/// A bare name is looked up on `PATH`.
fn program<'de, D: Deserializer<'de>>(from: D) -> Result<Option<PathBuf>, D::Error> {
    let written = String::deserialize(from)?;
    let bare = !written.is_empty() && !written.contains('/');
    let program = if bare { written.into() } else { path(written)? };
    Ok(Some(program))
}

fn path<E: serde::de::Error>(written: String) -> Result<PathBuf, E> {
    places::expand(&written, places::home().as_deref())
        .ok_or_else(|| E::custom("not an absolute path or one that begins with ~/"))
}

/// Spans of time as people write them: `90s`, `2m`, `1h`.
pub(crate) mod span {
    use serde::{Deserialize, Deserializer, de::Error};
    use std::time::Duration;

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Duration, D::Error> {
        let text = String::deserialize(from)?;
        parse(&text).ok_or_else(|| D::Error::custom("not a span such as 90s, 2m or 1h"))
    }

    pub fn some<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Duration>, D::Error> {
        deserialize(from).map(Some)
    }

    pub fn parse(text: &str) -> Option<Duration> {
        let unit = match text.chars().last()? {
            's' => 1,
            'm' => 60,
            'h' => 3600,
            _ => return None,
        };
        let number = &text[..text.len() - 1];
        if !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let seconds = number.parse::<u32>().ok()?;
        Some(Duration::from_secs(u64::from(seconds) * unit))
    }
}

/// A time of the day as people write it: `08:00`.
mod clock {
    use jiff::civil::Time;
    use serde::{Deserialize, Deserializer, de::Error};

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Time, D::Error> {
        let text = String::deserialize(from)?;
        parse(&text).ok_or_else(|| D::Error::custom("not a time such as 08:00"))
    }

    pub(super) fn parse(text: &str) -> Option<Time> {
        let (hour, minute) = text.split_once(':')?;
        let digits = |part: &str| part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(hour) || !digits(minute) {
            return None;
        }
        Time::new(hour.parse().ok()?, minute.parse().ok()?, 0, 0).ok()
    }
}

/// Several of them, in their order and each once.
mod clocks {
    use jiff::civil::Time;
    use serde::{Deserialize, Deserializer, de::Error};

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Time>, D::Error> {
        let texts = Vec::<String>::deserialize(from)?;
        let times = super::times_of(texts.iter().map(String::as_str));
        times.ok_or_else(|| D::Error::custom("not times such as 08:00"))
    }
}

/// Times of the day as people write them, in their order and each once.
pub fn times_of<'a>(texts: impl Iterator<Item = &'a str>) -> Option<Vec<Time>> {
    let mut times: Vec<Time> = texts.map(clock::parse).collect::<Option<_>>()?;
    times.sort();
    times.dedup();
    Some(times)
}

/// The text of the settings with other times for the reports. Everything else
/// in it, the comments included, stays as the person wrote it.
fn with_times(text: &str, times: &Times) -> Result<String> {
    use toml_edit::{Array, DocumentMut, Item, Table, Value};
    let wrong = || Error::configuration("the times could not be put into the settings");
    let mut written: DocumentMut = text.parse().map_err(|_| wrong())?;
    let reports = written.entry("reports");
    let reports = reports.or_insert_with(|| Item::Table(Table::new()));
    let reports = reports.as_table_like_mut().ok_or_else(wrong)?;
    for (name, of) in [("at", &times.at), ("daily", &times.daily)] {
        let of: Array = of.iter().map(written_time).collect();
        let mut new = Value::from(of);
        if let Some(Item::Value(old)) = reports.get(name) {
            new.decor_mut().clone_from(old.decor());
        }
        match reports.get_mut(name) {
            Some(there) => *there = Item::Value(new),
            None => drop(reports.insert(name, Item::Value(new))),
        }
    }
    let written = written.to_string();
    match Config::parse(&written)?.reports == *times {
        true => Ok(written),
        false => Err(wrong()),
    }
}

/// A time of the day as it stands in the settings.
pub fn written_time(at: &Time) -> String {
    at.strftime("%H:%M").to_string()
}

/// Whether Akasha can change the settings. They can come from a store that
/// nobody writes, such as that of Nix.
pub fn is_writable(path: &Path) -> bool {
    let may_write = |path: &Path| {
        let path = std::ffi::CString::new(path.as_os_str().as_bytes());
        // SAFETY: the path is a string that ends, and lives until the call is over.
        path.is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
    };
    let real = std::fs::canonicalize(path);
    real.is_ok_and(|real| may_write(&real) && real.parent().is_some_and(may_write))
}

/// Writes other times for the reports into the settings. False, and nothing is
/// written, where they are not those the person read any more, by `is_read`.
pub fn set_times(path: &Path, is_read: impl Fn(&str) -> bool, times: &Times) -> Result<bool> {
    // Every change from the page comes through here.
    static WRITING: Mutex<()> = Mutex::new(());
    let _alone = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    // Written beside a link, they would take its place.
    let real = std::fs::canonicalize(path)?;
    let text = std::fs::read_to_string(&real)?;
    if !is_read(&text) {
        return Ok(false);
    }
    let new = with_times(&text, times)?;
    let mut staged = tempfile::NamedTempFile::new_in(real.parent().unwrap_or(Path::new(".")))?;
    staged.write_all(new.as_bytes())?;
    let permissions = std::fs::metadata(&real)?.permissions();
    staged.as_file().set_permissions(permissions)?;
    staged.as_file().sync_all()?;
    // An editor does not wait for the lock.
    if std::fs::read_to_string(&real)? != text {
        return Ok(false);
    }
    staged.persist(&real).map_err(|error| error.error)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(at: &[&str], daily: &[&str]) -> Times {
        let of = |times: &[&str]| times_of(times.iter().copied()).unwrap();
        Times {
            at: of(at),
            daily: of(daily),
        }
    }

    #[test]
    fn other_times_leave_the_rest_of_the_settings_as_it_was_written() {
        let secretary = "# Who works\nmodels.secretary.kind = \"claude\" # mine\n";
        let new = at(&["07:15"], &[]);
        let same = |before: &str, after: &str| {
            let before = format!("{secretary}{before}");
            let written = with_times(&before, &new).unwrap();
            assert_eq!(written, format!("{secretary}{after}"));
        };
        same("", "\n[reports]\nat = [\"07:15\"]\ndaily = []\n");
        same(
            "\n[reports] # when\nat = [\"08:00\", \"12:00\"] # before work\n\n[web]\nport = 4180\n",
            "\n[reports] # when\nat = [\"07:15\"] # before work\ndaily = []\n\n[web]\nport = 4180\n",
        );
        same(
            "reports.daily = [\"22:00\"]\nweb.port = 4180\n",
            "reports.daily = []\nreports.at = [\"07:15\"]\nweb.port = 4180\n",
        );
        same(
            "reports = { daily = [\"22:00\"] }\n",
            "reports = { daily = [] , at = [\"07:15\"] }\n",
        );
    }

    #[test]
    fn times_are_written_through_a_link_and_only_over_what_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let (real, link) = (dir.path().join("real.toml"), dir.path().join("link.toml"));
        let text = "models.secretary.kind = \"claude\"\n";
        std::fs::write(&real, text).unwrap();
        let private = std::os::unix::fs::PermissionsExt::from_mode(0o600);
        std::fs::set_permissions(&real, private).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let new = at(&["07:15"], &["12:00", "22:00"]);
        assert!(is_writable(&link));
        assert!(!set_times(&link, |_| false, &new).unwrap());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), text);
        assert!(set_times(&link, |read| read == text, &new).unwrap());
        assert_eq!(Config::read(&real).unwrap().reports, new);
        assert!(link.symlink_metadata().unwrap().is_symlink());
        let mode = std::os::unix::fs::PermissionsExt::mode(
            &std::fs::metadata(&real).unwrap().permissions(),
        );
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn what_an_editor_saves_while_the_times_are_written_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config.toml");
        std::fs::write(&file, "models.secretary.kind = \"claude\"\n").unwrap();
        let theirs = "models.secretary.kind = \"codex\"\n";
        let saved_meanwhile = |_: &str| std::fs::write(&file, theirs).is_ok();
        assert!(!set_times(&file, saved_meanwhile, &at(&["07:15"], &[])).unwrap());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), theirs);
    }

    #[test]
    fn settings_nobody_may_write_are_known_as_such() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_writable(&dir.path().join("config.toml")), "not there");
        let file = dir.path().join("fixed.toml");
        std::fs::write(&file, "").unwrap();
        let fixed = std::os::unix::fs::PermissionsExt::from_mode(0o444);
        std::fs::set_permissions(&file, fixed).unwrap();
        assert!(!is_writable(&file));
    }

    /// A configuration with these settings besides the smallest ones.
    fn with(rest: &str) -> Result<Config> {
        Config::parse(&format!("models.secretary.kind = \"claude\"\n{rest}"))
    }

    #[test]
    fn reports_come_at_any_number_of_times() {
        let times = |rest: &str| {
            let times = with(rest).unwrap().reports;
            let of = |times: Vec<Time>| {
                let times = times.iter().map(|at| at.strftime("%H:%M").to_string());
                times.collect::<Vec<_>>().join(" ")
            };
            (of(times.at), of(times.daily))
        };
        let own = ("08:30 12:30 18:00".to_owned(), "21:00".to_owned());
        assert_eq!(times(""), own);
        assert_eq!(times("reports.at = []"), (String::new(), own.1.clone()));
        let many =
            "reports = { at = [\"19:00\", \"07:00\", \"19:00\"], daily = [\"12:00\", \"22:00\"] }";
        assert_eq!(times(many), ("07:00 19:00".into(), "12:00 22:00".into()));
        for wrong in ["reports.at = [\"25:00\"]", "reports.evening = []"] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_smallest_configuration_names_the_secretary_alone() {
        let config = with("").unwrap();
        let secretary = &config.models.secretary;
        assert_eq!(secretary.program(), Path::new("claude"));
        assert_eq!(
            secretary.hosts(),
            ["api.anthropic.com", "platform.claude.com"]
        );
        assert_eq!(secretary.per_day, None, "its usage limits hold it");
        assert!(config.models.of(Role::Triage).is_empty());
        assert!(config.folders.write.is_empty());
        assert_eq!(config.web.origin(), "http://localhost:4173");
        let senses = config.senses();
        assert!(senses.sources.is_empty());
        assert_eq!(senses.limits.max_text_bytes, 65_536);
    }

    #[test]
    fn each_role_has_its_own_agent_and_limit() {
        let text = r#"
            [models]
            secretary = { kind = "claude" }
            triage = { kind = "codex", model = "small", per_day = 7 }
            gate = { kind = "pi" }
        "#;
        let models = Config::parse(text).unwrap().models;
        let triage = &models.of(Role::Triage)[0];
        assert_eq!((triage.kind, triage.per_day), (AgentKind::Codex, Some(7)));
        let gate = &models.of(Role::Gate)[0];
        assert_eq!((gate.kind, gate.per_day), (AgentKind::Pi, None));
    }

    #[test]
    fn only_the_gate_model_is_asked_more_than_once_and_within_reason() {
        let gate = |times: &str| {
            let config = with(&format!("models.gate = {{ kind = \"pi\"{times} }}"))?;
            Ok::<_, Error>(config.models.of(Role::Gate)[0].times())
        };
        assert_eq!(gate("").unwrap(), 1);
        for (times, asked) in [(", times = 1", 1), (", times = 5", 5)] {
            assert_eq!(gate(times).unwrap(), asked);
        }
        for wrong in [", times = 0", ", times = 6", ", times = -1"] {
            assert!(gate(wrong).is_err(), "{wrong}");
        }
        for other in ["triage", "crew"] {
            let text = format!("models.{other} = {{ kind = \"pi\", times = 1 }}");
            assert!(with(&text).is_err(), "{other}");
        }
        let secretary = "models.secretary = { kind = \"claude\", times = 2 }";
        assert!(Config::parse(secretary).is_err());
    }

    #[test]
    fn triage_takes_several_models_in_their_order() {
        let of = |text: &str| {
            let config = Config::parse(&format!("models.secretary.kind = \"claude\"\n{text}"));
            let models = config.unwrap().models;
            let names = models.triage.iter().map(Agent::name);
            names.collect::<Vec<_>>()
        };
        let in_line =
            r#"models.triage = [{ kind = "pi", model = "near/small" }, { kind = "claude" }]"#;
        let apart = "[[models.triage]]\nkind = \"pi\"\nmodel = \"near/small\"\n[[models.triage]]\nkind = \"claude\"";
        for text in [in_line, apart] {
            assert_eq!(of(text), ["pi near/small", "claude"]);
        }
        assert_eq!(of("models.triage.kind = \"codex\""), ["codex"]);
    }

    #[test]
    fn a_list_of_models_that_cannot_be_followed_is_an_error() {
        let wrong = |text: &str| with(text).unwrap_err().to_string();
        assert!(wrong("models.triage = []").contains("line 2"));
        assert!(wrong("models.triage = [{ kind = \"pi\", modell = \"x\" }]").contains("line 2"));
        for role in ["gate", "crew"] {
            let error = wrong(&format!("models.{role} = [{{ kind = \"pi\" }}]"));
            assert!(error.contains("only models.triage"), "{error}");
        }
        let secretary = Config::parse("[[models.secretary]]\nkind = \"claude\"").unwrap_err();
        assert!(secretary.to_string().contains("only models.triage"));
    }

    #[test]
    fn a_crew_is_there_only_when_it_is_named() {
        assert!(with("").unwrap().models.crew.is_none());
        let crew = |rest: &str| with(&format!("models.crew = {{ kind = \"codex\"{rest} }}"));
        let usual = crew("").unwrap().models.crew.unwrap();
        assert_eq!(usual.program(), Path::new("codex"));
        assert_eq!((usual.per_day, usual.parallel), (None, 2));
        let set = crew(r#", per_day = 5, parallel = 1, limit = "30m""#).unwrap();
        let set = set.models.crew.unwrap();
        assert_eq!(
            (set.per_day, set.limit),
            (Some(5), Duration::from_secs(1800))
        );
        for wrong in [
            r#", parallel = 0"#,
            r#", limit = "0s""#,
            r#", hosts = ["example.com"]"#,
            r#", program = "bin/codex""#,
        ] {
            assert!(crew(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_language_the_person_reads_is_a_tag() {
        assert_eq!(with("").unwrap().reads(), None, "theirs is not known");
        for tag in ["ja", "pt-BR", "zh-Hant-TW", "i-klingon", "x-ours"] {
            let config = Config::parse(&format!(
                "language = \"{tag}\"\nmodels.secretary.kind = \"claude\""
            ));
            let reads = config.unwrap().reads().unwrap();
            assert!(reads.contains(&format!("`{tag}`")), "{reads}");
        }
        for wrong in [
            "",
            "j",
            "x",
            "x-",
            "j-a",
            "Japanese, please",
            "ja_JP",
            "ja-",
            "12",
            "ja\\n",
        ] {
            assert!(with(&format!("language = \"{wrong}\"")).is_err(), "{wrong}");
        }
    }

    #[test]
    fn spans_are_written_with_a_unit() {
        let config = with("triage.gather = \"90s\"\nruns.limit = \"2h\"").unwrap();
        assert_eq!(config.triage.gather, Duration::from_secs(90));
        assert_eq!(config.runs.limit, Duration::from_secs(7200));
        assert_eq!(
            config.runs.attempts, 3,
            "what is not named keeps its default"
        );
        for wrong in ["\"90\"", "\"m\"", "\"-1m\"", "90", "\"1d\"", "\"\""] {
            assert!(
                with(&format!("triage.gather = {wrong}")).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn the_share_of_the_usage_limits_is_half_unless_set_and_never_more_than_all() {
        assert_eq!(with("").unwrap().runs.share, 0.5);
        assert_eq!(with("runs.share = 0.8").unwrap().runs.share, 0.8);
        for wrong in ["1.5", "-0.1", "\"half\""] {
            assert!(with(&format!("runs.share = {wrong}")).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_time_for_what_can_wait_is_a_clock_time() {
        let config = with("triage.later = \"18:30\"").unwrap();
        assert_eq!(config.triage.later, Time::constant(18, 30, 0, 0));
        for wrong in ["8:00", "24:00", "08:60", "08", "\u{e9}:00"] {
            assert!(
                with(&format!("triage.later = \"{wrong}\"")).is_err(),
                "{wrong}"
            );
        }
    }

    #[test]
    fn channels_are_gathered_for_five_minutes_whatever_holds_for_the_rest() {
        let set = with("triage.gather = \"90s\"").unwrap().triage;
        assert_eq!(set.gather_channels(), Duration::from_secs(300));
        let set = with("triage.gather_channels = \"2m\"").unwrap().triage;
        assert_eq!(set.gather_channels(), Duration::from_secs(120));
        assert_eq!(set.gather, Duration::from_secs(60));
    }

    #[test]
    fn with_the_prefilter_channels_are_gathered_for_a_minute_unless_set() {
        let prefilter = r#"triage.prefilter = { url = "unix:/run/d.sock", model = "d1-2B" }"#;
        let set = with(prefilter).unwrap().triage;
        assert_eq!(set.gather_channels(), Duration::from_secs(60));
        let both = format!("{prefilter}\ntriage.gather_channels = \"3m\"");
        let set = with(&both).unwrap().triage;
        assert_eq!(set.gather_channels(), Duration::from_secs(180));
    }

    #[test]
    fn what_may_be_said_to_the_secretary_is_gathered_for_ten_seconds_or_as_the_person_says() {
        let set = |rest: &str| with(rest).unwrap().triage.gather_said;
        assert_eq!(set("triage.gather = \"90s\""), Duration::from_secs(10));
        assert_eq!(set("triage.gather_said = \"3s\""), Duration::from_secs(3));
    }

    #[test]
    fn a_setting_of_the_attended_channel_names_what_took_its_place() {
        let message = |rest: &str| with(rest).unwrap_err().to_string();
        let renamed = message("triage.gather_attended = \"3s\"");
        assert!(renamed.contains("triage.gather_said"), "{renamed}");
        let gone = message("[triage]\nattend = \"60m\"");
        assert!(gone.contains("triage.attend"), "{gone}");
        assert!(gone.contains("no longer"), "{gone}");
    }

    #[test]
    fn the_secretary_has_no_empty_name() {
        assert_eq!(
            with("triage.names = [\"Haru\"]").unwrap().triage.names,
            ["Haru"]
        );
        assert!(with("triage.names = [\" \"]").is_err());
    }

    #[test]
    fn nothing_is_prefiltered_locally_unless_a_server_and_its_model_are_named() {
        assert!(with("").unwrap().triage.prefilter.is_none());
        for wrong in [
            r#"triage.prefilter = { url = "unix:/run/d.sock" }"#,
            r#"triage.prefilter = { model = "d1-2B" }"#,
            r#"triage.prefilter = { url = "unix:/run/d.sock", model = "d1-2B", cache = "1g" }"#,
            r#"triage.prefilter = {}"#,
        ] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
        let empty = with(r#"triage.prefilter = { url = "unix:/run/d.sock", model = " " }"#);
        let message = empty.unwrap_err().to_string();
        assert!(message.contains("triage.prefilter.model"), "{message}");
    }

    fn prefilter(url: &str) -> Result<Prefilter> {
        let set = with(&format!(
            "triage.prefilter = {{ url = \"{url}\", model = \"d1-2B\" }}"
        ))?;
        Ok(set.triage.prefilter.unwrap())
    }

    #[test]
    fn the_prefiltering_server_is_reached_over_a_socket_or_on_loopback() {
        let home = places::home().unwrap();
        let at = |url: &str| prefilter(url).unwrap().url;
        assert_eq!(
            at("unix:~/run/decide.sock"),
            Endpoint::Socket(home.join("run/decide.sock"))
        );
        assert_eq!(
            at("unix:/run/decide.sock"),
            Endpoint::Socket("/run/decide.sock".into())
        );
        let loopback = |address: &str| Endpoint::Loopback(address.parse().unwrap());
        assert_eq!(at("http://127.0.0.1:8000"), loopback("127.0.0.1:8000"));
        assert_eq!(at("http://[::1]:8000/"), loopback("[::1]:8000"));
        assert_eq!(prefilter("unix:/run/d.sock").unwrap().model, "d1-2B");
    }

    #[test]
    fn a_prefiltering_server_off_this_computer_is_refused() {
        for wrong in [
            "http://192.168.1.20:8000",
            "http://0.0.0.0:8000",
            "http://decide.example:8000",
            "http://localhost:8000",
            "https://127.0.0.1:8000",
            "http://127.0.0.1",
            "http://127.0.0.1:8000/v1",
            "unix:run/decide.sock",
            "/run/decide.sock",
        ] {
            assert!(prefilter(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_cut_is_the_measured_one_unless_the_person_measured_another() {
        assert_eq!(
            prefilter("unix:/run/d.sock").unwrap().cut,
            crate::prefilter::CUT
        );
        let cut = |cut: &str| {
            with(&format!(
                "triage.prefilter = {{ url = \"unix:/run/d.sock\", model = \"d1\", cut = {cut} }}"
            ))
        };
        assert_eq!(cut("0.4").unwrap().triage.prefilter.unwrap().cut, 0.4);
        for wrong in ["0", "1", "-0.1", "1.5", "nan"] {
            let message = cut(wrong).unwrap_err().to_string();
            assert!(
                message.contains("triage.prefilter.cut"),
                "{wrong}: {message}"
            );
        }
    }

    #[test]
    fn the_cut_for_being_said_to_the_secretary_is_the_measured_one_unless_set() {
        assert_eq!(
            prefilter("unix:/run/d.sock").unwrap().said,
            crate::prefilter::SAID
        );
        let said = |said: &str| {
            with(&format!(
                "triage.prefilter = {{ url = \"unix:/run/d.sock\", model = \"d1\", said = {said} }}"
            ))
        };
        let set = said("0.2").unwrap().triage.prefilter.unwrap();
        assert_eq!((set.said, set.cut), (0.2, crate::prefilter::CUT));
        for wrong in ["0", "1", "-0.1", "1.5", "nan"] {
            let message = said(wrong).unwrap_err().to_string();
            assert!(
                message.contains("triage.prefilter.said"),
                "{wrong}: {message}"
            );
        }
    }

    #[test]
    fn clerks_wait_and_work_as_the_person_says() {
        let clerks = |rest: &str| with(rest).map(|config| config.clerks);
        let default = clerks("").unwrap();
        assert_eq!((default.min, default.max), (2, 5));
        assert_eq!(default.idle, Duration::from_secs(600));
        assert_eq!(default.limit, Duration::from_secs(300));
        let set = clerks("clerks = { min = 0, max = 1, idle = \"1s\", limit = \"2m\" }").unwrap();
        assert_eq!((set.min, set.max, set.idle), (0, 1, Duration::from_secs(1)));
        assert_eq!(set.limit, Duration::from_secs(120));
        for wrong in [
            "clerks.max = 0",
            "clerks = { min = 3, max = 2 }",
            "clerks.limit = \"0s\"",
        ] {
            let message = clerks(wrong).unwrap_err().to_string();
            assert!(message.contains("clerks."), "{wrong}: {message}");
        }
    }

    #[test]
    fn the_stay_of_a_conversation_is_no_longer_read() {
        let message = with("runs.stay = \"10m\"").unwrap_err().to_string();
        assert!(
            message.contains("runs.stay") && message.contains("clerks"),
            "{message}"
        );
    }

    #[test]
    fn channels_are_named_as_gate_names_them() {
        let only = |name: &str| with(&format!("triage.only_mentions = [\"{name}\"]"));
        for right in ["#proofs", "studio/#proofs", "C012", "studio/C012"] {
            assert!(only(right).is_ok(), "{right}");
        }
        for wrong in ["", "#", "proofs", "studio/", "studio/proofs"] {
            assert!(only(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_misspelled_limit_is_refused_without_quoting_it() {
        for text in ["\nruns.attempst = \"SECRET\"", "\nruns.attempts = SECRET"] {
            let message = with(text).unwrap_err().to_string();
            assert!(message.contains("line 3"), "{message}");
            assert!(!message.contains("SECRET") && !message.contains("attempst"));
        }
    }

    #[test]
    fn paths_begin_at_the_root_or_at_home() {
        let config = with(
            r#"
            models.secretary.program = "~/bin/claude"
            folders.read = ["~/notes", "/shared"]
            "#,
        )
        .unwrap();
        let home = places::home().unwrap();
        assert_eq!(config.folders.read, [home.join("notes"), "/shared".into()]);
        assert_eq!(config.models.secretary.program(), home.join("bin/claude"));
    }

    #[test]
    fn what_cannot_hold_is_refused() {
        let program = |program: &str| {
            Config::parse(&format!(
                "[models]\nsecretary = {{ kind = \"pi\", program = \"{program}\" }}"
            ))
        };
        for wrong in [
            r#"folders.write = ["notes"]"#,
            r#"runs.attempts = 0"#,
            r#"runs.limit = "0s""#,
            r#"web.link = "http://host.example""#,
            r#"web.link = "https://host.example/path""#,
            r#"senses.max_text_bytes = 0"#,
            r#"senses.exclude.names = []"#,
        ] {
            assert!(with(wrong).is_err(), "{wrong}");
        }
        assert!(program("bin/pi").is_err() && program("").is_err());
        assert!(program("pi").is_ok() && program("/bin/pi").is_ok());
        assert!(with(r#"web.link = "https://host.example/""#).is_ok());
    }

    #[test]
    fn two_sources_need_two_names() {
        let source =
            |id: &str| format!("[[sources]]\nid = \"{id}\"\nkind = \"markdown\"\nroot = \"/a\"\n");
        assert!(with(&(source("a") + &source("b"))).is_ok());
        assert!(with(&(source("a") + &source("a"))).is_err());
    }
}
