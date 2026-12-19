//! Shows the person what runs, what waits and why nothing happens.

use crate::config::Config;
use crate::error::Result;
use crate::places::Places;
use crate::plan::{Waiting, Why};
use crate::records::{Job, Records, Run};
use crate::reflex::Report;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write;

const LATEST: u32 = 10;

#[derive(Serialize)]
pub struct Status {
    /// When Reflex was started, or null when it does not run.
    reflex: Option<Timestamp>,
    /// Whether Senses watches beside it.
    watching: bool,
    problems: BTreeMap<String, String>,
    today: Today,
    running: Vec<Shown>,
    waiting: Vec<Waiting>,
    latest: Vec<Shown>,
}

#[derive(Serialize)]
struct Today {
    runs: u32,
    limit: u32,
}

#[derive(Serialize)]
struct Shown {
    run: i64,
    #[serde(flatten)]
    job: Job,
    started: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended: Option<Timestamp>,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    result: Option<crate::records::Ended>,
}

impl From<Run> for Shown {
    fn from(run: Run) -> Self {
        let (ended, result) = run.ended.unzip();
        Self {
            run: run.id,
            job: run.job,
            started: run.created,
            ended,
            result,
        }
    }
}

pub fn status(places: &Places) -> Result<Status> {
    let config = Config::read(&places.config())?;
    let records = Records::open(places)?;
    let report = std::fs::read(places.report()).ok();
    let report: Option<Report> = report.and_then(|text| serde_json::from_slice(&text).ok());
    // What an ended Reflex said last is not true any more.
    let report = report.filter(|report| report.process.runs());
    let midnight = ZonedDateTime::now()
        .start_of_day()
        .map_or(Timestamp::MIN, |day| day.timestamp());
    let (ended, running): (Vec<Run>, Vec<Run>) = records
        .latest(LATEST)?
        .into_iter()
        .partition(|run| run.ended.is_some());
    let running = running
        .into_iter()
        .filter(|run| run.process.is_none_or(|p| p.runs()));
    Ok(Status {
        reflex: report.as_ref().map(|report| report.since),
        watching: report.as_ref().is_some_and(|report| report.watching),
        today: Today {
            runs: records.created_since(midnight)?,
            limit: config.runs.per_day,
        },
        running: running.map(Shown::from).collect(),
        latest: ended.into_iter().map(Shown::from).collect(),
        problems: report
            .as_ref()
            .map(|r| r.problems.clone())
            .unwrap_or_default(),
        waiting: report.map(|report| report.waiting).unwrap_or_default(),
    })
}

impl Status {
    pub fn text(&self) -> String {
        self.text_in(&TimeZone::system())
    }

    fn text_in(&self, zone: &TimeZone) -> String {
        let time = |at: Timestamp| {
            at.to_zoned_datetime(zone.clone())
                .strftime("%b %d %H:%M")
                .to_string()
        };
        let mut text = String::new();
        let mut line = |words: String| writeln!(text, "{words}").expect("into a string");
        match self.reflex {
            None => line(
                "Reflex does not run, so nothing starts. Start it with `akasha reflex`.".into(),
            ),
            Some(since) => line(format!("Reflex runs since {}.", time(since))),
        }
        if self.reflex.is_some() && !self.watching {
            line("Senses does not watch, so changes are not noticed.".into());
        }
        for (what, code) in &self.problems {
            line(format!("Problem with {what}: {code}"));
        }
        line(format!(
            "{} of {} runs today.",
            self.today.runs, self.today.limit
        ));
        for run in &self.running {
            line(format!(
                "Running since {}: {}",
                time(run.started),
                about(&run.job)
            ));
        }
        for waiting in &self.waiting {
            let what = match waiting.task {
                Some(task) => format!("task {task}"),
                None => format!("changes from {}", waiting.sources.join(", ")),
            };
            let until = waiting.until.map(|at| format!(", until {}", time(at)));
            line(format!(
                "Waiting: {what}, {}{}",
                explain(waiting.why),
                until.unwrap_or_default()
            ));
        }
        if self.reflex.is_some() && self.running.is_empty() && self.waiting.is_empty() {
            line("Nothing waits.".into());
        }
        for run in &self.latest {
            let Some(result) = &run.result else { continue };
            let mut words = format!(
                "Run {} at {}: {}, {}",
                run.run,
                time(run.started),
                about(&run.job),
                result.outcome.name().replace('_', " ")
            );
            if let Some(error) = &result.error {
                write!(words, " ({error})").expect("into a string");
            }
            if result.refused > 0 {
                write!(
                    words,
                    "; {} refused, see `allow` in config.json",
                    result.refused
                )
                .expect("into a string");
            }
            if !result.hosts.is_empty() {
                write!(words, "; not let through to {}", result.hosts.join(", "))
                    .expect("into a string");
            }
            line(words);
        }
        text.truncate(text.trim_end().len());
        text
    }
}

fn about(job: &Job) -> String {
    match job {
        Job::Changes { sources, .. } => format!("changes from {}", sources.join(", ")),
        Job::Task { task, .. } => format!("task {task}"),
    }
}

fn explain(why: Why) -> &'static str {
    match why {
        Why::Gathering => "gathered with what else may come",
        Why::Running => "after the run that handles changes now",
        Why::ParallelLimit => "as many tasks as allowed are in work",
        Why::DailyLimit => "the limit of runs for today is reached",
        Why::RetryLater => "the last run moved nothing",
        Why::GivenUp => "no run handled them, and only a new change starts another",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::Process;
    use crate::records::{Ended, Outcome};

    fn places() -> (tempfile::TempDir, Places) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let config = r#"{"version":1,"agent":{"kind":"claude"},"runs":{"per_day":5}}"#;
        std::fs::write(places.config(), config).unwrap();
        (dir, places)
    }

    fn report(places: &Places, process: Process) {
        let report = Report {
            process,
            since: Timestamp::UNIX_EPOCH,
            watching: true,
            problems: BTreeMap::new(),
            waiting: vec![Waiting {
                task: Some(7),
                sources: Vec::new(),
                why: Why::DailyLimit,
                until: Some(Timestamp::UNIX_EPOCH),
            }],
        };
        std::fs::write(places.report(), serde_json::to_vec(&report).unwrap()).unwrap();
    }

    #[test]
    fn an_ended_reflex_is_not_believed() {
        let (_dir, places) = places();
        let mut process = Process::current().unwrap();
        process.started += 1;
        report(&places, process);
        let status = status(&places).unwrap();
        assert!(status.reflex.is_none() && status.waiting.is_empty());
        assert!(status.text().contains("nothing starts"));
    }

    #[test]
    fn the_person_sees_what_waits_and_why() {
        let (_dir, places) = places();
        report(&places, Process::current().unwrap());
        let records = Records::open(&places).unwrap();
        let hold = "3.1".to_owned();
        let id = records
            .create(&Job::Task { task: 3, hold }, Timestamp::UNIX_EPOCH)
            .unwrap();
        let mut ended = Ended::with(Outcome::TimedOut);
        ended.refused = 2;
        records.end(id, &ended, Timestamp::UNIX_EPOCH).unwrap();
        let status = status(&places).unwrap();
        assert_eq!(
            status.text_in(&TimeZone::UTC),
            "Reflex runs since Jan 01 00:00.\n\
             0 of 5 runs today.\n\
             Waiting: task 7, the limit of runs for today is reached, until Jan 01 00:00\n\
             Run 1 at Jan 01 00:00: task 3, timed out; 2 refused, see `allow` in config.json"
        );
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["waiting"][0]["why"], "daily_limit");
        assert_eq!(json["latest"][0]["outcome"], "timed_out");
        assert_eq!(json["latest"][0]["for"], "task");
    }
}
