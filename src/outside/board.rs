//! Reads the board the items of tasks live on, so that what others put there
//! comes up here.

use super::{LONGEST, Outside, Up};
use crate::error::Result;
use crate::places::Places;
use crate::serve::{self, Event, Events};
use crate::tasks::{
    Board, Calls, GithubProject, Place, TaskError, Tasks, Tracker, Trouble, answered,
};
use akasha_gate::{GateError, Request, State};
use jiff::Timestamp;
use serde_json::{Map, Value};
use std::collections::HashMap;

/// The part of `akasha serve` its problems are told of under.
pub const BOARD: &str = "board";

/// The board as it was read last. What its items are called is kept nowhere
/// else on this computer.
#[derive(Clone, Default)]
pub(super) struct Read {
    board: Option<Board>,
    titles: HashMap<i64, String>,
}

impl Outside {
    /// Has the board of the settings in force be read, or none any more.
    pub fn set_board(&self, board: Option<&Board>) {
        let mut stand = self.stand();
        if stand.read.board.as_ref() != board {
            stand.read = Read {
                board: board.cloned(),
                titles: HashMap::new(),
            };
            self.0.1.notify_all();
        }
    }

    pub fn board(&self) -> Option<Board> {
        self.stand().read.board.clone()
    }

    pub fn place(&self) -> Option<Place> {
        self.stand().read.board.as_ref().map(Board::place)
    }

    /// What the items of open tasks are called, as far as they were read.
    pub fn titles(&self) -> HashMap<i64, String> {
        self.stand().read.titles.clone()
    }

    /// Notes what was read, unless another board is set by now.
    pub(crate) fn note_read(&self, board: &Board, titles: HashMap<i64, String>) {
        let mut stand = self.stand();
        if stand.read.board.as_ref() == Some(board) {
            stand.read.titles = titles;
        }
    }

    /// Waits for a board to be set, or returns nothing once Akasha is about to
    /// end.
    fn board_there(&self) -> Option<Board> {
        let missing = |stand: &mut super::Stand| stand.read.board.is_none() && !stand.over;
        let stand = self.0.1.wait_while(self.stand(), missing);
        let stand = stand.unwrap_or_else(std::sync::PoisonError::into_inner);
        stand.read.board.clone().filter(|_| !stand.over)
    }

    /// Waits until the board is to be read again, or another one is set.
    fn rest(&self, board: &Board) {
        let is_same =
            |stand: &mut super::Stand| !stand.over && stand.read.board.as_ref() == Some(board);
        let _ = self
            .0
            .1
            .wait_timeout_while(self.stand(), board.every, is_same);
    }
}

/// Goes on until Akasha ends.
pub fn follow_board(outside: &Outside, places: &Places, events: &Events) {
    follow(outside, places, events, |board| {
        let up = outside.there()?;
        let calls = Reading {
            up,
            account: board.account.clone(),
        };
        Some(GithubProject::new(board.project(), Box::new(calls)))
    });
}

fn follow<T: Tracker>(
    outside: &Outside,
    places: &Places,
    events: &Events,
    reach: impl Fn(&Board) -> Option<T>,
) {
    let tell = |event| {
        let _ = events.blocking_send(event);
    };
    serve::keep_at(BOARD, events, || {
        let mut tasks = Tasks::open(&places.tasks())?;
        while let Some(board) = outside.board_there() {
            let Some(tracker) = reach(&board) else {
                return Ok(());
            };
            tasks.show_items_at(Some(board.place()));
            let began = Timestamp::now();
            let problem = match tracker.list_open() {
                Ok(items) if outside.board().as_ref() == Some(&board) => {
                    let followed = tasks.follow(&items, began, Timestamp::now())?;
                    outside.note_read(&board, followed.titles);
                    if followed.is_changed {
                        tell(Event::Changed);
                    }
                    None
                }
                // It is set no more, and nothing may come up from it.
                Ok(_) => continue,
                Err(error) => Some(error.code().to_owned()),
            };
            tell(Event::Works(BOARD, problem));
            outside.rest(&board);
            if outside.board().is_none() {
                tell(Event::Works(BOARD, None));
            }
        }
        Ok(())
    });
}

/// The tools of the account, called as Akasha itself, which only reads. What
/// changes something is asked for by a run, with its reasons.
struct Reading {
    up: Up,
    account: String,
}

impl Calls for Reading {
    fn call(
        &self,
        tool: &str,
        arguments: Map<String, Value>,
        key: Option<&str>,
    ) -> Result<Value, TaskError> {
        if key.is_some() {
            return Err(TaskError::tracker(Trouble::Unreachable));
        }
        let request = Request {
            account: self.account.clone(),
            tool: tool.into(),
            arguments: arguments.into(),
            ..Request::default()
        };
        let asker = self.up.gate.akasha();
        came(self.up.wait(self.up.gate.call(&asker, request, LONGEST)))
    }
}

fn came(state: Result<State, GateError>) -> Result<Value, TaskError> {
    let trouble = match state {
        Ok(State::Done {
            result,
            withheld: false,
        }) => return answered(&result),
        Ok(State::Waiting) => Trouble::Waiting,
        Ok(State::Stopped { .. } | State::Done { .. }) => Trouble::Refused,
        Err(GateError::MissingPermission(_)) => Trouble::NotAllowed,
        Ok(_) | Err(_) => Trouble::Failed,
    };
    Err(TaskError::tracker(trouble))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::tasks::{Comment, Edit, Item, Moment, Stage};
    use serde_json::json;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::sync::mpsc;

    /// A board somebody else writes on. It is read only.
    #[derive(Clone, Default)]
    struct Wall(Arc<Mutex<(Vec<Item>, bool)>>);

    impl Wall {
        fn put(&self, id: &str, title: &str) {
            self.0.lock().unwrap().0.push(Item {
                id: id.into(),
                url: Some(format!("https://github.example/{id}")),
                title: title.into(),
                body: None,
                stage: Stage::NotStarted,
                takes_words: true,
                comments: Vec::<Comment>::new(),
                comments_more: false,
            });
        }
    }

    impl Tracker for Wall {
        fn list_open(&self) -> Result<Vec<Item>, TaskError> {
            let wall = self.0.lock().unwrap();
            match wall.1 {
                true => Err(TaskError::tracker(Trouble::Failed)),
                false => Ok(wall.0.clone()),
            }
        }

        fn read(&self, _: &str, _: bool) -> Result<Item, TaskError> {
            unreachable!()
        }

        fn create(&self, _: &str, _: &str, _: &str) -> Result<Item, TaskError> {
            unreachable!()
        }

        fn once_there(&self, _: Edit) -> Edit {
            unreachable!()
        }

        fn change(&self, _: &str, _: &Edit, _: &str) -> Result<(), TaskError> {
            unreachable!()
        }

        fn comment(&self, _: &str, _: &str, _: &str) -> Result<(), TaskError> {
            unreachable!()
        }
    }

    struct Lab {
        _dir: tempfile::TempDir,
        places: Places,
        outside: Outside,
        wall: Wall,
        told: mpsc::Receiver<Event>,
    }

    fn board(every: &str) -> Board {
        let config = format!(
            "models.secretary.kind = \"claude\"\ntasks.tracker = {{ kind = \"github-project\", account = \"github\", board = \"Studio\", every = \"{every}\" }}"
        );
        let config = Config::parse(&config).unwrap();
        config.tasks.board().unwrap().clone()
    }

    impl Lab {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path().join("data")).unwrap();
            let (outside, wall) = (Outside::default(), Wall::default());
            let (events, told) = mpsc::channel(64);
            {
                let (places, outside, wall) = (places.clone(), outside.clone(), wall.clone());
                std::thread::spawn(move || {
                    follow(&outside, &places, &events, |_| Some(wall.clone()));
                });
            }
            Self {
                _dir: dir,
                places,
                outside,
                wall,
                told,
            }
        }

        fn tasks(&self) -> Vec<Value> {
            let mut tasks = Tasks::open(&self.places.tasks()).unwrap();
            tasks.show_items_at(self.outside.place());
            let answer = tasks.handle("due", Map::new(), Moment::current).unwrap();
            answer["due"].as_array().unwrap().clone()
        }

        /// Returns once this is told of the board.
        fn until(&mut self, problem: Option<&str>) {
            while let Some(event) = self.told.blocking_recv() {
                if matches!(&event, Event::Works(BOARD, told) if told.as_deref() == problem) {
                    return;
                }
            }
            panic!("it ended");
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            self.outside.stop();
        }
    }

    #[test]
    fn what_somebody_puts_on_the_board_comes_up_within_the_interval() {
        let mut lab = Lab::new();
        lab.wall.put("a", "Dry the proofs");
        lab.outside.set_board(Some(&board("1s")));
        lab.until(None);
        assert_eq!(lab.tasks().len(), 1);
        let titles = lab.outside.titles();
        assert_eq!(titles.values().collect::<Vec<_>>(), ["Dry the proofs"]);

        lab.wall.put("b", "Order paper");
        let since = Instant::now();
        while lab.tasks().len() < 2 {
            assert!(
                since.elapsed() < Duration::from_secs(10),
                "it never came up"
            );
            lab.told.blocking_recv();
        }
    }

    #[test]
    fn a_board_that_cannot_be_read_is_told_of_and_ends_nothing() {
        let mut lab = Lab::new();
        lab.wall.put("a", "Dry the proofs");
        lab.outside.set_board(Some(&board("1s")));
        lab.until(None);
        lab.wall.0.lock().unwrap().1 = true;
        lab.until(Some("tracker_failed"));
        assert_eq!(lab.tasks().len(), 1);
        assert_eq!(lab.outside.titles().len(), 1);
        lab.wall.0.lock().unwrap().1 = false;
        lab.until(None);
    }

    #[test]
    fn once_the_board_is_set_no_more_its_tasks_and_titles_are_gone_from_view() {
        let mut lab = Lab::new();
        lab.wall.put("a", "Dry the proofs");
        lab.outside.set_board(Some(&board("1h")));
        lab.until(None);
        lab.outside.set_board(None);
        lab.until(None);
        assert!(lab.outside.titles().is_empty());
        assert!(lab.tasks().is_empty());
        lab.outside.set_board(Some(&board("1h")));
        lab.until(None);
        assert_eq!(lab.tasks().len(), 1);
    }

    #[test]
    fn an_account_that_may_not_use_boards_is_told_from_one_that_fails() {
        let lacks = came(Err(GateError::MissingPermission("project".into())));
        assert_eq!(lacks.unwrap_err().code(), "missing_permission");
        let failed = came(Err(GateError::UnknownAction));
        assert_eq!(failed.unwrap_err().code(), "tracker_failed");
    }

    #[test]
    fn what_reads_the_board_changes_nothing_there() {
        let lab = super::super::tests::Lab::set_up();
        lab.start();
        let reading = Reading {
            up: lab.outside.there().unwrap(),
            account: "github".into(),
        };
        let given = json!({}).as_object().unwrap().clone();
        let refused = reading.call("issue_write", given.clone(), Some("k"));
        assert_eq!(refused.unwrap_err().code(), "tracker_unreachable");
        // There is no such account.
        let failed = reading.call("projects_list", given, None);
        assert_eq!(failed.unwrap_err().code(), "tracker_failed");
        lab.outside.stop();
    }
}
