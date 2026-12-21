use crate::error::Result;
use crate::places;
use crate::senses::{json, paths};
use serde::{Deserialize, Deserializer, Serialize};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Claude,
    Codex,
    Markdown,
    /// The documents of Archive, in the folder Archive keeps them in.
    Archive,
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

/// What to read, as `config.toml` of Akasha says.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub sources: Vec<Source>,
    pub limits: Limits,
    /// How long a note is left alone before it counts as written.
    pub settle: Duration,
}

impl Config {
    /// Has the archive read in the folder Archive keeps it in, which its own
    /// settings name.
    pub fn with_archive(mut self, folder: &Path) -> Self {
        let folder = json::lossy(paths::bytes(&paths::clean(folder))).into_owned();
        let archives = self.sources.iter_mut();
        for source in archives.filter(|source| source.kind == Kind::Archive) {
            source.root.clone_from(&folder);
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "Written")]
pub struct Source {
    pub id: String,
    pub kind: Kind,
    pub root: String,
    pub entries: Vec<EntryType>,
    pub backfill: bool,
    /// Whether a change is worth a run at once.
    pub urgent: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: String,
    kind: Kind,
    #[serde(default, deserialize_with = "optional_path")]
    root: Option<String>,
    entries: Option<Vec<EntryType>>,
    #[serde(default)]
    backfill: bool,
    #[serde(default)]
    urgent: bool,
}

impl TryFrom<Written> for Source {
    type Error = &'static str;

    fn try_from(written: Written) -> Result<Self, &'static str> {
        if !is_name(&written.id) {
            return Err("an id is made of lowercase letters, digits and -");
        }
        if written.id == GATE || written.kind == Kind::Gate {
            return Err("gate names what Gate received");
        }
        let entries = match (written.kind, written.entries) {
            (Kind::Markdown | Kind::Archive, Some(_)) => return Err("only sessions have entries"),
            (Kind::Markdown | Kind::Archive, None) => Vec::new(),
            (_, entries) => entries.unwrap_or_else(|| vec![EntryType::Message]),
        };
        let root = match (written.kind, written.root) {
            (Kind::Archive, Some(_)) => return Err("the archive is read where Archive keeps it"),
            (Kind::Archive, None) => String::new(),
            (_, Some(root)) => root,
            (_, None) => return Err("a source names its root"),
        };
        Ok(Self {
            id: written.id,
            kind: written.kind,
            root,
            entries,
            backfill: written.backfill,
            urgent: written.urgent,
        })
    }
}

/// What is read of every source.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Limits {
    #[serde(deserialize_with = "positive")]
    pub max_text_bytes: i64,
    pub exclude: Exclude,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_text_bytes: 65_536,
            exclude: Exclude::default(),
        }
    }
}

/// An absent list is kept apart from an empty one, because the fingerprint
/// stored with each change tells them apart.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Exclude {
    #[serde(deserialize_with = "all_paths")]
    pub paths: Option<Vec<String>>,
    #[serde(deserialize_with = "texts")]
    pub text: Option<Vec<String>>,
    pub tools: Option<Vec<String>>,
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

fn optional_path<'de, D: Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    expand(&String::deserialize(from)?).map(Some)
}

fn all_paths<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<String>>, D::Error> {
    let written = Vec::<String>::deserialize(from)?;
    let paths: Result<_, _> = written.iter().map(|path| expand(path)).collect();
    paths.map(Some)
}

fn expand<E: serde::de::Error>(path: &str) -> Result<String, E> {
    let path = places::expand(path, places::home().as_deref())
        .ok_or_else(|| E::custom("not an absolute path or one that begins with ~/"))?;
    Ok(json::lossy(paths::bytes(&paths::clean(&path))).into_owned())
}

fn texts<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Vec<String>>, D::Error> {
    let texts = Vec::<String>::deserialize(from)?;
    match texts.iter().any(String::is_empty) {
        // It would leave out everything.
        true => Err(serde::de::Error::custom("an excluded text is empty")),
        false => Ok(Some(texts)),
    }
}

fn positive<'de, D: Deserializer<'de>>(from: D) -> Result<i64, D::Error> {
    let bytes = i64::deserialize(from)?;
    let wrong = || serde::de::Error::custom("not a positive number");
    (bytes > 0).then_some(bytes).ok_or_else(wrong)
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

    fn source(text: &str) -> Result<Source, toml::de::Error> {
        toml::from_str(text)
    }

    #[test]
    fn defaults_are_filled_in() {
        let source = source("id = \"claude\"\nkind = \"claude\"\nroot = \"/logs/\"").unwrap();
        assert_eq!(
            source,
            Source {
                id: "claude".into(),
                kind: Kind::Claude,
                root: "/logs".into(),
                entries: vec![EntryType::Message],
                backfill: false,
                urgent: false,
            }
        );
    }

    #[test]
    fn a_source_that_is_not_right_is_refused() {
        let with = |id: &str, kind: &str, root: &str, rest: &str| {
            source(&format!(
                "id = \"{id}\"\nkind = \"{kind}\"\nroot = \"{root}\"\n{rest}"
            ))
        };
        assert!(with("a", "markdown", "/a", "urgent = true").is_ok());
        assert!(with("a", "codex", "~/a", "entries = [\"tool_call\"]").is_ok());
        for (id, kind, root, rest) in [
            ("a", "markdown", "a", ""),
            ("A", "markdown", "/a", ""),
            ("", "markdown", "/a", ""),
            ("gate", "markdown", "/a", ""),
            ("a", "gate", "/a", ""),
            ("a", "slack", "/a", ""),
            ("a", "markdown", "/a", "command = \"/bin/a\""),
            ("a", "codex", "/a", "entries = [\"thinking\"]"),
            ("a", "markdown", "/a", "entries = []"),
            ("a", "markdown", "/a", "backfill = 1"),
            ("a", "markdown", "/a", "urgent = \"yes\""),
        ] {
            assert!(
                with(id, kind, root, rest).is_err(),
                "{id} {kind} {root} {rest}"
            );
        }
        assert!(source("id = \"a\"\nkind = \"markdown\"").is_err());
    }

    #[test]
    fn the_archive_is_read_where_archive_keeps_it() {
        let archive = source("id = \"archive\"\nkind = \"archive\"").unwrap();
        assert_eq!((archive.kind, archive.root.as_str()), (Kind::Archive, ""));
        assert!(source("id = \"a\"\nkind = \"archive\"\nroot = \"/a\"").is_err());
        assert!(source("id = \"a\"\nkind = \"archive\"\nentries = [\"message\"]").is_err());

        let notes = source("id = \"n\"\nkind = \"markdown\"\nroot = \"/n\"").unwrap();
        let config = Config {
            sources: vec![archive, notes],
            limits: Limits::default(),
            settle: Duration::ZERO,
        };
        let config = config.with_archive(Path::new("/documents/archive/"));
        let roots: Vec<&str> = config.sources.iter().map(|s| s.root.as_str()).collect();
        assert_eq!(roots, ["/documents/archive", "/n"]);
    }

    #[test]
    fn a_path_exclusion_ignores_a_trailing_separator() {
        let exclude: Exclude = toml::from_str("paths = [\"/studio/private/\"]").unwrap();
        assert_eq!(exclude.paths.unwrap(), ["/studio/private"]);
    }

    #[test]
    fn an_exclusion_that_covers_everything_or_nothing_is_refused() {
        for wrong in ["text = [\"\"]", "paths = [\"x\"]", "Paths = []"] {
            assert!(toml::from_str::<Exclude>(wrong).is_err(), "{wrong}");
        }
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
