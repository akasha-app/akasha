//! What stands in the conversations of what is done for them at the moment.

use crate::outside::Tells;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// Slack takes a line away after two minutes, and it is shown anew before.
const AGAIN: Duration = Duration::from_secs(90);
/// How long a line counts as standing that no run took over.
const LAPSES: Duration = Duration::from_secs(120);

/// A conversation, and its line or that there is none any more.
type Change = (String, Option<String>);

pub struct Shown {
    stands: HashMap<String, Line>,
    changes: Sender<Change>,
}

struct Line {
    text: String,
    since: Instant,
    /// Whether a run said so. Before, it is what was shown when somebody was
    /// heard.
    by_run: bool,
}

impl Shown {
    /// Shows from a thread of its own, so that nobody waits for a service.
    pub fn new(tells: Arc<dyn Tells>) -> Self {
        let (changes, received) = channel();
        std::thread::spawn(move || show(&received, &*tells));
        Self {
            stands: HashMap::new(),
            changes,
        }
    }

    /// Somebody spoke, before any run works on it.
    pub fn heard(&mut self, conversation: &str, text: String, now: Instant) {
        self.put(conversation, text, now, false);
    }

    /// Takes the lines of the runs that work on a conversation now.
    pub fn follow(&mut self, runs: &HashMap<String, Option<String>>, now: Instant) {
        for (conversation, line) in runs {
            if let Some(line) = line {
                self.put(conversation, line.clone(), now, true);
            }
        }
        let changes = &self.changes;
        self.stands.retain(|conversation, line| {
            if !line.by_run {
                return now.duration_since(line.since) < LAPSES;
            }
            let stays = matches!(runs.get(conversation), Some(Some(_)));
            if !stays {
                let _ = changes.send((conversation.clone(), None));
            }
            stays
        });
    }

    fn put(&mut self, conversation: &str, text: String, now: Instant, by_run: bool) {
        if let Some(line) = self.stands.get_mut(conversation)
            && line.text == text
            && now.duration_since(line.since) < AGAIN
        {
            line.by_run |= by_run;
            return;
        }
        let _ = (self.changes).send((conversation.to_owned(), Some(text.clone())));
        let line = Line {
            text,
            since: now,
            by_run,
        };
        self.stands.insert(conversation.to_owned(), line);
    }
}

fn show(changes: &Receiver<Change>, tells: &dyn Tells) {
    while let Ok(first) = changes.recv() {
        // Of what gathered while the service answered only the last counts.
        let latest: HashMap<_, _> = std::iter::once(first).chain(changes.try_iter()).collect();
        for (conversation, line) in latest {
            tells.shows(&conversation, line.as_deref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREAD: &str = "studio/C1/1.5";

    fn shown() -> (Shown, Receiver<Change>) {
        let (changes, received) = channel();
        let stands = HashMap::new();
        (Shown { stands, changes }, received)
    }

    fn told(received: &Receiver<Change>) -> Vec<Option<String>> {
        received.try_iter().map(|(_, line)| line).collect()
    }

    fn working(line: Option<&str>) -> HashMap<String, Option<String>> {
        HashMap::from([(THREAD.to_owned(), line.map(Into::into))])
    }

    #[test]
    fn a_line_is_shown_once_and_taken_away_when_the_run_is_over() {
        let (mut shown, received) = shown();
        let now = Instant::now();
        shown.heard(THREAD, "is thinking…".into(), now);
        // The run began and has not said anything.
        shown.follow(&working(None), now);
        for line in ["is thinking…", "I look it up.", "I look it up."] {
            shown.follow(&working(Some(line)), now);
        }
        let lines = ["is thinking…", "I look it up."].map(|line| Some(line.to_owned()));
        assert_eq!(told(&received), lines);
        for _ in 0..2 {
            shown.follow(&HashMap::new(), now);
        }
        assert_eq!(told(&received), [None]);
    }

    #[test]
    fn an_answer_takes_the_line_away_while_the_run_goes_on() {
        let (mut shown, received) = shown();
        let now = Instant::now();
        shown.follow(&working(Some("I look it up.")), now);
        shown.follow(&working(None), now);
        shown.follow(&working(None), now);
        shown.follow(&working(Some("I look it up.")), now);
        let line = Some("I look it up.".to_owned());
        assert_eq!(told(&received), [line.clone(), None, line]);
    }

    #[test]
    fn a_line_that_stands_long_is_shown_anew_before_the_service_drops_it() {
        let (mut shown, received) = shown();
        let now = Instant::now();
        let after = |seconds| now + Duration::from_secs(seconds);
        for at in [0, 60, 91, 120, 182] {
            shown.follow(&working(Some("I look it up.")), after(at));
        }
        assert_eq!(told(&received).len(), 3);
    }

    #[test]
    fn what_no_run_took_over_is_left_to_the_service() {
        let (mut shown, received) = shown();
        let now = Instant::now();
        shown.heard(THREAD, "Held back".into(), now);
        shown.follow(&HashMap::new(), now + LAPSES);
        assert!(shown.stands.is_empty());
        assert_eq!(told(&received), [Some("Held back".to_owned())]);
    }
}
