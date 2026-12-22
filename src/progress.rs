//! What everybody in a conversation sees of the run for it while it works:
//! the line the secretary wrote for that. Until there is one, a phrase that
//! follows from the command it runs stands in for it.

use acp_adapter::acp::v1::schema::{
    ContentBlock, SessionUpdate, ToolCallStatus, ToolCallUpdateFields, ToolKind,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// One thing that is shown, by the name Gate has a phrase for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub doing: &'static str,
    /// The secretary's own words.
    pub words: Option<String>,
}

impl Line {
    pub fn of(doing: &'static str) -> Self {
        Self { doing, words: None }
    }
}

/// What a conversation is shown when its turn is held back by a limit until
/// `until`: the secretary would seem to think and then say nothing. Gate has
/// phrases in Japanese and in English, so these are the two languages too.
pub fn held(language: Option<&str>, until: Timestamp, zone: &TimeZone, now: Timestamp) -> Line {
    let japanese = language.is_some_and(|language| language.split('-').next() == Some("ja"));
    let until = until.to_zoned_datetime(zone.clone());
    let same_day = until.date() == now.to_zoned_datetime(zone.clone()).date();
    let when = match (same_day, japanese) {
        (true, _) => until.strftime("%H:%M").to_string(),
        (false, true) => until.strftime("%-m/%-d %H:%M").to_string(),
        (false, false) => until.strftime("%b %-d %H:%M").to_string(),
    };
    let words = match japanese {
        true => format!("上限のため、{when} 以降に答えます"),
        false => format!("Held back by a limit: I will answer after {when}"),
    };
    Line {
        doing: THINKING,
        words: Some(words),
    }
}

const THINKING: &str = "thinking";
const WEB: &str = "web";
const ANSWER: &str = "answer";
const DECISION: &str = "decision";

/// What a command tells about the work. An answer can quote any of the
/// others, so it comes first.
const COMMANDS: &[(&str, &str)] = &[
    ("akasha-gate act ", ANSWER),
    ("akasha-cortex ", "memory"),
    ("akasha-archive ", "archive"),
    ("akasha task ", "tasks"),
    ("akasha errand ", "tasks"),
];

/// How long a line stands at least before the next takes its place.
#[derive(Clone, Copy)]
struct Pace {
    phrase: Duration,
    /// A sentence takes longer to read.
    words: Duration,
    /// An answer takes the status away. What follows is mostly the end of the
    /// turn, for which it must not come back.
    answer: Duration,
}

const PACE: Pace = Pace {
    phrase: Duration::from_secs(3),
    words: Duration::from_secs(8),
    answer: Duration::from_secs(5),
};

enum Event {
    Does(Line),
    Answered,
}

/// Shows lines from a thread of its own, so that the run never waits for it.
pub struct Progress {
    events: Option<Sender<Event>>,
    thread: Option<JoinHandle<()>>,
    calls: HashMap<String, Call>,
    said: String,
    /// What was told last.
    line: Option<Line>,
}

#[derive(Default)]
struct Call {
    kind: ToolKind,
    input: Value,
    answers: bool,
}

impl Progress {
    pub fn new(show: impl FnMut(&Line) + Send + 'static) -> Self {
        Self::at(PACE, show)
    }

    fn at(pace: Pace, show: impl FnMut(&Line) + Send + 'static) -> Self {
        let (events, received) = channel();
        let mut progress = Self {
            events: Some(events),
            thread: Some(std::thread::spawn(move || keep(&received, pace, show))),
            calls: HashMap::new(),
            said: String::new(),
            line: None,
        };
        progress.does(Line::of(THINKING));
        progress
    }

    fn tell(&self, event: Event) {
        if let Some(events) = &self.events {
            let _ = events.send(event);
        }
    }

    fn has_words(&self) -> bool {
        self.line.as_ref().is_some_and(|line| line.words.is_some())
    }

    fn does(&mut self, line: Line) {
        if self.line.as_ref() != Some(&line) {
            self.line = Some(line.clone());
            self.tell(Event::Does(line));
        }
    }

    pub fn update(&mut self, update: &SessionUpdate) {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => {
                if let ContentBlock::Text(text) = &chunk.content {
                    self.said.push_str(&text.text);
                }
            }
            // What it thinks stays in the Journal.
            SessionUpdate::AgentThoughtChunk(_) => {
                if !self.has_words() {
                    self.does(Line::of(THINKING));
                }
            }
            SessionUpdate::ToolCall(call) => {
                // Words that nothing follows are the end of the turn.
                let words = sentence(&std::mem::take(&mut self.said));
                let id = call.tool_call_id.0.to_string();
                let begun = Call {
                    kind: call.kind,
                    ..Call::default()
                };
                self.calls.insert(id.clone(), begun);
                if let Some(words) = words {
                    self.does(Line {
                        words: Some(words),
                        ..Line::of(THINKING)
                    });
                }
                let fields = ToolCallUpdateFields::new()
                    .raw_input(call.raw_input.clone())
                    .status(call.status);
                self.follow(&id, &fields);
            }
            SessionUpdate::ToolCallUpdate(update) => {
                self.follow(update.tool_call_id.0.as_ref(), &update.fields);
            }
            _ => {}
        }
    }

    fn follow(&mut self, id: &str, fields: &ToolCallUpdateFields) {
        let Some(call) = self.calls.get_mut(id) else {
            return;
        };
        // The input often follows the start.
        if let Some(input) = &fields.raw_input {
            call.input = input.clone();
        }
        let over = matches!(
            fields.status,
            Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
        );
        let doing = work(call.kind, &call.input);
        call.answers |= doing == ANSWER;
        let answers = call.answers;
        if over {
            self.calls.remove(id);
            if answers {
                self.line = None;
                self.tell(Event::Answered);
            }
        } else if !self.has_words() {
            self.does(Line::of(doing));
        }
    }
}

impl Drop for Progress {
    /// Afterwards nothing is shown that the end of the run would not take away.
    fn drop(&mut self) {
        self.events = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn keep(events: &Receiver<Event>, pace: Pace, mut show: impl FnMut(&Line)) {
    let mut next: Option<Line> = None;
    let mut standing: Option<Line> = None;
    let mut until = Instant::now();
    loop {
        let event = match next {
            Some(_) => events.recv_timeout(until.saturating_duration_since(Instant::now())),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match event {
            Ok(Event::Does(line)) => next = (standing.as_ref() != Some(&line)).then_some(line),
            Ok(Event::Answered) => {
                (next, standing) = (None, None);
                until = Instant::now() + pace.answer;
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                let Some(line) = next.take() else { continue };
                show(&line);
                until = Instant::now()
                    + match line.words {
                        Some(_) => pace.words,
                        None => pace.phrase,
                    };
                if line.doing == ANSWER {
                    // Gate carries out at once what needs no decision.
                    next = Some(Line::of(DECISION));
                    until = Instant::now() + pace.answer;
                }
                standing = Some(line);
            }
        }
    }
}

fn work(kind: ToolKind, input: &Value) -> &'static str {
    let command = input["command"].as_str().unwrap_or_default();
    if let Some((_, doing)) = COMMANDS.iter().find(|(part, _)| command.contains(part)) {
        return doing;
    }
    match kind == ToolKind::Fetch || input["url"].is_string() {
        true => WEB,
        false => THINKING,
    }
}

/// The first sentence of what was said.
fn sentence(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let mut ends = line.char_indices().filter(|(at, sign)| match sign {
        '。' | '！' | '？' => true,
        '.' | '!' | '?' => line[at + 1..].starts_with(char::is_whitespace),
        _ => false,
    });
    Some(match ends.next() {
        Some((at, sign)) => line[..at + sign.len_utf8()].into(),
        None => line.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use acp_adapter::acp::v1::schema::{ContentChunk, ToolCall, ToolCallUpdate};
    use serde_json::json;

    #[test]
    fn a_conversation_held_back_is_told_when_it_is_answered_in_the_person_s_language() {
        let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(9));
        let now: Timestamp = "2026-12-22T12:00:00Z".parse().unwrap();
        let tonight: Timestamp = "2026-12-22T14:30:00Z".parse().unwrap();
        let later: Timestamp = "2026-12-27T01:12:00Z".parse().unwrap();
        let told = |language, until| held(language, until, &zone, now).words.unwrap();
        assert_eq!(
            told(Some("ja"), tonight),
            "上限のため、23:30 以降に答えます"
        );
        assert_eq!(
            told(Some("ja-JP"), later),
            "上限のため、12/27 10:12 以降に答えます"
        );
        assert_eq!(
            told(Some("de"), tonight),
            "Held back by a limit: I will answer after 23:30"
        );
        assert_eq!(
            told(None, later),
            "Held back by a limit: I will answer after Dec 27 10:12"
        );
        assert_eq!(held(None, later, &zone, now).doing, THINKING);
    }
    use std::sync::{Arc, Mutex};

    const SHORT: Pace = Pace {
        phrase: Duration::from_millis(60),
        words: Duration::from_millis(60),
        answer: Duration::from_millis(60),
    };

    struct Screen {
        lines: Arc<Mutex<Vec<(Line, Instant)>>>,
        progress: Progress,
    }

    impl Screen {
        fn new(pace: Pace) -> Self {
            let lines = Arc::new(Mutex::new(Vec::new()));
            let shown = lines.clone();
            let progress = Progress::at(pace, move |line| {
                shown.lock().unwrap().push((line.clone(), Instant::now()));
            });
            Self { lines, progress }
        }

        fn says(&mut self, text: &str) {
            let chunk = ContentChunk::new(text.into());
            self.progress
                .update(&SessionUpdate::AgentMessageChunk(chunk));
        }

        fn thinks(&mut self, text: &str) {
            let chunk = ContentChunk::new(text.into());
            self.progress
                .update(&SessionUpdate::AgentThoughtChunk(chunk));
        }

        /// Starts a call whose input comes after it, as it does with Claude.
        fn calls(&mut self, id: &str, kind: ToolKind, input: Value) {
            let call = ToolCall::new(id.to_owned(), "x").kind(kind);
            self.progress.update(&SessionUpdate::ToolCall(call));
            let fields = ToolCallUpdateFields::new().raw_input(input);
            self.changes(id, fields);
        }

        fn runs(&mut self, id: &str, command: &str) {
            self.calls(id, ToolKind::Execute, json!({ "command": command }));
        }

        fn changes(&mut self, id: &str, fields: ToolCallUpdateFields) {
            let update = ToolCallUpdate::new(id.to_owned(), fields);
            self.progress.update(&SessionUpdate::ToolCallUpdate(update));
        }

        fn ends(&mut self, id: &str) {
            let fields = ToolCallUpdateFields::new().status(ToolCallStatus::Completed);
            self.changes(id, fields);
        }

        fn doings(&self) -> Vec<&'static str> {
            let lines = self.lines.lock().unwrap();
            lines.iter().map(|(line, _)| line.doing).collect()
        }

        fn last(&self) -> Line {
            self.lines.lock().unwrap().last().unwrap().0.clone()
        }
    }

    fn pause() {
        std::thread::sleep(Duration::from_millis(250));
    }

    #[test]
    fn it_follows_what_the_secretary_does() {
        let mut screen = Screen::new(SHORT);
        pause();
        assert_eq!(screen.doings(), ["thinking"]);
        for (n, (command, doing)) in [
            ("/bin/zsh -lc 'akasha-cortex recall x'", "memory"),
            ("akasha-archive search paper", "archive"),
            ("akasha task list", "tasks"),
            ("cat /s/akasha-cortex/SKILL.md", "thinking"),
        ]
        .into_iter()
        .enumerate()
        {
            screen.runs(&n.to_string(), command);
            pause();
            assert_eq!(screen.last(), Line::of(doing), "{command}");
            screen.ends(&n.to_string());
        }
        let url = json!({ "url": "https://me:pass@Paper.example:8080/a?q=SECRET" });
        screen.calls("w", ToolKind::Fetch, url);
        pause();
        assert_eq!(screen.last(), Line::of("web"));
        screen.runs("t", "akasha task list");
        pause();
        screen.calls("q", ToolKind::Fetch, json!({ "query": "SECRET" }));
        pause();
        assert_eq!(screen.last(), Line::of("web"));
        screen.thinks("SECRET");
        pause();
        assert_eq!(screen.last(), Line::of("thinking"));
    }

    #[test]
    fn what_it_says_before_it_goes_on_is_shown_and_its_last_words_are_not() {
        let mut screen = Screen::new(SHORT);
        screen.says("I look up ");
        screen.says("PX-17. Then I answer.");
        pause();
        assert_eq!(screen.doings(), ["thinking"]);
        screen.runs("1", "akasha-archive search PX-17");
        screen.thinks("hm");
        pause();
        assert_eq!(screen.last().words.as_deref(), Some("I look up PX-17."));
        screen.ends("1");
        screen.says("I see what is open.");
        screen.runs("2", "akasha task list");
        pause();
        let last = screen.last();
        assert_eq!(last.words.as_deref(), Some("I see what is open."));
        screen.ends("2");
        screen.says("Answered.");
        pause();
        assert_eq!(screen.last(), last);
    }

    #[test]
    fn its_own_line_stands_until_the_next_or_the_answer() {
        let mut screen = Screen::new(SHORT);
        screen.says("I look up PX-17.");
        screen.runs("1", "akasha-archive search PX-17");
        screen.ends("1");
        pause();
        let line = screen.last();
        assert!(line.words.is_some());
        screen.runs("2", "akasha task list");
        screen.ends("2");
        screen.thinks("hm");
        screen.runs("3", "akasha-gate act studio message.post");
        pause();
        assert_eq!(screen.last(), line);
        screen.ends("3");
        screen.runs("4", "akasha task list");
        pause();
        assert_eq!(screen.last(), Line::of("tasks"));
    }

    #[test]
    fn an_answer_gate_does_not_let_pass_at_once_waits_for_a_decision() {
        let mut screen = Screen::new(Pace {
            phrase: Duration::from_secs(60),
            ..SHORT
        });
        pause();
        let answer = "akasha-gate act studio message.post --input text='See akasha-cortex '";
        screen.runs("1", answer);
        screen.ends("1");
        pause();
        assert_eq!(screen.doings(), ["thinking"], "it was answered meanwhile");

        let mut screen = Screen::new(SHORT);
        screen.runs("1", answer);
        pause();
        screen.ends("1");
        // The answer took the status away, so the same one is shown again.
        screen.runs("2", answer);
        pause();
        // It may be seen thinking before the command is known.
        let mut doings = screen.doings();
        doings.retain(|doing| *doing != "thinking");
        assert_eq!(doings, ["answer", "decision", "answer", "decision"]);
    }

    #[test]
    fn many_changes_become_few() {
        let pace = Duration::from_millis(200);
        let mut screen = Screen::new(Pace {
            phrase: pace,
            words: pace,
            answer: pace,
        });
        for n in 0..50 {
            let command = ["akasha-cortex x", "akasha task x"][n % 2];
            screen.runs(&n.to_string(), command);
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(pace * 2);
        let lines = screen.lines.lock().unwrap();
        for two in lines.windows(2) {
            assert!(two[1].1 - two[0].1 >= pace);
        }
        assert_eq!(lines.last().unwrap().0, Line::of("tasks"), "the latest");
    }

    #[test]
    fn nothing_is_shown_after_the_end() {
        let mut screen = Screen::new(Pace {
            phrase: Duration::from_secs(60),
            ..SHORT
        });
        pause();
        screen.runs("1", "akasha task list");
        let lines = screen.lines.clone();
        let begun = Instant::now();
        drop(screen);
        assert!(begun.elapsed() < Duration::from_secs(5));
        assert_eq!(lines.lock().unwrap().len(), 1);
    }

    #[test]
    fn only_the_first_sentence_is_taken() {
        for (text, first) in [
            (
                "\n 紙の在庫を調べます。次に返事を書きます。",
                "紙の在庫を調べます。",
            ),
            ("Version 1.2 is out! Good", "Version 1.2 is out!"),
            ("Two\nlines", "Two"),
        ] {
            assert_eq!(sentence(text).as_deref(), Some(first));
        }
        assert_eq!(sentence(" \n"), None);
    }
}
