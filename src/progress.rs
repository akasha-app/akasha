//! What everybody in a conversation sees of the run for it while it works:
//! the line the secretary wrote for that. Until there is one, a phrase that
//! follows from the command it runs stands in for it.

use crate::error::Result;
use crate::outside::SERVER;
use crate::places::{Places, write_anew};
use acp_adapter::acp::v1::schema::{
    ContentBlock, SessionUpdate, ToolCallStatus, ToolCallUpdateFields, ToolKind,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Thinking,
    Memory,
    Archive,
    Tasks,
    Web,
    Answer,
    Decision,
}

/// The most a service shows of a line.
const LONGEST: usize = 50;

/// One thing that is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub doing: Doing,
    /// The secretary's own words.
    pub words: Option<String>,
}

impl Line {
    pub fn of(doing: Doing) -> Self {
        Self { doing, words: None }
    }

    /// The line as everybody reads it. Words that could notify somebody or
    /// lead somewhere are not shown, but the phrase.
    pub fn text(&self, language: Option<&str>) -> String {
        let leads = |words: &String| {
            let signs = ["://", "www.", "@", "<", ">"];
            signs.iter().any(|sign| words.contains(sign))
        };
        if let Some(words) = self.words.as_ref().filter(|words| !leads(words)) {
            return match words.char_indices().nth(LONGEST - 1) {
                Some((cut, last)) if cut + last.len_utf8() < words.len() => {
                    format!("{}…", &words[..cut])
                }
                _ => words.clone(),
            };
        }
        let (english, japanese) = match self.doing {
            Doing::Thinking => ("is thinking…", "考えています…"),
            Doing::Memory => ("is looking into its memory…", "記憶を調べています…"),
            Doing::Archive => ("is searching documents…", "文書を探しています…"),
            Doing::Tasks => ("is looking at the tasks…", "タスクを見ています…"),
            Doing::Web => ("is reading a web page…", "ウェブページを読んでいます…"),
            Doing::Answer => ("is writing the answer…", "返事を書いています…"),
            Doing::Decision => (
                "is waiting for its answer to be let out…",
                "返事を出してよいかの確認を待っています…",
            ),
        };
        match is_japanese(language) {
            true => japanese.into(),
            false => english.into(),
        }
    }
}

/// What Akasha says itself is there in Japanese and in English.
pub fn is_japanese(language: Option<&str>) -> bool {
    language.and_then(|language| language.split('-').next()) == Some("ja")
}

/// Where a run leaves its line for `akasha serve`, which alone reaches Gate for
/// Akasha. The secretary cannot write there.
fn left_at(places: &Places, run: i64) -> PathBuf {
    places.run(run).join("doing")
}

/// Leaves the line of a run, or takes it away.
pub fn leave(places: &Places, run: i64, line: Option<&str>) -> Result<()> {
    let path = left_at(places, run);
    match line {
        Some(line) => write_anew(&path, line),
        None => match std::fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        },
    }
}

/// The line a run left.
pub fn left(places: &Places, run: i64) -> Option<String> {
    std::fs::read_to_string(left_at(places, run)).ok()
}

/// What a conversation is shown when its turn is held back by a limit until
/// `until`: the secretary would seem to think and then say nothing.
pub fn held(language: Option<&str>, until: Timestamp, zone: &TimeZone, now: Timestamp) -> String {
    let japanese = is_japanese(language);
    let until = until.to_zoned_datetime(zone.clone());
    let same_day = until.date() == now.to_zoned_datetime(zone.clone()).date();
    let when = match (same_day, japanese) {
        (true, _) => until.strftime("%H:%M").to_string(),
        (false, true) => until.strftime("%-m/%-d %H:%M").to_string(),
        (false, false) => until.strftime("%b %-d %H:%M").to_string(),
    };
    match japanese {
        true => format!("上限のため、{when} 以降に答えます"),
        false => format!("Held back by a limit: I answer after {when}"),
    }
}

/// What a command tells about the work.
const COMMANDS: &[(&str, Doing)] = &[
    ("akasha-cortex ", Doing::Memory),
    ("akasha-archive ", Doing::Archive),
    ("akasha task ", Doing::Tasks),
    ("akasha errand ", Doing::Tasks),
];

/// How the tool of Gate's ends that posts in a conversation. An account stands
/// before it.
const POST: &str = "__message_post";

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
    title: String,
    input: Value,
    answers: bool,
}

impl Progress {
    /// `show` gets each line, and nothing where the service took the last one
    /// away.
    pub fn new(show: impl FnMut(Option<&Line>) + Send + 'static) -> Self {
        Self::at(PACE, show)
    }

    fn at(pace: Pace, show: impl FnMut(Option<&Line>) + Send + 'static) -> Self {
        let (events, received) = channel();
        let board = Board::new(pace, Instant::now(), show);
        let thread = std::thread::spawn(move || keep(&received, board));
        Self::telling(events, Some(thread))
    }

    fn telling(events: Sender<Event>, thread: Option<JoinHandle<()>>) -> Self {
        let mut progress = Self {
            events: Some(events),
            thread,
            calls: HashMap::new(),
            said: String::new(),
            line: None,
        };
        progress.does(Line::of(Doing::Thinking));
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
                    self.does(Line::of(Doing::Thinking));
                }
            }
            SessionUpdate::ToolCall(call) => {
                // Words that nothing follows are the end of the turn.
                let words = sentence(&std::mem::take(&mut self.said));
                let id = call.tool_call_id.0.to_string();
                let begun = Call {
                    kind: call.kind,
                    title: call.title.clone(),
                    ..Call::default()
                };
                self.calls.insert(id.clone(), begun);
                if let Some(words) = words {
                    self.does(Line {
                        words: Some(words),
                        ..Line::of(Doing::Thinking)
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
        if let Some(title) = &fields.title {
            call.title = title.clone();
        }
        let over = matches!(
            fields.status,
            Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
        );
        let doing = work(call);
        call.answers |= doing == Doing::Answer;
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

fn keep(events: &Receiver<Event>, mut board: Board<impl FnMut(Option<&Line>)>) {
    loop {
        let event = match board.due() {
            Some(due) => events.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match event {
            Ok(event) => board.hears(event, Instant::now),
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => board.turns(Instant::now),
        }
    }
}

/// What is shown and what comes next. It is told the time, and asks for it
/// again after showing, which can take a while.
struct Board<S> {
    pace: Pace,
    show: S,
    next: Option<Line>,
    standing: Option<Line>,
    until: Instant,
}

impl<S: FnMut(Option<&Line>)> Board<S> {
    fn new(pace: Pace, now: Instant, show: S) -> Self {
        Self {
            pace,
            show,
            next: None,
            standing: None,
            until: now,
        }
    }

    /// When the next line takes its place, if there is one.
    fn due(&self) -> Option<Instant> {
        self.next.as_ref().map(|_| self.until)
    }

    fn hears(&mut self, event: Event, now: impl Fn() -> Instant) {
        match event {
            Event::Does(line) => {
                self.next = (self.standing.as_ref() != Some(&line)).then_some(line);
            }
            Event::Answered => {
                if self.standing.is_some() {
                    (self.show)(None);
                }
                (self.next, self.standing) = (None, None);
                self.until = now() + self.pace.answer;
            }
        }
    }

    fn turns(&mut self, now: impl Fn() -> Instant) {
        let Some(line) = self.next.take() else { return };
        (self.show)(Some(&line));
        let stands = match (line.doing, &line.words) {
            (Doing::Answer, _) => self.pace.answer,
            (_, Some(_)) => self.pace.words,
            (_, None) => self.pace.phrase,
        };
        self.until = now() + stands;
        if line.doing == Doing::Answer {
            // Gate carries out at once what needs no decision.
            self.next = Some(Line::of(Doing::Decision));
        }
        self.standing = Some(line);
    }
}

fn work(call: &Call) -> Doing {
    // Each agent names the tools of a server its own way.
    let of_gate = [format!("mcp__{SERVER}__"), format!("{SERVER}.")];
    let is_gates = of_gate.iter().any(|before| call.title.starts_with(before));
    if is_gates && call.title.ends_with(POST) {
        return Doing::Answer;
    }
    let command = call.input["command"].as_str().unwrap_or_default();
    if let Some((_, doing)) = COMMANDS.iter().find(|(part, _)| command.contains(part)) {
        return *doing;
    }
    match call.kind == ToolKind::Fetch || call.input["url"].is_string() {
        true => Doing::Web,
        false => Doing::Thinking,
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
        let told = |language, until| held(language, until, &zone, now);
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
            "Held back by a limit: I answer after 23:30"
        );
        let longest = told(None, later);
        assert_eq!(longest, "Held back by a limit: I answer after Dec 27 10:12");
        assert!(longest.chars().count() <= LONGEST);
    }

    #[test]
    fn a_line_is_short_and_neither_calls_anybody_nor_leads_anywhere() {
        let says = |words: &str| {
            let words = Some(words.to_owned());
            Line {
                words,
                ..Line::of(Doing::Memory)
            }
        };
        let words = "I look up when the paper comes.";
        assert_eq!(says(words).text(Some("ja")), words);
        let exact = "あ".repeat(50);
        assert_eq!(says(&exact).text(None), exact);
        let long = says(&"あ".repeat(51)).text(None);
        assert_eq!(long, format!("{}…", "あ".repeat(49)));
        for leads in [
            "I ask @mika.",
            "I read https://a.example.",
            "I tell <!here>",
        ] {
            assert_eq!(says(leads).text(None), "is looking into its memory…");
            assert_eq!(says(leads).text(Some("ja-JP")), "記憶を調べています…");
        }
        for doing in [
            Doing::Thinking,
            Doing::Memory,
            Doing::Archive,
            Doing::Tasks,
            Doing::Web,
            Doing::Answer,
            Doing::Decision,
        ] {
            for language in [None, Some("ja")] {
                assert!(Line::of(doing).text(language).chars().count() <= LONGEST);
            }
        }
    }

    #[test]
    fn a_run_leaves_its_line_for_akasha_serve() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        std::fs::create_dir_all(places.run(7)).unwrap();
        assert_eq!(left(&places, 7), None);
        for line in ["is thinking…", "I look it up."] {
            leave(&places, 7, Some(line)).unwrap();
            assert_eq!(left(&places, 7).as_deref(), Some(line));
        }
        for _ in 0..2 {
            leave(&places, 7, None).unwrap();
            assert_eq!(left(&places, 7), None);
        }
    }

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const SHORT: Pace = Pace {
        phrase: Duration::from_millis(60),
        words: Duration::from_millis(60),
        answer: Duration::from_millis(60),
    };

    type Show = Box<dyn FnMut(Option<&Line>)>;

    /// Keeps a time of its own, so that no test depends on how busy the
    /// computer is.
    struct Screen {
        now: Rc<Cell<Instant>>,
        lines: Rc<RefCell<Vec<(Line, Instant)>>>,
        /// How often the last line was taken away.
        taken: Rc<Cell<usize>>,
        events: Receiver<Event>,
        board: Board<Show>,
        progress: Progress,
    }

    impl Screen {
        fn new(pace: Pace) -> Self {
            let now = Rc::new(Cell::new(Instant::now()));
            let lines = Rc::new(RefCell::new(Vec::new()));
            let taken = Rc::new(Cell::new(0));
            let show = {
                let (now, lines, taken) = (now.clone(), lines.clone(), taken.clone());
                move |line: Option<&Line>| match line {
                    Some(line) => lines.borrow_mut().push((line.clone(), now.get())),
                    None => taken.set(taken.get() + 1),
                }
            };
            let (tell, events) = channel();
            Self {
                board: Board::new(pace, now.get(), Box::new(show)),
                now,
                lines,
                taken,
                events,
                progress: Progress::telling(tell, None),
            }
        }

        fn waits(&mut self, time: Duration) {
            let now = self.now.clone();
            for event in self.events.try_iter() {
                self.board.hears(event, || now.get());
            }
            let end = now.get() + time;
            while let Some(due) = self.board.due().filter(|due| *due <= end) {
                now.set(now.get().max(due));
                self.board.turns(|| now.get());
            }
            now.set(end);
        }

        fn pause(&mut self) {
            self.waits(Duration::from_millis(250));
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
            self.calls_tool(id, "x", kind, input);
        }

        fn posts(&mut self, id: &str, title: &str) {
            // An answer can quote a command.
            let input = json!({ "text": "See", "command": "akasha-cortex " });
            self.calls_tool(id, title, ToolKind::Other, input);
        }

        fn calls_tool(&mut self, id: &str, title: &str, kind: ToolKind, input: Value) {
            let call = ToolCall::new(id.to_owned(), title.to_owned()).kind(kind);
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

        fn doings(&self) -> Vec<Doing> {
            let lines = self.lines.borrow();
            lines.iter().map(|(line, _)| line.doing).collect()
        }

        fn last(&self) -> Line {
            self.lines.borrow().last().unwrap().0.clone()
        }
    }

    #[test]
    fn it_follows_what_the_secretary_does() {
        let mut screen = Screen::new(SHORT);
        screen.pause();
        assert_eq!(screen.doings(), [Doing::Thinking]);
        for (n, (command, doing)) in [
            ("/bin/zsh -lc 'akasha-cortex recall x'", Doing::Memory),
            ("akasha-archive search paper", Doing::Archive),
            ("akasha task list", Doing::Tasks),
            ("cat /s/akasha-cortex/SKILL.md", Doing::Thinking),
        ]
        .into_iter()
        .enumerate()
        {
            screen.runs(&n.to_string(), command);
            screen.pause();
            assert_eq!(screen.last(), Line::of(doing), "{command}");
            screen.ends(&n.to_string());
        }
        let url = json!({ "url": "https://me:pass@Paper.example:8080/a?q=SECRET" });
        screen.calls("w", ToolKind::Fetch, url);
        screen.pause();
        assert_eq!(screen.last(), Line::of(Doing::Web));
        screen.runs("t", "akasha task list");
        screen.pause();
        screen.calls("q", ToolKind::Fetch, json!({ "query": "SECRET" }));
        screen.pause();
        assert_eq!(screen.last(), Line::of(Doing::Web));
        screen.thinks("SECRET");
        screen.pause();
        assert_eq!(screen.last(), Line::of(Doing::Thinking));
    }

    #[test]
    fn what_it_says_before_it_goes_on_is_shown_and_its_last_words_are_not() {
        let mut screen = Screen::new(SHORT);
        screen.says("I look up ");
        screen.says("PX-17. Then I answer.");
        screen.pause();
        assert_eq!(screen.doings(), [Doing::Thinking]);
        screen.runs("1", "akasha-archive search PX-17");
        screen.thinks("hm");
        screen.pause();
        assert_eq!(screen.last().words.as_deref(), Some("I look up PX-17."));
        screen.ends("1");
        screen.says("I see what is open.");
        screen.runs("2", "akasha task list");
        screen.pause();
        let last = screen.last();
        assert_eq!(last.words.as_deref(), Some("I see what is open."));
        screen.ends("2");
        screen.says("Answered.");
        screen.pause();
        assert_eq!(screen.last(), last);
    }

    #[test]
    fn its_own_line_stands_until_the_next_or_the_answer() {
        let mut screen = Screen::new(SHORT);
        screen.says("I look up PX-17.");
        screen.runs("1", "akasha-archive search PX-17");
        screen.ends("1");
        screen.pause();
        let line = screen.last();
        assert!(line.words.is_some());
        screen.runs("2", "akasha task list");
        screen.ends("2");
        screen.thinks("hm");
        screen.posts("3", "mcp__gate__studio__message_post");
        screen.pause();
        assert_eq!(screen.last(), line);
        assert_eq!(screen.taken.get(), 0);
        screen.ends("3");
        screen.pause();
        assert_eq!(screen.taken.get(), 1);
        screen.runs("4", "akasha task list");
        screen.pause();
        assert_eq!(screen.last(), Line::of(Doing::Tasks));
    }

    #[test]
    fn an_answer_gate_does_not_let_pass_at_once_waits_for_a_decision() {
        let mut screen = Screen::new(Pace {
            phrase: Duration::from_secs(60),
            ..SHORT
        });
        screen.pause();
        screen.posts("1", "gate.studio__message_post");
        screen.ends("1");
        screen.pause();
        assert_eq!(
            screen.doings(),
            [Doing::Thinking],
            "it was answered meanwhile"
        );

        let mut screen = Screen::new(SHORT);
        screen.posts("1", "gate.studio__message_post");
        screen.pause();
        screen.ends("1");
        // The answer took the status away, so the same one is shown again.
        screen.posts("2", "mcp__gate__studio__message_post");
        screen.pause();
        let once = [Doing::Answer, Doing::Decision];
        assert_eq!(screen.doings(), once.repeat(2));

        let mut screen = Screen::new(SHORT);
        for (n, other) in ["gate.studio__messages_list", "mcp__docs__message_post"]
            .iter()
            .enumerate()
        {
            screen.posts(&n.to_string(), other);
            screen.pause();
            assert!(!screen.doings().contains(&Doing::Answer), "{other}");
        }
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
            screen.waits(Duration::from_millis(10));
        }
        screen.waits(pace * 2);
        let lines = screen.lines.borrow();
        for two in lines.windows(2) {
            assert!(two[1].1 - two[0].1 >= pace);
        }
        assert_eq!(
            lines.last().unwrap().0,
            Line::of(Doing::Tasks),
            "the latest"
        );
    }

    /// Long enough for a computer under any load.
    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn a_line_comes_by_itself_once_the_one_before_stood_long_enough() {
        let (show, shown) = channel();
        let mut progress = Progress::at(SHORT, move |line| {
            let _ = show.send((line.cloned(), Instant::now()));
        });
        let (first, begun) = shown.recv_timeout(LONG).unwrap();
        assert_eq!(first, Some(Line::of(Doing::Thinking)));
        let call = ToolCall::new("1", "x").raw_input(json!({ "command": "akasha task list" }));
        progress.update(&SessionUpdate::ToolCall(call));
        let (next, then) = shown.recv_timeout(LONG).unwrap();
        assert_eq!(next, Some(Line::of(Doing::Tasks)));
        assert!(then - begun >= SHORT.phrase);
    }

    #[test]
    fn nothing_is_shown_after_the_end() {
        let (show, shown) = channel();
        let pace = Pace {
            phrase: LONG * 60,
            ..SHORT
        };
        let mut progress = Progress::at(pace, move |line| {
            let _ = show.send(line.cloned());
        });
        let first = shown.recv_timeout(LONG).unwrap();
        assert_eq!(first, Some(Line::of(Doing::Thinking)));
        let call = ToolCall::new("1", "x").raw_input(json!({ "command": "akasha task list" }));
        progress.update(&SessionUpdate::ToolCall(call));
        let begun = Instant::now();
        drop(progress);
        assert!(begun.elapsed() < LONG);
        assert_eq!(shown.iter().count(), 0);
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
