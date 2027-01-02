//! What each run thought, did and was refused, written by the process of the
//! run from what the agent reports. It holds texts, so it lies apart from
//! the records, where the secretary cannot read it.

use crate::error::Result;
use crate::inbox::create_schema;
use crate::places::Places;
use acp_adapter::acp::v1::schema::{
    ContentBlock, ContentChunk, SessionUpdate, ToolCallContent, ToolCallStatus,
};
use jiff::Timestamp;
use rusqlite::{Connection, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

const SCHEMA: &str = "
PRAGMA journal_mode=WAL;
CREATE TABLE IF NOT EXISTS entries(
  run INTEGER NOT NULL,
  n INTEGER NOT NULL,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  body TEXT NOT NULL,
  PRIMARY KEY(run,n)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS entries_at ON entries(at);
";

const PATIENCE: Duration = Duration::from_secs(20);
/// How long entries are kept.
const KEEP: i64 = 30 * 24 * 3600;
/// A growing text is written down this often while it arrives.
const PACE: Duration = Duration::from_millis(300);
/// The longest output of a tool that is kept.
const OUTPUT: usize = 16_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// What the run was started with.
    Prompt,
    Thought,
    Message,
    Plan,
    Tool,
    Result,
    /// A request for permission and its answer.
    Permission,
    /// A host the agent was not let through to.
    Host,
    Usage,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub n: i64,
    pub at: Timestamp,
    pub kind: Kind,
    pub body: Value,
}

pub struct Journal(Connection);

impl Journal {
    pub fn open(places: &Places) -> Result<Self> {
        let connection = Connection::open(places.journal())?;
        connection.busy_timeout(PATIENCE)?;
        connection.pragma_update(None, "secure_delete", true)?;
        create_schema(&connection, SCHEMA)?;
        Ok(Self(connection))
    }

    pub fn add(&self, run: i64, kind: Kind, body: &Value) -> Result<i64> {
        let sql = "INSERT INTO entries(run,n,at,kind,body)
                   SELECT ?1,coalesce(max(n),0)+1,?2,?3,?4 FROM entries WHERE run=?1 RETURNING n";
        let now = Timestamp::now().as_millisecond();
        let kind = json!(kind);
        let params = params![run, now, kind.as_str(), body.to_string()];
        Ok(self.0.query_row(sql, params, |row| row.get(0))?)
    }

    fn change(&self, run: i64, n: i64, body: &Value) -> Result<()> {
        let sql = "UPDATE entries SET body=?3 WHERE run=?1 AND n=?2";
        self.0.execute(sql, params![run, n, body.to_string()])?;
        Ok(())
    }

    /// The entries of a run from `from` on.
    pub fn of_run(&self, run: i64, from: i64) -> Result<Vec<Entry>> {
        let sql = "SELECT n,at,kind,body FROM entries WHERE run=? AND n>=? ORDER BY n";
        let mut statement = self.0.prepare_cached(sql)?;
        let rows = statement.query_map([run, from], entry)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn forget_old(&self, now: Timestamp) -> Result<()> {
        let before = (now.as_second() - KEEP) * 1000;
        // A run is kept or removed as a whole.
        let sql = "DELETE FROM entries WHERE run IN (SELECT run FROM entries GROUP BY run HAVING max(at)<?)";
        self.0.execute(sql, [before])?;
        Ok(())
    }

    /// The runs with an entry that holds the text.
    pub fn find(&self, text: &str) -> Result<Vec<i64>> {
        let mut statement = self
            .0
            .prepare("SELECT run,body FROM entries ORDER BY run")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, value(row, 1)?)))?;
        let mut found: Vec<i64> = Vec::new();
        for row in rows {
            let (run, body): (i64, Value) = row?;
            if found.last() != Some(&run) && holds(&body, text) {
                found.push(run);
            }
        }
        Ok(found)
    }

    /// Removes everything of a run.
    pub fn erase(&self, run: i64) -> Result<bool> {
        let removed = self.0.execute("DELETE FROM entries WHERE run=?", [run])?;
        let truncate = "PRAGMA wal_checkpoint(TRUNCATE)";
        self.0.query_row(truncate, [], |_| Ok(()))?;
        Ok(removed > 0)
    }
}

/// Whether a text is somewhere in the value.
pub(crate) fn holds(value: &Value, text: &str) -> bool {
    match value {
        Value::String(held) => held.contains(text),
        Value::Array(values) => values.iter().any(|value| holds(value, text)),
        Value::Object(map) => map.values().any(|value| holds(value, text)),
        _ => false,
    }
}

fn entry(row: &Row) -> rusqlite::Result<Entry> {
    let kind: String = row.get(2)?;
    Ok(Entry {
        n: row.get(0)?,
        at: Timestamp::from_millisecond(row.get(1)?).unwrap_or(Timestamp::UNIX_EPOCH),
        kind: serde_json::from_value(kind.into()).map_err(|error| unreadable(2, error))?,
        body: value(row, 3)?,
    })
}

fn value(row: &Row, column: usize) -> rusqlite::Result<Value> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| unreadable(column, error))
}

fn unreadable(column: usize, error: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, error.into())
}

/// Writes down what the agent reports of one run. A failure to write loses
/// the entry and never the run.
pub struct Writer {
    journal: Journal,
    run: i64,
    /// The text that is arriving in pieces.
    open: Option<Open>,
    tools: HashMap<String, (i64, Map<String, Value>)>,
    used_tools: bool,
    usage: Option<Value>,
}

struct Open {
    kind: Kind,
    n: i64,
    text: String,
    written: Instant,
}

impl Writer {
    pub fn new(journal: Journal, run: i64) -> Self {
        Self {
            journal,
            run,
            open: None,
            tools: HashMap::new(),
            used_tools: false,
            usage: None,
        }
    }

    /// Whether the agent did more than talk.
    pub fn has_used_tools(&self) -> bool {
        self.used_tools
    }

    pub fn note(&mut self, kind: Kind, body: &Value) {
        self.close();
        let _ = self.journal.add(self.run, kind, body);
    }

    pub fn update(&mut self, update: SessionUpdate) {
        match update {
            SessionUpdate::AgentThoughtChunk(chunk) => self.piece(Kind::Thought, &chunk),
            SessionUpdate::AgentMessageChunk(chunk) => self.piece(Kind::Message, &chunk),
            SessionUpdate::Plan(plan) => {
                let entries = serde_json::to_value(plan.entries).unwrap_or_default();
                self.note(Kind::Plan, &json!({ "entries": entries }));
            }
            SessionUpdate::ToolCall(call) => {
                self.close();
                self.used_tools = true;
                let id = call.tool_call_id.0.to_string();
                let mut body = Map::new();
                body.insert("title".into(), call.title.into());
                body.insert("kind".into(), json!(call.kind));
                if let Some(input) = call.raw_input {
                    body.insert("input".into(), input);
                }
                if let Ok(n) = self.journal.add(self.run, Kind::Tool, &json!(body)) {
                    self.tools.insert(id.clone(), (n, body));
                }
                self.ended(&id, call.status, &call.content, call.raw_output.as_ref());
            }
            SessionUpdate::ToolCallUpdate(update) => {
                let id = update.tool_call_id.0.as_ref();
                let fields = update.fields;
                // The input often follows the start.
                if let Some((n, body)) = self.tools.get_mut(id) {
                    let before = body.clone();
                    if let Some(title) = fields.title {
                        body.insert("title".into(), title.into());
                    }
                    if let Some(input) = fields.raw_input {
                        body.insert("input".into(), input);
                    }
                    if *body != before {
                        let _ = self.journal.change(self.run, *n, &json!(body));
                    }
                }
                let content = fields.content.unwrap_or_default();
                let status = fields.status.unwrap_or_default();
                self.ended(id, status, &content, fields.raw_output.as_ref());
            }
            SessionUpdate::UsageUpdate(usage) => {
                let cost = usage.cost.map(|cost| json!([cost.amount, cost.currency]));
                self.usage = Some(json!({
                    "used": usage.used, "size": usage.size, "cost": cost,
                }));
            }
            _ => {}
        }
    }

    fn ended(
        &mut self,
        id: &str,
        status: ToolCallStatus,
        content: &[ToolCallContent],
        raw: Option<&Value>,
    ) {
        if !matches!(status, ToolCallStatus::Completed | ToolCallStatus::Failed) {
            return;
        }
        let mut output = String::new();
        for content in content {
            match content {
                ToolCallContent::Content(content) => output.push_str(text(&content.content)),
                ToolCallContent::Diff(diff) => {
                    let _ = writeln!(output, "{}", diff.path.display());
                }
                _ => {}
            }
        }
        if output.is_empty() {
            output = match raw {
                Some(Value::String(text)) => text.clone(),
                Some(raw) => raw.to_string(),
                None => String::new(),
            };
        }
        if let Some((cut, _)) = output.char_indices().nth(OUTPUT) {
            output.truncate(cut);
            output.push('…');
        }
        let mut body = json!({ "status": status, "output": output });
        // Tools that work at once do not end in the order they began in.
        if let Some((n, _)) = self.tools.get(id) {
            body["call"] = json!(n);
        }
        self.note(Kind::Result, &body);
    }

    fn piece(&mut self, kind: Kind, chunk: &ContentChunk) {
        let piece = text(&chunk.content);
        if piece.is_empty() {
            return;
        }
        if self.open.as_ref().is_none_or(|open| open.kind != kind) {
            self.close();
            let Ok(n) = self.journal.add(self.run, kind, &json!({ "text": piece })) else {
                return;
            };
            self.open = Some(Open {
                kind,
                n,
                text: piece.into(),
                written: Instant::now(),
            });
        } else if let Some(open) = &mut self.open {
            open.text.push_str(piece);
            if open.written.elapsed() > PACE {
                let body = json!({ "text": open.text });
                let _ = self.journal.change(self.run, open.n, &body);
                open.written = Instant::now();
            }
        }
    }

    fn close(&mut self) {
        if let Some(open) = self.open.take() {
            let body = json!({ "text": open.text });
            let _ = self.journal.change(self.run, open.n, &body);
        }
    }

    pub fn finish(&mut self, end: &Value) {
        self.close();
        if let Some(usage) = self.usage.take() {
            self.note(Kind::Usage, &usage);
        }
        self.note(Kind::End, end);
    }
}

fn text(block: &ContentBlock) -> &str {
    match block {
        ContentBlock::Text(text) => &text.text,
        _ => "",
    }
}

/// What an entry says.
pub fn shown_words(entry: &Entry) -> String {
    let field = |name: &str| entry.body.get(name).and_then(Value::as_str).unwrap_or("");
    match entry.kind {
        Kind::Prompt | Kind::Thought | Kind::Message => field("text").trim().to_owned(),
        Kind::Plan => {
            let entries = entry.body["entries"].as_array();
            let lines = entries.into_iter().flatten().map(|step| {
                let status = step["status"].as_str().unwrap_or("");
                format!("{status}: {}", step["content"].as_str().unwrap_or(""))
            });
            lines.collect::<Vec<_>>().join("\n")
        }
        Kind::Tool => {
            let input = entry.body.get("input");
            let command = input.and_then(|input| input.get("command")?.as_str());
            match (command, input) {
                (Some(command), _) => command.to_owned(),
                (None, Some(input)) if input.as_object().is_some_and(|map| !map.is_empty()) => {
                    format!("{} {input}", field("title"))
                }
                _ => field("title").to_owned(),
            }
        }
        Kind::Result => format!("{}\n{}", field("status"), field("output").trim_end()),
        Kind::Permission => {
            let answer = match (field("answer"), entry.body["allowed"] == true) {
                ("", true) => "allowed",
                ("", false) => "refused",
                (answer, _) => answer,
            };
            format!("{answer}: {}", field("what"))
        }
        Kind::Host => format!("not let through to {}", field("host")),
        Kind::Usage => format!("{} of {} tokens", entry.body["used"], entry.body["size"]),
        Kind::End => match field("error") {
            "" => field("outcome").to_owned(),
            error => format!("{} ({error})", field("outcome")),
        },
    }
}

/// An entry as a person reads it in a terminal.
pub fn shown(entry: &Entry) -> String {
    let words = shown_words(entry);
    let kind = json!(entry.kind);
    let kind = kind.as_str().unwrap_or("");
    // What a tool printed must not control the terminal.
    let words: String = words
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let words = words.trim_end().replace('\n', "\n           ");
    format!("{kind:>10} {words}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use acp_adapter::acp::v1::schema::{
        TextContent, ToolCall, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
    };

    fn writer() -> (tempfile::TempDir, Places, Writer) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let writer = Writer::new(Journal::open(&places).unwrap(), 1);
        (dir, places, writer)
    }

    fn chunk(text: &str) -> ContentChunk {
        ContentChunk::new(ContentBlock::Text(TextContent::new(text)))
    }

    fn told(places: &Places) -> Vec<(Kind, Value)> {
        let entries = Journal::open(places).unwrap().of_run(1, 0).unwrap();
        entries.into_iter().map(|e| (e.kind, e.body)).collect()
    }

    #[test]
    fn the_pieces_of_a_text_are_one_entry() {
        let (_dir, places, mut writer) = writer();
        writer.update(SessionUpdate::AgentThoughtChunk(chunk("The stock ")));
        writer.update(SessionUpdate::AgentThoughtChunk(chunk("dries overnight.")));
        writer.update(SessionUpdate::AgentMessageChunk(chunk("Done.")));
        assert!(!writer.has_used_tools());
        writer.finish(&json!({ "outcome": "finished" }));
        assert_eq!(
            told(&places),
            [
                (
                    Kind::Thought,
                    json!({ "text": "The stock dries overnight." })
                ),
                (Kind::Message, json!({ "text": "Done." })),
                (Kind::End, json!({ "outcome": "finished" })),
            ]
        );
    }

    #[test]
    fn a_tool_is_one_entry_for_what_it_does_and_one_for_what_came_of_it() {
        let (_dir, places, mut writer) = writer();
        let call = ToolCall::new("t1", "Bash").kind(ToolKind::Execute);
        writer.update(SessionUpdate::ToolCall(call));
        assert!(writer.has_used_tools());
        let input = ToolCallUpdateFields::new().raw_input(json!({ "command": "akasha inbox" }));
        writer.update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "t1", input,
        )));
        let end = ToolCallUpdateFields::new()
            .status(ToolCallStatus::Completed)
            .raw_output(json!("3 items"));
        writer.update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(
            "t1", end,
        )));
        let told = told(&places);
        assert_eq!(told.len(), 2);
        assert_eq!(told[0].1["input"]["command"], "akasha inbox");
        assert_eq!(
            told[1],
            (
                Kind::Result,
                json!({ "call": 1, "status": "completed", "output": "3 items" })
            )
        );
    }

    #[test]
    fn a_result_names_its_tool_whatever_order_the_tools_end_in() {
        let (_dir, places, mut writer) = writer();
        for id in ["read", "count"] {
            writer.update(SessionUpdate::ToolCall(ToolCall::new(id, id)));
        }
        for id in ["count", "read", "never told of"] {
            let end = ToolCallUpdateFields::new()
                .status(ToolCallStatus::Completed)
                .raw_output(json!(id));
            writer.update(SessionUpdate::ToolCallUpdate(ToolCallUpdate::new(id, end)));
        }
        let entries = Journal::open(&places).unwrap().of_run(1, 0).unwrap();
        let (tools, results) = entries.split_at(2);
        assert_eq!(results[0].body["output"], "count");
        assert_eq!(results[0].body["call"], tools[1].n);
        assert_eq!(results[1].body["output"], "read");
        assert_eq!(results[1].body["call"], tools[0].n);
        assert_eq!(results[2].body.get("call"), None);
    }

    #[test]
    fn a_result_written_before_it_named_its_tool_reads_as_it_did() {
        let (_dir, places, _writer) = writer();
        let journal = Journal::open(&places).unwrap();
        let tool = json!({ "title": "Bash", "kind": "execute", "input": { "command": "ls" } });
        let result = json!({ "status": "completed", "output": "a.md" });
        journal.add(1, Kind::Tool, &tool).unwrap();
        journal.add(1, Kind::Result, &result).unwrap();
        let entries = journal.of_run(1, 0).unwrap();
        assert_eq!(entries[1].body, result);
        let shown: Vec<_> = entries.iter().map(shown).collect();
        assert_eq!(
            shown,
            ["      tool ls", "    result completed\n           a.md"]
        );
    }

    #[test]
    fn a_run_that_holds_a_text_is_found_and_erased() {
        let (_dir, places, mut writer) = writer();
        writer.note(Kind::Message, &json!({ "text": "Fee \"9999\"" }));
        let journal = Journal::open(&places).unwrap();
        journal
            .add(2, Kind::Message, &json!({ "text": "other" }))
            .unwrap();
        assert_eq!(journal.find("\"9999\"").unwrap(), [1]);
        assert!(journal.erase(1).unwrap());
        assert!(journal.find("9999").unwrap().is_empty());
        assert!(!journal.erase(1).unwrap());
        let file = std::fs::read(places.journal()).unwrap();
        assert!(!file.windows(4).any(|window| window == b"9999"));
        assert_eq!(journal.of_run(2, 0).unwrap().len(), 1);
    }

    #[test]
    fn entries_are_kept_for_a_month() {
        let (_dir, places, mut writer) = writer();
        writer.note(Kind::Message, &json!({ "text": "x" }));
        let journal = Journal::open(&places).unwrap();
        let after = |days: i64| Timestamp::now() + jiff::SignedDuration::from_hours(24 * days);
        journal.forget_old(after(29)).unwrap();
        assert_eq!(told(&places).len(), 1);
        journal.forget_old(after(31)).unwrap();
        assert!(told(&places).is_empty());
    }

    #[test]
    fn what_a_tool_printed_cannot_control_the_terminal() {
        let entry = Entry {
            n: 1,
            at: Timestamp::UNIX_EPOCH,
            kind: Kind::Result,
            body: json!({ "status": "completed", "output": "\u{1b}[2Jgone\nline" }),
        };
        assert_eq!(
            shown(&entry),
            "    result completed\n           [2Jgone\n           line"
        );
    }
}
