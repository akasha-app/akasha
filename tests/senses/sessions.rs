use super::fixture::{CLAUDE, Fixture, claude, one};
use akasha::senses::ChangeKind::Appended;

#[test]
fn sessions_report_newly_appended_entries_only() {
    let f = Fixture::new(CLAUDE);
    f.write(
        "claude/p/s1.jsonl",
        claude("user", "/studio", "t1", r#""Proofs use blue paper.""#),
    );
    f.sync_and_read();

    f.append(
        "claude/p/s1.jsonl",
        &(claude("user", "/studio", "t2", r#""Use matte coating for PX-17.""#)
            + &claude(
                "assistant",
                "/studio",
                "t3",
                r#"[{"type":"text","text":"Noted."},{"type":"tool_use","id":"c","name":"Bash","input":{}}]"#,
            )),
    );
    let c = one(f.sync_and_read());
    assert_eq!(c.change, Appended);
    assert_eq!(
        (c.entity.as_str(), c.location.as_str()),
        ("p/s1.jsonl", "/studio")
    );
    let texts: Vec<_> = c.entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["Use matte coating for PX-17.", "Noted."]);
}

#[test]
fn an_unfinished_last_line_waits_for_the_next_run() {
    let f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();

    let line = claude("user", "/studio", "t1", r#""Pickup moved.""#);
    f.append("claude/s.jsonl", &line[..20]);
    assert_eq!(f.sync_and_read(), []);
    f.append("claude/s.jsonl", &line[20..]);
    assert_eq!(one(f.sync_and_read()).entries[0].text, "Pickup moved.");
}

#[test]
fn new_sessions_are_reported_from_their_first_entry() {
    let f = Fixture::new(CLAUDE);
    f.mkdir("claude");
    f.sync_and_read();
    f.write(
        "claude/new.jsonl",
        claude("user", "/studio", "t1", r#""Hello.""#),
    );
    assert_eq!(one(f.sync_and_read()).entries[0].text, "Hello.");
}

#[test]
fn a_rewritten_session_becomes_the_new_baseline() {
    let f = Fixture::new(CLAUDE);
    f.write(
        "claude/s.jsonl",
        claude("user", "/studio", "t1", r#""First.""#),
    );
    f.sync_and_read();
    let rewritten = claude("user", "/studio", "t9", r#""Rewritten.""#);
    f.write("claude/s.jsonl", &rewritten);
    assert_eq!(f.sync_and_read(), []);
    f.append(
        "claude/s.jsonl",
        &claude("user", "/studio", "t10", r#""Next.""#),
    );
    assert_eq!(one(f.sync_and_read()).entries[0].text, "Next.");
}

#[test]
fn only_messages_are_reported_by_default() {
    let f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &claude(
            "assistant",
            "/studio",
            "t1",
            r#"[{"type":"tool_use","id":"g","name":"Grep","input":{}}]"#,
        ),
    );
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_result_names_the_tool_called_in_an_earlier_run() {
    let f = Fixture::new(
        r#"{"version":1,"sources":[{"id":"claude","kind":"claude","root":"DIR/claude","entries":["tool_result"]}]}"#,
    );
    f.write(
        "claude/s.jsonl",
        claude(
            "assistant",
            "/studio",
            "t1",
            r#"[{"type":"tool_use","id":"g","name":"Grep","input":{}}]"#,
        ),
    );
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        r#"{"type":"user","timestamp":"t2","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"g","content":"PX-17"}]}}
"#,
    );
    let c = one(f.sync_and_read());
    assert_eq!(c.entries[0].tool, "Grep");
    assert_eq!(c.location, "/studio");
}

#[test]
fn many_appended_entries_are_split_into_changes() {
    let f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &claude("user", "/studio", "t", r#""entry""#).repeat(51),
    );
    let got = f.sync_and_read();
    let sizes: Vec<_> = got.iter().map(|c| c.entries.len()).collect();
    assert_eq!(sizes, [50, 1]);
    assert_ne!(got[0].id, got[1].id);
}

#[test]
fn entries_from_different_working_directories_are_separate_changes() {
    let f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    f.append(
        "claude/s.jsonl",
        &(claude("user", "/proofs", "t1", r#""one""#)
            + &claude("user", "/studio", "t2", r#""two""#)),
    );
    let got = f.sync_and_read();
    let places: Vec<_> = got.iter().map(|c| c.location.as_str()).collect();
    assert_eq!(places, ["/proofs", "/studio"]);
}

#[test]
fn a_line_over_the_size_limit_is_skipped_and_later_ones_are_read() {
    let f = Fixture::new(CLAUDE);
    f.write("claude/s.jsonl", "");
    f.sync_and_read();
    let huge = format!("\"{}\"", "a".repeat(16 << 20));
    f.append(
        "claude/s.jsonl",
        &(claude("user", "/studio", "t1", &huge) + &claude("user", "/studio", "t2", r#""after""#)),
    );
    let results = f.sync();
    assert_eq!(results[0].error.as_deref(), Some("too_large"));
    assert_eq!(one(f.sync_and_read()).entries[0].text, "after");
}

#[test]
fn an_unreadable_session_directory_keeps_its_position() {
    let f = Fixture::new(CLAUDE);
    f.write(
        "claude/p/s.jsonl",
        claude("user", "/studio", "t1", r#""old message""#),
    );
    f.sync_and_read();
    f.chmod("claude/p", 0);
    f.sync_and_read();
    f.chmod("claude/p", 0o700);
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn a_session_unreadable_at_the_quiet_start_stays_quiet_when_readable() {
    let f = Fixture::new(CLAUDE);
    f.write(
        "claude/s.jsonl",
        claude("user", "/studio", "t1", r#""Old request.""#),
    );
    f.chmod("claude/s.jsonl", 0);
    f.sync_and_read();
    f.chmod("claude/s.jsonl", 0o600);
    assert_eq!(f.sync_and_read(), []);
    f.append(
        "claude/s.jsonl",
        &claude("user", "/studio", "t2", r#""New request.""#),
    );
    let c = one(f.sync_and_read());
    assert_eq!(c.entries.len(), 1);
    assert_eq!(c.entries[0].text, "New request.");
}

#[test]
fn a_session_directory_unreadable_at_the_quiet_start_stays_quiet_when_readable() {
    let f = Fixture::new(CLAUDE);
    f.write(
        "claude/old/s.jsonl",
        claude("user", "/studio", "t1", r#""Old request.""#),
    );
    f.chmod("claude/old", 0);
    f.sync_and_read();
    f.chmod("claude/old", 0o700);
    assert_eq!(f.sync_and_read(), []);
}

#[test]
fn what_the_crew_did_is_no_news() {
    let f = Fixture::new(CLAUDE);
    f.mkdir("claude");
    f.sync_and_read();
    let line = claude("user", "/studio", "t1", r#""Print the proofs.""#);
    f.write("claude/p/crew-1.jsonl", &line);
    f.write("claude/p/crew-1/agents/a.jsonl", &line);
    f.write("claude/p/mine.jsonl", &line);
    assert_eq!(one(f.sync_and_read()).entity, "p/mine.jsonl");
}
