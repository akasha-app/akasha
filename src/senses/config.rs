use crate::error::{Error, Result};
use crate::senses::{json, paths};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Claude,
    Codex,
    Markdown,
    /// What Gate received from a service outside. Nobody configures it.
    Gate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryType {
    Message,
    ToolCall,
    ToolResult,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub sources: Vec<Source>,
    pub exclude: Exclude,
    pub max_text_bytes: i64,
    /// How long a note is left alone before it counts as written. The person
    /// does not set it here.
    pub settle: Duration,
}

const SETTLE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub id: String,
    pub kind: Kind,
    pub root: String,
    pub entries: Vec<EntryType>,
    pub backfill: bool,
    /// Whether a change is worth a run at once.
    pub urgent: bool,
}

/// An absent list is kept apart from an empty one, because the fingerprint
/// stored with each change tells them apart.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Exclude {
    pub paths: Option<Vec<String>>,
    pub text: Option<Vec<String>>,
    pub tools: Option<Vec<String>>,
}

impl Config {
    pub fn parse(data: &[u8]) -> Result<Self> {
        parse(data).map_err(|error| match error {
            Error::Configuration(_) => error,
            _ => Error::configuration("The source configuration is not JSON of the expected form."),
        })
    }
}

impl Source {
    /// Identifies what a source reads; a different scope starts the source
    /// over.
    pub fn scope(&self) -> Result<String> {
        json::to_string(&(self.kind, &self.root))
    }

    pub fn root(&self) -> &Path {
        Path::new(&self.root)
    }
}

impl Exclude {
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.paths.iter().flatten().map(Path::new)
    }

    pub fn covers_text(&self, text: &str) -> bool {
        self.text.iter().flatten().any(|t| text.contains(t))
    }

    pub fn covers_tool(&self, name: &str) -> bool {
        self.tools.iter().flatten().any(|t| t == name)
    }

    pub fn has_tools(&self) -> bool {
        self.tools.iter().flatten().next().is_some()
    }
}

/// The source of everything Gate received.
pub const GATE: &str = "gate";

fn unknown_key() -> Error {
    Error::configuration("The source configuration has an unknown key.")
}

fn parse(data: &[u8]) -> Result<Config> {
    let mut version = 0;
    let mut sources = None;
    let mut config = Config {
        sources: Vec::new(),
        exclude: Exclude::default(),
        max_text_bytes: 65_536,
        settle: SETTLE,
    };
    let data = json::lossy(data);
    for (key, value) in json::members(&data)? {
        match key.as_str() {
            "version" => json::assign(value, &mut version)?,
            "sources" => sources = json::elements(value.get())?,
            "exclude" => parse_exclude(value, &mut config.exclude)?,
            "max_text_bytes" => json::assign(value, &mut config.max_text_bytes)?,
            _ => return Err(unknown_key()),
        }
    }
    require(version == 1, "The configuration `version` must be 1.")?;
    require(
        config.max_text_bytes > 0,
        "`max_text_bytes` must be positive.",
    )?;
    for path in config.exclude.paths.iter_mut().flatten() {
        *path = absolute(path)?;
    }
    require(
        !config.exclude.text.iter().flatten().any(String::is_empty),
        "An excluded text must not be empty.",
    )?;
    config.sources = sources
        .unwrap_or_default()
        .into_iter()
        .map(parse_source)
        .collect::<Result<_>>()?;
    let mut seen = HashSet::new();
    require(
        config.sources.iter().all(|source| seen.insert(&source.id)),
        "Two sources have the same `id`.",
    )?;
    Ok(config)
}

fn parse_exclude(value: &RawValue, exclude: &mut Exclude) -> Result<()> {
    for (key, value) in json::members(value.get())? {
        match key.as_str() {
            "paths" => exclude.paths = texts(value)?,
            "text" => exclude.text = texts(value)?,
            "tools" => exclude.tools = texts(value)?,
            _ => return Err(unknown_key()),
        }
    }
    Ok(())
}

fn parse_source(value: &RawValue) -> Result<Source> {
    let (mut id, mut kind, mut root) = (String::new(), String::new(), String::new());
    let (mut entries, mut backfill) = (None, None);
    let mut urgent = false;
    for (key, value) in json::members(value.get())? {
        match key.as_str() {
            "id" => json::assign_text(value, &mut id)?,
            "kind" => json::assign_text(value, &mut kind)?,
            "root" => json::assign_text(value, &mut root)?,
            "entries" => entries = texts(value)?,
            "backfill" => json::assign(value, &mut backfill)?,
            "urgent" => json::assign(value, &mut urgent)?,
            _ => return Err(unknown_key()),
        }
    }
    require(
        is_name(&id),
        "A source `id` is made of lowercase letters, digits and `-`.",
    )?;
    require(id != GATE, "`gate` names what Gate received.")?;
    let kind = match kind.as_str() {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        "markdown" => Kind::Markdown,
        _ => return Err(Error::configuration("A source has an unknown `kind`.")),
    };
    let entries = match (kind, entries) {
        (Kind::Markdown | Kind::Gate, None) => Vec::new(),
        (Kind::Markdown | Kind::Gate, Some(_)) => {
            return Err(Error::configuration("Only sessions have `entries`."));
        }
        (_, None) => vec![EntryType::Message],
        (_, Some(entries)) => entries
            .iter()
            .map(|entry| match entry.as_str() {
                "message" => Ok(EntryType::Message),
                "tool_call" => Ok(EntryType::ToolCall),
                "tool_result" => Ok(EntryType::ToolResult),
                _ => Err(Error::configuration("A source has an unknown entry type.")),
            })
            .collect::<Result<_>>()?,
    };
    Ok(Source {
        id,
        kind,
        root: absolute(&root)?,
        entries,
        backfill: backfill.unwrap_or(false),
        urgent,
    })
}

fn texts(value: &RawValue) -> Result<Option<Vec<String>>> {
    json::elements(value.get())?
        .map(|elements| elements.iter().map(|e| json::text(e.get())).collect())
        .transpose()
}

fn absolute(path: &str) -> Result<String> {
    require(path.starts_with('/'), "Configured paths must be absolute.")?;
    let cleaned = paths::clean(Path::new(path));
    Ok(json::lossy(paths::bytes(&cleaned)).into_owned())
}

fn require(condition: bool, otherwise: &'static str) -> Result<()> {
    condition
        .then_some(())
        .ok_or(Error::configuration(otherwise))
}

/// Sources and consumers are named with lowercase letters, digits and `-`.
pub(crate) fn is_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> Result<Config> {
        Config::parse(json.as_bytes())
    }

    #[test]
    fn defaults_are_filled_in() {
        let config =
            parse(r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"/logs/"}]}"#)
                .unwrap();
        assert_eq!(
            config,
            Config {
                sources: vec![Source {
                    id: "claude".into(),
                    kind: Kind::Claude,
                    root: "/logs".into(),
                    entries: vec![EntryType::Message],
                    backfill: false,
                    urgent: false,
                }],
                exclude: Exclude::default(),
                max_text_bytes: 65_536,
                settle: SETTLE,
            }
        );
    }

    #[test]
    fn null_means_the_default() {
        let config = parse(
            r#"{"version":1,"sources":[{"id":"a","kind":"codex","root":"/a","entries":null}],
                "exclude":null,"max_text_bytes":null}"#,
        )
        .unwrap();
        assert_eq!(config.sources[0].entries, [EntryType::Message]);
        assert_eq!(config.max_text_bytes, 65_536);
    }

    #[test]
    fn invalid_configurations_are_rejected() {
        const SOURCE: &str = r#"{"id":"a","kind":"markdown","root":"/a"}"#;
        let with = |rest: &str| format!(r#"{{"version":1,"sources":[{SOURCE}]{rest}}}"#);
        let only = |source: &str| format!(r#"{{"version":1,"sources":[{source}]}}"#);
        assert!(parse(&with("")).is_ok());
        for json in [
            String::new(),
            "null".into(),
            "[]".into(),
            with(r#","extra":1"#),
            with("").replace("version", "Version"),
            with("").replace("sources", "SOURCES"),
            with("").replace(r#""id""#, r#""ID""#),
            with(r#","exclude":{"Paths":[]}"#),
            with("").replace(r#""version":1"#, r#""version":2"#),
            with("").replace(r#""version":1"#, r#""version":1.0"#),
            with("").replace(r#""version":1"#, r#""version":"1""#),
            only("null"),
            only(&format!("{SOURCE},{SOURCE}")),
            only(r#"{"id":"a","kind":"markdown","root":"a"}"#),
            only(r#"{"id":"A","kind":"markdown","root":"/a"}"#),
            only(r#"{"id":"gate","kind":"markdown","root":"/a"}"#),
            only(r#"{"id":"a","kind":"gate","root":"/a"}"#),
            only(r#"{"id":"","kind":"markdown","root":"/a"}"#),
            only(r#"{"id":"a","kind":"slack","root":"/a"}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","command":"/bin/a"}"#),
            only(r#"{"id":"a","kind":"codex","root":"/a","entries":["thinking"]}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","entries":["message"]}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","entries":[]}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","window":true}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","backfill":1}"#),
            only(r#"{"id":"a","kind":"markdown","root":"/a","urgent":"yes"}"#),
            with(r#","exclude":{"paths":["x"]}"#),
            with(r#","exclude":{"text":[""]}"#),
            with(r#","exclude":{"names":[]}"#),
            with(r#","max_text_bytes":0"#),
            with("") + "}",
        ] {
            let error = parse(&json).expect_err(&json);
            assert_eq!(error.code(), "invalid_configuration", "{json}");
        }
    }

    #[test]
    fn a_path_exclusion_ignores_a_trailing_separator() {
        let config = parse(
            r#"{"version":1,"sources":[{"id":"notes","kind":"markdown","root":"/studio"}],"exclude":{"paths":["/studio/private/"]}}"#,
        )
        .unwrap();
        assert_eq!(config.exclude.paths.unwrap(), ["/studio/private"]);
    }

    #[test]
    fn a_scope_names_the_kind_and_the_root() {
        let source = Source {
            id: "a".into(),
            kind: Kind::Markdown,
            root: "/R&D <1>".into(),
            entries: Vec::new(),
            backfill: true,
            urgent: true,
        };
        assert_eq!(
            source.scope().unwrap(),
            r#"["markdown","/R\u0026D \u003c1\u003e"]"#
        );
    }
}
