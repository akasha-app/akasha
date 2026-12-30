//! Moves what arrives at Gate into the Inbox.

use super::arrival::arrival;
use super::{LOOK, Outside, Up, receiver};
use crate::consent::{Consent, Keeps, Limits};
use crate::error::Result;
use crate::places::Places;
use crate::senses::Engine;
use crate::serve::{self, Event as News, Events};
use akasha_gate::{Event, EventId, EventKind};
use jiff::Timestamp;
use serde_json::Value;
use std::time::Duration;

/// The part of `akasha serve` its problems are told of under.
const PART: &str = "arrivals";

/// How many events are taken at once.
const AT_ONCE: usize = 100;
/// How long is waited for something new.
const WAIT: Duration = Duration::from_secs(60);

/// Gate, as far as it hands over what arrives.
trait Source {
    fn next(&self, limit: usize) -> Result<Vec<Event>>;

    /// Lets Akasha's hook hear of it, which says whether it may be kept.
    fn take(&self, event: &Event) -> Result<Keeps>;

    fn confirm(&self, ids: &[EventId]) -> Result<()>;
}

impl Source for Up {
    fn next(&self, limit: usize) -> Result<Vec<Event>> {
        Ok(self.wait(self.gate.events(&receiver(), limit, WAIT))?)
    }

    fn take(&self, event: &Event) -> Result<Keeps> {
        self.wait(self.hook.take(event))
    }

    fn confirm(&self, ids: &[EventId]) -> Result<()> {
        self.gate.confirm(&receiver(), ids)?;
        Ok(())
    }
}

/// Goes on until Akasha ends.
pub fn take_arrivals(outside: &Outside, places: &Places, events: &Events) {
    serve::keep_at(PART, events, || {
        let mut pump = Pump {
            places: places.clone(),
            engine: serve::engine(places)?,
            consent: Consent::open(places, Limits::default())?,
            held: 0,
        };
        while let Some(up) = outside.there() {
            let moved = pump.round(&up)?;
            let problem = (pump.held > 0).then(|| "rules_unusable".to_owned());
            let _ = events.blocking_send(News::Works(PART, problem));
            if moved > 0 {
                let _ = events.blocking_send(News::Changed);
            } else if pump.held > 0 {
                outside.pause(LOOK);
            }
        }
        Ok(())
    });
}

struct Pump {
    places: Places,
    engine: Engine,
    consent: Consent,
    /// How many of the last ones nobody could say yet whether they may be
    /// kept. They stay with Gate, which offers them first each time.
    held: usize,
}

impl Pump {
    /// Takes what is there, and returns how much of it is settled for good.
    fn round(&mut self, gate: &impl Source) -> Result<usize> {
        let offered = gate.next(AT_ONCE + self.held)?;
        // What the person excluded while this waited counts as well.
        self.engine.config = serve::sources(&self.places)?;
        let mut settled = Vec::new();
        for event in &offered {
            if self.take(gate, event)? {
                settled.push(event.id.clone());
            }
        }
        self.held = offered.len() - settled.len();
        if !settled.is_empty() {
            gate.confirm(&settled)?;
        }
        Ok(settled.len())
    }

    /// False where it has to be asked about again.
    fn take(&mut self, gate: &impl Source, event: &Event) -> Result<bool> {
        let mut arrival = arrival(event);
        if event.kind == EventKind::Outcome
            && let (Some(arrival), Some(call)) = (&mut arrival, event.body["call"].as_str())
            && self.consent.tells_of(call)?
        {
            arrival["told"] = true.into();
        }
        let arrival = arrival.filter(|arrival| !self.engine.excludes(arrival));
        let keeps = match arrival {
            Some(_) => gate.take(event)?,
            // The judge still has to hear that something it knew was changed or
            // taken back, but not the text the person wants kept nowhere.
            None => gate.take(&without_text(event))?,
        };
        if keeps == Keeps::NotKnown {
            return Ok(false);
        }
        if let Some(arrival) = arrival.filter(|_| keeps == Keeps::Yes) {
            self.engine.receive(&arrival)?;
        }
        if event.kind == EventKind::Outcome
            && let Some(call) = event.body["call"].as_str()
        {
            let happened = matches!(event.body["state"].as_str(), Some("done" | "unknown"));
            self.consent.ended(call, happened, Timestamp::now())?;
        }
        Ok(true)
    }
}

fn without_text(event: &Event) -> Event {
    let mut event = event.clone();
    if let Some(text) = event.body.get_mut("text") {
        *text = Value::from("");
    }
    event
}

#[cfg(test)]
mod tests {
    use super::super::arrival::tests::event;
    use super::*;
    use crate::consent::{Notice, Stands};
    use crate::error::Error;
    use crate::inbox::Item;
    use akasha_gate::Author;
    use serde_json::json;
    use std::cell::{Cell, RefCell};

    /// Offers what was not confirmed, as Gate does.
    struct Stand {
        /// What the person writes while it is waited for something new.
        meanwhile: RefCell<Option<Box<dyn FnOnce()>>>,
        waiting: RefCell<Vec<Event>>,
        keeps: Cell<Keeps>,
        heard: RefCell<Vec<Event>>,
        breaks: Cell<bool>,
    }

    impl Source for Stand {
        fn next(&self, limit: usize) -> Result<Vec<Event>> {
            if let Some(meanwhile) = self.meanwhile.take() {
                meanwhile();
            }
            let waiting = self.waiting.borrow();
            Ok(waiting.iter().take(limit).cloned().collect())
        }

        fn take(&self, event: &Event) -> Result<Keeps> {
            self.heard.borrow_mut().push(event.clone());
            // The direct conversation can be read whatever the rules say.
            match event.body["direct"] == true {
                true => Ok(Keeps::Yes),
                false => Ok(self.keeps.get()),
            }
        }

        fn confirm(&self, ids: &[EventId]) -> Result<()> {
            if self.breaks.take() {
                return Err(Error::Unusable("Gate".into()));
            }
            self.waiting
                .borrow_mut()
                .retain(|event| !ids.contains(&event.id));
            Ok(())
        }
    }

    struct Lab {
        _dir: tempfile::TempDir,
        places: Places,
        gate: Stand,
    }

    impl Lab {
        fn new(more: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path().join("data")).unwrap();
            let config = format!("models.secretary.kind = \"claude\"\n{more}");
            std::fs::write(places.config(), config).unwrap();
            Self {
                _dir: dir,
                places,
                gate: Stand {
                    meanwhile: RefCell::default(),
                    waiting: RefCell::default(),
                    keeps: Cell::new(Keeps::Yes),
                    heard: RefCell::default(),
                    breaks: Cell::new(false),
                },
            }
        }

        fn arrives(&self, id: &str, direct: bool, text: &str) {
            let body = json!({
                "conversation": format!("studio/C1/{id}"), "channel": "C1", "ts": id,
                "thread": id, "direct": direct, "mentions": false, "text": text,
            });
            let event = event(EventKind::Message, Author::Other, body);
            self.gate.waiting.borrow_mut().push(Event {
                id: id.into(),
                ..event
            });
        }

        /// As it is after a new start of Akasha.
        fn pump(&self) -> Pump {
            Pump {
                places: self.places.clone(),
                engine: serve::engine(&self.places).unwrap(),
                consent: Consent::open(&self.places, Limits::default()).unwrap(),
                held: 0,
            }
        }

        fn kept(&self) -> Vec<String> {
            let items = self.pump().engine.inbox.latest(None, None, 1000).unwrap();
            let text = |item: Item| {
                item.change.arrival.unwrap()["text"]
                    .as_str()
                    .map(Into::into)
            };
            items.into_iter().rev().filter_map(text).collect()
        }

        fn left(&self) -> usize {
            self.gate.waiting.borrow().len()
        }
    }

    #[test]
    fn what_arrives_is_stored_once_also_where_gate_did_not_learn_of_it() {
        let lab = Lab::new("");
        lab.arrives("1.5", false, "The proof is dry");
        lab.gate.breaks.set(true);
        assert!(lab.pump().round(&lab.gate).is_err());
        assert_eq!((lab.kept().len(), lab.left()), (1, 1));
        assert_eq!(lab.pump().round(&lab.gate).unwrap(), 1);
        assert_eq!((lab.kept().len(), lab.left()), (1, 0));
    }

    #[test]
    fn what_came_of_an_action_says_whether_a_conversation_is_told_of_it() {
        let lab = Lab::new("");
        let mut pump = lab.pump();
        let notice = Notice {
            action: "12".into(),
            conversation: "studio/C1/1.5".into(),
            direct: false,
            tool: "message.post".into(),
            targets: Vec::new(),
            stands: Stands::Untold { tries: 0 },
        };
        let now = Timestamp::now();
        pump.consent.note_told(&notice, Some("m"), now).unwrap();
        for call in ["12", "13"] {
            let body = json!({
                "call": call, "subject": "conversation:studio/C1/1.5",
                "caller": { "kind": "run" }, "tool": "message.post", "state": "done",
            });
            let event = event(EventKind::Outcome, Author::Gate, body);
            lab.gate.waiting.borrow_mut().push(Event {
                id: call.into(),
                ..event
            });
        }
        assert_eq!(pump.round(&lab.gate).unwrap(), 2);
        let items = pump.engine.inbox.latest(None, None, 10).unwrap();
        let told = |item: &Item| item.change.arrival.as_ref().unwrap().get("told").cloned();
        let told: Vec<_> = items.iter().rev().map(told).collect();
        assert_eq!(told, [Some(true.into()), None]);
    }

    #[test]
    fn what_the_person_forbade_to_read_is_confirmed_and_not_stored() {
        let lab = Lab::new("");
        lab.arrives("1.5", false, "A secret");
        lab.gate.keeps.set(Keeps::No);
        assert_eq!(lab.pump().round(&lab.gate).unwrap(), 1);
        assert_eq!((lab.kept().len(), lab.left()), (0, 0));
    }

    #[test]
    fn what_cannot_be_told_yet_stays_with_gate_and_holds_nothing_up() {
        let lab = Lab::new("");
        for n in 0..=AT_ONCE {
            lab.arrives(&format!("{n}.5"), false, "Somewhere");
        }
        lab.arrives("999.5", true, "Here");
        lab.gate.keeps.set(Keeps::NotKnown);
        let mut pump = lab.pump();
        assert_eq!(pump.round(&lab.gate).unwrap(), 0);
        assert_eq!(pump.round(&lab.gate).unwrap(), 1);
        assert_eq!(lab.kept(), ["Here"]);
        lab.gate.keeps.set(Keeps::Yes);
        pump.round(&lab.gate).unwrap();
        assert_eq!((lab.kept().len(), lab.left()), (AT_ONCE + 2, 0));
    }

    #[test]
    fn what_is_excluded_while_it_is_waited_for_is_not_kept() {
        let lab = Lab::new("");
        lab.arrives("1.5", false, "Blue paper is out");
        let config = lab.places.config();
        lab.gate.meanwhile.replace(Some(Box::new(move || {
            let mut text = std::fs::read_to_string(&config).unwrap();
            text += "[senses.exclude]\ntext = [\"Blue paper\"]\n";
            std::fs::write(&config, text).unwrap();
        })));
        assert_eq!(lab.pump().round(&lab.gate).unwrap(), 1);
        assert_eq!(lab.kept(), Vec::<String>::new());
        assert_eq!(lab.gate.heard.borrow()[0].body["text"], "");
    }

    #[test]
    fn what_the_person_wants_kept_nowhere_is_kept_by_the_judge_neither() {
        let lab = Lab::new("[senses.exclude]\ntext = [\"Blue paper\"]\n");
        lab.arrives("1.5", false, "Blue paper is out");
        lab.arrives("2.5", false, "Red paper is in");
        assert_eq!(lab.pump().round(&lab.gate).unwrap(), 2);
        assert_eq!(lab.kept(), ["Red paper is in"]);
        let heard = lab.gate.heard.borrow();
        assert_eq!(heard[0].body["text"], "");
        assert_eq!(heard[1].body["text"], "Red paper is in");
    }
}
