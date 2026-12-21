//! Decodes native Claude Code and Codex session log lines into the entries
//! Senses reports.

use crate::error::Result;
use crate::senses::config::{EntryType, Kind};
use crate::senses::json;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub role: Role,
    #[serde(rename = "type")]
    pub kind: EntryType,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tool: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

/// What one native line contributes.
#[derive(Debug, Default)]
pub struct Line {
    pub entries: Vec<Entry>,
    /// The working directory the line records, or empty.
    pub location: String,
}

/// Maps tool call IDs to tool names, so a result names the tool that produced
/// it even when the native result record does not.
pub type Calls = BTreeMap<String, String>;

/// Returns nothing for records it does not recognize: native formats grow new
/// record types, and an unknown one must not stop the session.
pub fn decode(kind: Kind, line: &[u8], calls: &mut Calls) -> Line {
    let line = json::lossy(line);
    match kind {
        Kind::Claude => claude(&line, calls),
        Kind::Codex => codex(&line, calls),
        Kind::Markdown | Kind::Archive | Kind::Gate => Ok(Line::default()),
    }
    .unwrap_or_default()
}

fn entry(role: Role, kind: EntryType, time: &str, tool: &str, text: String) -> Entry {
    Entry {
        role,
        kind,
        time: time.to_owned(),
        tool: tool.to_owned(),
        text,
        truncated: false,
    }
}

#[derive(Default)]
struct ClaudeRecord<'a> {
    kind: String,
    cwd: String,
    timestamp: String,
    is_meta: bool,
    role: String,
    content: Option<&'a RawValue>,
}

impl<'a> ClaudeRecord<'a> {
    fn parse(line: &'a str) -> Result<Self> {
        let mut record = Self::default();
        for (key, value) in json::members(line)? {
            let names = ["type", "cwd", "timestamp", "isMeta", "message"];
            match json::name(&key, &names) {
                Some("type") => json::assign_text(value, &mut record.kind)?,
                Some("cwd") => json::assign_text(value, &mut record.cwd)?,
                Some("timestamp") => json::assign_text(value, &mut record.timestamp)?,
                Some("isMeta") => json::assign(value, &mut record.is_meta)?,
                Some("message") => record.parse_message(value)?,
                _ => {}
            }
        }
        Ok(record)
    }

    fn parse_message(&mut self, message: &'a RawValue) -> Result<()> {
        for (key, value) in json::members(message.get())? {
            match json::name(&key, &["role", "content"]) {
                Some("role") => json::assign_text(value, &mut self.role)?,
                Some("content") => self.content = Some(value),
                _ => {}
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct ClaudeBlock<'a> {
    kind: String,
    text: String,
    id: String,
    name: String,
    input: Option<&'a RawValue>,
    tool_use_id: String,
    content: Option<&'a RawValue>,
}

impl<'a> ClaudeBlock<'a> {
    fn parse(block: &'a RawValue) -> Result<Self> {
        let mut parsed = Self::default();
        for (key, value) in json::members(block.get())? {
            let names = [
                "type",
                "text",
                "id",
                "name",
                "input",
                "tool_use_id",
                "content",
            ];
            match json::name(&key, &names) {
                Some("type") => json::assign_text(value, &mut parsed.kind)?,
                Some("text") => json::assign_text(value, &mut parsed.text)?,
                Some("id") => json::assign_text(value, &mut parsed.id)?,
                Some("name") => json::assign_text(value, &mut parsed.name)?,
                Some("input") => parsed.input = Some(value),
                Some("tool_use_id") => json::assign_text(value, &mut parsed.tool_use_id)?,
                Some("content") => parsed.content = Some(value),
                _ => {}
            }
        }
        Ok(parsed)
    }
}

fn claude(line: &str, calls: &mut Calls) -> Result<Line> {
    let record = ClaudeRecord::parse(line)?;
    let time = &record.timestamp;
    let mut line = Line {
        location: record.cwd,
        ..Line::default()
    };
    if !matches!(record.kind.as_str(), "user" | "assistant") || record.is_meta {
        return Ok(line);
    }
    let Some(content) = record.content else {
        return Ok(line);
    };
    let role = match record.role.as_str() {
        "assistant" => Role::Assistant,
        _ => Role::User,
    };
    if let Ok(text) = json::text(content.get()) {
        if !text.is_empty() {
            line.entries
                .push(entry(role, EntryType::Message, time, "", text));
        }
        return Ok(line);
    }
    let Ok(blocks) = blocks(content, ClaudeBlock::parse) else {
        return Ok(line);
    };
    for block in blocks {
        line.entries.push(match block.kind.as_str() {
            "text" if !block.text.is_empty() => {
                entry(role, EntryType::Message, time, "", block.text)
            }
            "tool_use" => {
                let input = block.input.map_or("", RawValue::get).to_owned();
                let call = entry(
                    Role::Assistant,
                    EntryType::ToolCall,
                    time,
                    &block.name,
                    input,
                );
                calls.insert(block.id, block.name);
                call
            }
            "tool_result" => {
                let tool = calls.get(&block.tool_use_id).map_or("", String::as_str);
                let text = content_text(block.content);
                entry(Role::Tool, EntryType::ToolResult, time, tool, text)
            }
            _ => continue,
        });
    }
    Ok(line)
}

#[derive(Default)]
struct CodexRecord<'a> {
    timestamp: String,
    kind: String,
    payload: CodexPayload<'a>,
}

#[derive(Default)]
struct CodexPayload<'a> {
    kind: String,
    cwd: String,
    role: String,
    content: Option<&'a RawValue>,
    name: String,
    arguments: Option<&'a RawValue>,
    input: Option<&'a RawValue>,
    output: Option<&'a RawValue>,
    call_id: String,
}

impl<'a> CodexRecord<'a> {
    fn parse(line: &'a str) -> Result<Self> {
        let mut record = Self::default();
        for (key, value) in json::members(line)? {
            match json::name(&key, &["timestamp", "type", "payload"]) {
                Some("timestamp") => json::assign_text(value, &mut record.timestamp)?,
                Some("type") => json::assign_text(value, &mut record.kind)?,
                Some("payload") => record.payload.parse(value)?,
                _ => {}
            }
        }
        Ok(record)
    }
}

impl<'a> CodexPayload<'a> {
    fn parse(&mut self, payload: &'a RawValue) -> Result<()> {
        for (key, value) in json::members(payload.get())? {
            let names = [
                "type",
                "cwd",
                "role",
                "content",
                "name",
                "arguments",
                "input",
                "output",
                "call_id",
            ];
            match json::name(&key, &names) {
                Some("type") => json::assign_text(value, &mut self.kind)?,
                Some("cwd") => json::assign_text(value, &mut self.cwd)?,
                Some("role") => json::assign_text(value, &mut self.role)?,
                Some("content") => self.content = Some(value),
                Some("name") => json::assign_text(value, &mut self.name)?,
                Some("arguments") => self.arguments = Some(value),
                Some("input") => self.input = Some(value),
                Some("output") => self.output = Some(value),
                Some("call_id") => json::assign_text(value, &mut self.call_id)?,
                _ => {}
            }
        }
        Ok(())
    }
}

/// Codex injects host context as user messages; these are instructions to the
/// agent, not something the person said.
const CODEX_HOST_PREFIXES: [&str; 3] = [
    "<environment_context>",
    "<user_instructions>",
    "# AGENTS.md instructions",
];

fn codex(line: &str, calls: &mut Calls) -> Result<Line> {
    let CodexRecord {
        timestamp: time,
        kind,
        payload,
    } = CodexRecord::parse(line)?;
    let mut line = Line::default();
    match kind.as_str() {
        "session_meta" | "turn_context" => line.location = payload.cwd,
        "response_item" => line.entries.extend(codex_item(&time, payload, calls)),
        _ => {}
    }
    Ok(line)
}

fn codex_item(time: &str, payload: CodexPayload, calls: &mut Calls) -> Option<Entry> {
    match payload.kind.as_str() {
        "message" => {
            let role = match payload.role.as_str() {
                "user" => Role::User,
                "assistant" => Role::Assistant,
                _ => return None,
            };
            let text = content_text(payload.content);
            let start = text.trim_start();
            let from_host = CODEX_HOST_PREFIXES.iter().any(|p| start.starts_with(p));
            (!text.is_empty() && !from_host)
                .then(|| entry(role, EntryType::Message, time, "", text))
        }
        "function_call" | "custom_tool_call" => {
            let input = match payload.kind.as_str() {
                "custom_tool_call" => payload.input,
                _ => payload.arguments,
            }
            .map_or("", RawValue::get);
            let text = json::text(input).unwrap_or_else(|_| input.to_owned());
            let call = entry(
                Role::Assistant,
                EntryType::ToolCall,
                time,
                &payload.name,
                text,
            );
            calls.insert(payload.call_id, payload.name);
            Some(call)
        }
        "function_call_output" | "custom_tool_call_output" => {
            let tool = calls.get(&payload.call_id).map_or("", String::as_str);
            let text = content_text(payload.output);
            Some(entry(Role::Tool, EntryType::ToolResult, time, tool, text))
        }
        _ => None,
    }
}

/// Accepts a string or a list of text blocks, the two shapes both formats use
/// for message and tool output content, and Codex's older `output` object.
fn content_text(content: Option<&RawValue>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    if let Ok(text) = json::text(content.get()) {
        return text;
    }
    if let Ok(texts) = blocks(content, |block| text_members(block, &["type", "text"])) {
        let texts: Vec<_> = texts
            .into_iter()
            .map(|[_, text]| text)
            .filter(|text| !text.is_empty())
            .collect();
        return texts.join("\n");
    }
    match text_members(content, &["output"]) {
        Ok([output]) if !output.is_empty() => output,
        _ => content.get().to_owned(),
    }
}

fn blocks<'a, T>(
    content: &'a RawValue,
    parse: impl FnMut(&'a RawValue) -> Result<T>,
) -> Result<Vec<T>> {
    json::elements(content.get())?
        .unwrap_or_default()
        .into_iter()
        .map(parse)
        .collect()
}

fn text_members<const N: usize>(object: &RawValue, names: &[&str; N]) -> Result<[String; N]> {
    let mut texts = [const { String::new() }; N];
    for (key, value) in json::members(object.get())? {
        if let Some(name) = json::name(&key, names)
            && let Some(at) = names.iter().position(|known| *known == name)
        {
            json::assign_text(value, &mut texts[at])?;
        }
    }
    Ok(texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Expected<'a> = (Role, EntryType, &'a str, &'a str, &'a str);

    fn decode_all(kind: Kind, lines: &[&str]) -> (String, Vec<Entry>) {
        let mut calls = Calls::new();
        let (mut location, mut entries) = (String::new(), Vec::new());
        for line in lines {
            let line = decode(kind, line.as_bytes(), &mut calls);
            if !line.location.is_empty() {
                location = line.location;
            }
            entries.extend(line.entries);
        }
        (location, entries)
    }

    fn expect(want: &[Expected]) -> Vec<Entry> {
        want.iter()
            .map(|&(role, kind, time, tool, text)| entry(role, kind, time, tool, text.into()))
            .collect()
    }

    #[test]
    fn claude_messages_tool_calls_and_results_become_entries() {
        let (location, entries) = decode_all(
            Kind::Claude,
            &[
                r#"{"type":"user","cwd":"/studio","timestamp":"t1","message":{"role":"user","content":"Use matte coating for PX-17."}}"#,
                r#"{"type":"assistant","cwd":"/studio","timestamp":"t2","message":{"role":"assistant","content":[{"type":"thinking","thinking":"private"},{"type":"text","text":"Noted."},{"type":"tool_use","id":"c1","name":"Bash","input":{"command": "ls"}}]}}"#,
                r#"{"type":"user","cwd":"/studio","timestamp":"t3","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"c1","content":[{"type":"text","text":"proofs.md"},{"type":"image"},{"type":"text","text":"plan.md"}]}]}}"#,
            ],
        );
        assert_eq!(location, "/studio");
        assert_eq!(
            entries,
            expect(&[
                (
                    Role::User,
                    EntryType::Message,
                    "t1",
                    "",
                    "Use matte coating for PX-17."
                ),
                (Role::Assistant, EntryType::Message, "t2", "", "Noted."),
                (
                    Role::Assistant,
                    EntryType::ToolCall,
                    "t2",
                    "Bash",
                    r#"{"command": "ls"}"#
                ),
                (
                    Role::Tool,
                    EntryType::ToolResult,
                    "t3",
                    "Bash",
                    "proofs.md\nplan.md"
                ),
            ])
        );
    }

    #[test]
    fn claude_metadata_and_injected_records_are_not_entries() {
        for line in [
            r#"{"type":"summary","summary":"x"}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"Caveat: injected"}}"#,
            r#"{"type":"file-history-snapshot"}"#,
            r#"{"type":"user","message":"text"}"#,
            r#"{"type":"user","message":null}"#,
            r#"{"type":"user","timestamp":1,"message":{"content":"x"}}"#,
            r#"{"type":"user","message":{"content":["x"]}}"#,
            "not json",
            "",
        ] {
            let (_, entries) = decode_all(Kind::Claude, &[line]);
            assert_eq!(entries, [], "{line}");
        }
    }

    #[test]
    fn text_cut_inside_a_character_is_still_decoded() {
        let (_, entries) = decode_all(
            Kind::Claude,
            &[r#"{"type":"user","message":{"content":"cut \ud83d"}}"#],
        );
        assert_eq!(entries[0].text, "cut \u{fffd}");
    }

    #[test]
    fn codex_entries_skip_reasoning_and_host_instructions() {
        let (location, entries) = decode_all(
            Kind::Codex,
            &[
                r#"{"timestamp":"t0","type":"session_meta","payload":{"cwd":"/studio"}}"#,
                r#"{"timestamp":"t1","type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"system rules"}]}}"#,
                r#"{"timestamp":"t1","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":" <environment_context>cwd</environment_context>"}]}}"#,
                r#"{"timestamp":"t2","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Pickup moved to Thursday."}]}}"#,
                r#"{"timestamp":"t3","type":"response_item","payload":{"type":"reasoning","summary":[]}}"#,
                r#"{"timestamp":"t4","type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"cmd\":\"date\"}","call_id":"k"}}"#,
                r#"{"timestamp":"t5","type":"response_item","payload":{"type":"function_call_output","call_id":"k","output":"Thu"}}"#,
                r#"{"timestamp":"t6","type":"response_item","payload":{"type":"custom_tool_call","name":"patch","input":"*** Begin","call_id":"p"}}"#,
                r#"{"timestamp":"t7","type":"response_item","payload":{"type":"custom_tool_call_output","call_id":"p","output":{"output":"done"}}}"#,
                r#"{"timestamp":"t8","type":"event_msg","payload":{"type":"token_count"}}"#,
            ],
        );
        assert_eq!(location, "/studio");
        assert_eq!(
            entries,
            expect(&[
                (
                    Role::User,
                    EntryType::Message,
                    "t2",
                    "",
                    "Pickup moved to Thursday."
                ),
                (
                    Role::Assistant,
                    EntryType::ToolCall,
                    "t4",
                    "shell",
                    r#"{"cmd":"date"}"#
                ),
                (Role::Tool, EntryType::ToolResult, "t5", "shell", "Thu"),
                (
                    Role::Assistant,
                    EntryType::ToolCall,
                    "t6",
                    "patch",
                    "*** Begin"
                ),
                (Role::Tool, EntryType::ToolResult, "t7", "patch", "done"),
            ])
        );
    }

    #[test]
    fn output_of_an_unknown_shape_is_kept_as_written() {
        for (content, want) in [
            (r#"{"code": 1}"#, r#"{"code": 1}"#),
            (r#"[1, 2]"#, "[1, 2]"),
            ("true", "true"),
            ("null", ""),
            ("[]", ""),
        ] {
            let line = format!(
                r#"{{"type":"response_item","payload":{{"type":"function_call_output","output":{content}}}}}"#
            );
            let (_, entries) = decode_all(Kind::Codex, &[&line]);
            assert_eq!(entries[0].text, want, "{content}");
        }
    }
}
