//! The way of a run to Gate: a token that the proxy of the run adds to what the
//! secretary calls. It is handed over in a file the secretary cannot read, and
//! that is gone before the secretary is given anything to do.

use super::{ASKS, Outside, STARTING, connected};
use crate::error::Result;
use crate::places::{Places, make_private, write_anew};
use crate::records::{Job, Records};
use akasha_gate::{GateError, Subject};
use std::path::PathBuf;

/// What the secretary finds Gate's tools under.
pub const SERVER: &str = "gate";

fn handed_over(places: &Places, run: i64) -> PathBuf {
    places.run(run).join("way")
}

/// Takes the token that was handed over to the run, if it got one.
pub fn take_way(places: &Places, run: i64) -> Option<String> {
    let path = handed_over(places, run);
    let token = std::fs::read_to_string(&path).ok();
    let gone = std::fs::remove_file(path);
    // One that stays could be read by whoever comes next.
    token.filter(|_| gone.is_ok())
}

/// What the run is about, as Gate is told. The crew is the person's own agent
/// and has no way from here.
fn subject(run: i64, job: &Job) -> Option<Subject> {
    match job {
        Job::Task { task, .. } => Some(Subject::Task(task.to_string())),
        Job::Conversation { conversation, .. } => Some(Subject::Conversation(conversation.clone())),
        // No number of a task, so that what comes of it is never taken for the
        // task's.
        Job::Items { .. } => Some(Subject::Task(format!("reading-{run}"))),
        Job::Errand { .. } => None,
    }
}

impl Outside {
    /// Lets the run in at Gate, which has to be before it begins. One that
    /// starts while Gate does not run, or for a conversation of an account that
    /// is gone, does without.
    pub fn open_way(&self, places: &Places, records: &Records, run: i64, job: &Job) -> Result<()> {
        let (Some(up), Some(subject)) = (self.up(), subject(run, job)) else {
            return Ok(());
        };
        let (gate, token) = match up.gate.open_run(subject) {
            Err(GateError::Malformed(_)) => return Ok(()),
            opened => opened?,
        };
        records.note_way(run, gate.as_str())?;
        make_private(&places.run(run))?;
        write_anew(&handed_over(places, run), token.expose())
    }

    /// Ends the ways of the runs that are over, however they ended. While Gate
    /// does not run they are of no use, and end once it does.
    pub fn close_ways(&self, records: &Records) -> Result<()> {
        let Some(up) = self.up() else {
            return Ok(());
        };
        for (run, gate) in records.ways_left()? {
            match up.gate.close_run(&gate.into()) {
                // It is that of an earlier Gate.
                Ok(_) | Err(GateError::UnknownRun) => records.close_way(run)?,
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    /// The accounts Gate has, by identity and name. Nothing while it does not
    /// run.
    pub fn names(&self) -> Option<Vec<(String, String)>> {
        let accounts = connected(&self.up()?.gate).into_iter();
        let names = accounts.map(|one| (one.id.as_str().to_owned(), one.name));
        Some(names.collect())
    }

    /// Whether Gate will be there in a moment, by what was last told of it.
    pub fn is_starting(&self, places: &Places, problem: Option<&str>) -> bool {
        self.up().is_none()
            && places.component("gate").is_dir()
            && problem.is_none_or(|problem| [STARTING, ASKS].contains(&problem))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outside::tests::Lab;
    use crate::records::{Ended, Outcome};
    use axum::body::Body;
    use axum::http::{self, StatusCode};
    use jiff::Timestamp;
    use std::os::unix::fs::PermissionsExt;
    use tower::ServiceExt;

    fn task(task: i64) -> Job {
        Job::Task {
            task,
            hold: format!("{task}.1"),
            items: Vec::new(),
        }
    }

    fn begun(lab: &Lab, records: &Records, job: &Job) -> i64 {
        let run = records.create(job, Timestamp::now()).unwrap();
        lab.outside
            .open_way(&lab.places, records, run, job)
            .unwrap();
        run
    }

    fn is_let_in(lab: &Lab, token: &str) -> bool {
        let up = lab.outside.up().unwrap();
        let asked = http::Request::post("/mcp")
            .header("host", "127.0.0.1:1")
            .header("authorization", format!("Bearer {token}"))
            .body(Body::empty())
            .unwrap();
        let answer = up.wait(up.paths.clone().oneshot(asked)).unwrap();
        answer.status() != StatusCode::UNAUTHORIZED
    }

    #[test]
    fn a_run_is_let_in_until_it_ended_however_it_did() {
        let mut lab = Lab::set_up();
        lab.start();
        lab.until(None);
        let records = Records::open(&lab.places).unwrap();
        for outcome in [Outcome::Finished, Outcome::Failed, Outcome::Died] {
            let run = begun(&lab, &records, &task(12));
            let token = take_way(&lab.places, run).unwrap();
            lab.outside.close_ways(&records).unwrap();
            assert!(is_let_in(&lab, &token));
            let ended = Ended::with(outcome);
            records.end(run, &ended, Timestamp::now()).unwrap();
            lab.outside.close_ways(&records).unwrap();
            assert!(!is_let_in(&lab, &token), "{outcome:?}");
        }
        lab.outside.stop();
    }

    #[test]
    fn a_run_that_ends_while_gate_is_away_is_not_let_in_by_the_next_gate() {
        let mut lab = Lab::set_up();
        let kept = lab.start();
        lab.until(None);
        let records = Records::open(&lab.places).unwrap();
        let ends = begun(&lab, &records, &task(1));
        let goes_on = begun(&lab, &records, &task(2));
        let tokens = [ends, goes_on].map(|run| take_way(&lab.places, run).unwrap());
        lab.outside.stop();
        kept.join().unwrap();
        let died = Ended::with(Outcome::Died);
        records.end(ends, &died, Timestamp::now()).unwrap();
        lab.outside.close_ways(&records).unwrap();

        lab.outside = Outside::default();
        lab.start();
        lab.until(None);
        lab.outside.close_ways(&records).unwrap();
        assert!(!is_let_in(&lab, &tokens[0]));
        assert!(is_let_in(&lab, &tokens[1]));
        lab.outside.stop();
    }

    #[test]
    fn the_token_lies_where_only_the_run_finds_it_and_only_once() {
        let mut lab = Lab::set_up();
        lab.start();
        lab.until(None);
        let records = Records::open(&lab.places).unwrap();
        let run = begun(&lab, &records, &task(12));
        let path = handed_over(&lab.places, run);
        let mode = std::fs::metadata(path.parent().unwrap()).unwrap();
        assert_eq!(mode.permissions().mode() & 0o077, 0);
        assert!(take_way(&lab.places, run).is_some());
        assert!(!path.exists() && take_way(&lab.places, run).is_none());
        lab.outside.stop();
    }

    #[test]
    fn whoever_has_no_business_at_gate_starts_without_a_way() {
        let mut lab = Lab::set_up();
        let records = Records::open(&lab.places).unwrap();
        let early = begun(&lab, &records, &task(1));
        lab.start();
        lab.until(None);
        let gone = Job::Conversation {
            conversation: "studio/C1/1.5".into(),
            items: Vec::new(),
            person: true,
            reports: Vec::new(),
        };
        let errand = Job::Errand { errand: 1, task: 1 };
        let others = [gone, errand].map(|job| begun(&lab, &records, &job));
        for run in [early, others[0], others[1]] {
            assert!(take_way(&lab.places, run).is_none());
            assert!(!records.has_way(run).unwrap());
        }
        let reading = Job::Items {
            items: Vec::new(),
            sources: Vec::new(),
        };
        let reading = begun(&lab, &records, &reading);
        assert!(records.has_way(reading).unwrap());
        lab.outside.stop();
    }

    #[test]
    fn gate_is_waited_for_only_while_it_starts() {
        let mut lab = Lab::set_up();
        let starts = |lab: &Lab, problem| lab.outside.is_starting(&lab.places, problem);
        assert!(starts(&lab, None) && starts(&lab, Some(STARTING)));
        assert!(starts(&lab, Some(ASKS)));
        assert!(!starts(&lab, Some("master_key")));
        lab.start();
        lab.until(None);
        assert!(!starts(&lab, None));
        lab.outside.stop();
        std::fs::remove_dir_all(lab.places.component("gate")).unwrap();
        assert!(!starts(&lab, None));
    }
}
