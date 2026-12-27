//! What the run that dreams reads of the Journal. The Journal itself stays
//! closed to every run, so this one gets a copy of its last day, which goes
//! with the run's temporary folder.

use crate::error::{Error, Result};
use crate::journal::{Entry, Journal, shown};
use crate::places::{Places, write_anew};
use crate::records::{Job, Records};
use crate::status::about;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Where the run that dreams finds its copy. No other run has it.
pub const JOURNAL: &str = "AKASHA_JOURNAL";

/// One run of the day.
#[derive(Debug, Serialize, Deserialize)]
struct Page {
    run: i64,
    created: Timestamp,
    about: String,
    entries: Vec<Entry>,
}

/// Whether the job is to dream.
pub fn is(records: &Records, job: &Job) -> Result<bool> {
    let Job::Task { task, .. } = job else {
        return Ok(false);
    };
    Ok(records.dreams()? == Some(*task))
}

/// Writes the copy: what the secretary's runs since the beginning of
/// yesterday left. A whole day was there to read however late the last dream
/// began.
///
/// The crew is left out, since it is not confined: what it read would open
/// to the secretary what its own confinement keeps closed. So are the dreams,
/// which would carry each day on into the next.
pub fn copy(
    places: &Places,
    records: &Records,
    dream: &Job,
    now: &ZonedDateTime,
    path: &Path,
) -> Result<()> {
    let since = now
        .checked_sub(1.day())
        .and_then(|day| day.start_of_day())
        .map_err(|_| Error::Malformed("the clock tells no day".into()))?;
    let journal = Journal::open(places)?;
    let mut pages = Vec::new();
    for run in records.since(since.timestamp())? {
        let left_out = matches!(run.job, Job::Errand { .. });
        if left_out || run.job.subject() == dream.subject() {
            continue;
        }
        let entries = journal.of_run(run.id, 1)?;
        if !entries.is_empty() {
            pages.push(Page {
                run: run.id,
                created: run.created,
                about: about(&run.job),
                entries,
            });
        }
    }
    write_anew(path, &serde_json::to_string(&pages)?)
}

/// What the copy says about one run, or which runs it holds.
pub fn read(copy: &Path, run: Option<i64>) -> Result<String> {
    let pages: Vec<Page> = serde_json::from_slice(&std::fs::read(copy)?)?;
    let Some(run) = run else {
        let line = |page: &Page| {
            let line = format!("{}  {}  {}", page.run, page.created, page.about);
            // A name in the list must not control the terminal.
            line.chars().filter(|c| !c.is_control()).collect::<String>()
        };
        let lines: Vec<String> = pages.iter().map(line).collect();
        return Ok(match lines.is_empty() {
            true => "Nothing ran.".into(),
            false => lines.join("\n"),
        });
    };
    let page = pages.iter().find(|page| page.run == run);
    let page = page.ok_or(Error::Unknown("run of the day"))?;
    let entries: Vec<String> = page.entries.iter().map(shown).collect();
    Ok(entries.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::Kind;
    use serde_json::json;

    fn task(task: i64) -> Job {
        Job::Task {
            task,
            hold: "h".into(),
            items: Vec::new(),
        }
    }

    /// A Journal in which each of the jobs said its text at its time.
    fn day(jobs: &[(&str, Job, &str)]) -> (tempfile::TempDir, Places, Records) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let records = Records::open(&places).unwrap();
        records.dream_in(1).unwrap();
        let journal = Journal::open(&places).unwrap();
        for (at, job, text) in jobs {
            let at: ZonedDateTime = at.parse().unwrap();
            let run = records.create(job, at.timestamp()).unwrap();
            journal
                .add(run, Kind::Message, &json!({ "text": text }))
                .unwrap();
        }
        (dir, places, records)
    }

    fn copied(places: &Places, records: &Records, now: &str) -> std::path::PathBuf {
        let path = places.root().join("copy.json");
        copy(places, records, &task(1), &now.parse().unwrap(), &path).unwrap();
        path
    }

    #[test]
    fn a_dream_finds_what_the_secretary_did_since_the_beginning_of_yesterday() {
        let talk = Job::Conversation {
            conversation: "studio/D1/0.5".into(),
            items: vec![1],
            person: true,
            reports: Vec::new(),
        };
        let (_dir, places, records) = day(&[
            ("2026-12-25T23:59:00+09:00[Asia/Tokyo]", task(2), "Too old"),
            (
                "2026-12-26T00:01:00+09:00[Asia/Tokyo]",
                talk,
                "Not that one",
            ),
            ("2026-12-27T01:00:00+09:00[Asia/Tokyo]", task(3), "Dried"),
        ]);
        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        let listed = read(&path, None).unwrap();
        let lines: Vec<&str> = listed.lines().collect();
        assert_eq!(lines.len(), 2, "{listed}");
        assert!(lines[0].starts_with("2  ") && lines[0].ends_with("conversation studio/D1/0.5"));
        assert!(lines[1].starts_with("3  ") && lines[1].ends_with("task 3"));
        assert!(read(&path, Some(2)).unwrap().contains("Not that one"));
        assert!(matches!(read(&path, Some(1)), Err(Error::Unknown(_))));
    }

    /// What the crew read lies outside of what the secretary may.
    #[test]
    fn a_dream_finds_neither_what_the_crew_did_nor_an_earlier_dream() {
        let errand = Job::Errand { errand: 1, task: 2 };
        let (_dir, places, records) = day(&[
            ("2026-12-26T10:00:00+09:00[Asia/Tokyo]", errand, "PRIVATE"),
            ("2026-12-26T03:00:00+09:00[Asia/Tokyo]", task(1), "DREAMT"),
        ]);
        let path = copied(&places, &records, "2026-12-27T03:00:00+09:00[Asia/Tokyo]");
        assert_eq!(read(&path, None).unwrap(), "Nothing ran.");
        assert!(read(&path, Some(1)).is_err());
        let copy = std::fs::read_to_string(&path).unwrap();
        assert!(!copy.contains("PRIVATE") && !copy.contains("DREAMT"));
    }

    #[test]
    fn only_the_task_akasha_added_to_dream_is_a_dream() {
        let (_dir, _places, records) = day(&[]);
        assert!(is(&records, &task(1)).unwrap());
        assert!(!is(&records, &task(2)).unwrap());
        let errand = Job::Errand { errand: 1, task: 1 };
        assert!(!is(&records, &errand).unwrap());
    }
}
