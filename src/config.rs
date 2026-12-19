use crate::error::{Error, Result};
use crate::permission::Rules;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What the person set. An unknown key is an error: a limit that was
/// misspelled must not silently be no limit.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub agent: Agent,
    #[serde(default)]
    pub folders: Folders,
    #[serde(default)]
    pub allow: Rules,
    #[serde(default)]
    pub runs: Runs,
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
    #[serde(default)]
    pub program: Option<PathBuf>,
    #[serde(default)]
    pub model: Option<String>,
    /// Further hosts the agent may reach, as `name` or `name:port`.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// Names of variables the agent gets from the environment of Reflex,
    /// such as the one with its token.
    #[serde(default)]
    pub env: Vec<String>,
}

impl Agent {
    pub fn program(&self) -> PathBuf {
        self.program
            .clone()
            .unwrap_or_else(|| self.kind.name().into())
    }

    pub fn hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self.kind.hosts().iter().map(|h| (*h).into()).collect();
        hosts.extend(self.hosts.iter().cloned());
        hosts
    }
}

/// Folders of the person's that the agent may use besides its own.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folders {
    #[serde(default)]
    pub read: Vec<PathBuf>,
    #[serde(default)]
    pub write: Vec<PathBuf>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Runs {
    /// How many runs may start on one day.
    pub per_day: u32,
    /// How often a task is tried without moving before the person is asked.
    pub attempts: u32,
    /// How many tasks are worked on at the same time.
    pub parallel: usize,
    /// How long changes that are not urgent are gathered.
    #[serde(with = "span")]
    pub gather: Duration,
    /// How long to wait before something that did not move is tried again,
    /// times the attempts so far.
    #[serde(with = "span")]
    pub retry: Duration,
    /// How often Task is asked what is due, besides the signals.
    #[serde(with = "span")]
    pub look: Duration,
    /// How long one run may take.
    #[serde(with = "span")]
    pub limit: Duration,
}

impl Default for Runs {
    fn default() -> Self {
        Self {
            per_day: 40,
            attempts: 3,
            parallel: 2,
            gather: Duration::from_secs(120),
            retry: Duration::from_secs(300),
            look: Duration::from_secs(3600),
            limit: Duration::from_secs(3600),
        }
    }
}

impl Config {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read(path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::configuration(format!(
                "there is no {}; the smallest one is {{\"version\":1,\"agent\":{{\"kind\":\"claude\"}}}}",
                path.display()
            )),
            kind => Error::Io(kind),
        })?;
        Self::parse(&text)
    }

    pub fn parse(text: &[u8]) -> Result<Self> {
        let config: Self = serde_json::from_slice(text).map_err(|error| {
            // serde's message can quote a value.
            Error::configuration(format!(
                "config.json is wrong at line {}, column {}",
                error.line(),
                error.column()
            ))
        })?;
        config.check()?;
        Ok(config)
    }

    fn check(&self) -> Result<()> {
        let wrong = |what: &str| Err(Error::configuration(what));
        if self.version != 1 {
            return wrong("version must be 1");
        }
        if self.runs.attempts == 0 || self.runs.parallel == 0 {
            return wrong("runs.attempts and runs.parallel must be at least 1");
        }
        if self.runs.look < Duration::from_secs(1) || self.runs.limit < Duration::from_secs(1) {
            return wrong("runs.look and runs.limit must be at least 1s");
        }
        let folders = self.folders.read.iter().chain(&self.folders.write);
        if folders.chain(&self.agent.program).any(|p| {
            // A bare name is looked up on PATH.
            !p.is_absolute()
                && (p.components().count() != 1 || Some(p) != self.agent.program.as_ref())
        }) {
            return wrong("folders and the agent's program must be absolute paths");
        }
        Ok(())
    }
}

/// Spans of time as people write them: `90s`, `2m`, `1h`.
mod span {
    use serde::{Deserialize, Deserializer, de::Error};
    use std::time::Duration;

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Duration, D::Error> {
        let text = String::deserialize(from)?;
        parse(&text).ok_or_else(|| D::Error::custom("not a span such as 90s, 2m or 1h"))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config> {
        Config::parse(text.as_bytes())
    }

    #[test]
    fn the_smallest_configuration_names_the_agent_alone() {
        let config = parse(r#"{"version":1,"agent":{"kind":"claude"}}"#).unwrap();
        assert_eq!(config.agent.program(), Path::new("claude"));
        assert_eq!(
            config.agent.hosts(),
            ["api.anthropic.com", "platform.claude.com"]
        );
        assert!(config.folders.write.is_empty());
    }

    #[test]
    fn spans_are_written_with_a_unit() {
        let text = r#"{"version":1,"agent":{"kind":"pi"},"runs":{"gather":"90s","look":"2h"}}"#;
        let runs = parse(text).unwrap().runs;
        assert_eq!(runs.gather, Duration::from_secs(90));
        assert_eq!(runs.look, Duration::from_secs(7200));
        assert_eq!(runs.attempts, 3, "what is not named keeps its default");
        for wrong in ["\"90\"", "\"m\"", "\"-1m\"", "90", "\"1d\"", "\"\""] {
            let text =
                format!(r#"{{"version":1,"agent":{{"kind":"pi"}},"runs":{{"gather":{wrong}}}}}"#);
            assert!(parse(&text).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_misspelled_limit_is_refused_without_quoting_it() {
        let text = r#"{"version":1,"agent":{"kind":"claude"},"runs":{"per_dya":"SECRET"}}"#;
        let message = parse(text).unwrap_err().to_string();
        assert!(message.contains("line 1"), "{message}");
        assert!(!message.contains("SECRET") && !message.contains("per_dya"));
    }

    #[test]
    fn relative_folders_are_refused() {
        for text in [
            r#"{"version":1,"agent":{"kind":"claude"},"folders":{"write":["notes"]}}"#,
            r#"{"version":1,"agent":{"kind":"claude"},"folders":{"read":["~/notes"]}}"#,
            r#"{"version":1,"agent":{"kind":"claude","program":"bin/claude"}}"#,
            r#"{"version":2,"agent":{"kind":"claude"}}"#,
            r#"{"version":1,"agent":{"kind":"claude"},"runs":{"attempts":0}}"#,
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(r#"{"version":1,"agent":{"kind":"claude","program":"claude"}}"#).is_ok());
    }
}
