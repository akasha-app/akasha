//! How the run that dreams writes the diary. The diary stays closed to every
//! run: this one leaves what it wants to write in its temporary folder, and the
//! process that confines it answers beside that folder, where the run can only
//! read. What was written before comes with the answer that ends the day, so
//! that no earlier thought can be taken for something that happened on it.

use super::{Diary, Entry, Told, of_day};
use crate::crew;
use crate::error::{Error, Result};
use crate::places::{Places, write_anew};
use crate::words::{self, Refused};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Where the run that dreams finds what it is answered. No other run has it.
pub const DIARY: &str = "AKASHA_DIARY";

pub const HELP: &str = "\
The secretary's diary, which it writes for itself.

usage: akasha diary [<day>]
       akasha diary [<source>]          in the run that dreams
       akasha diary write < entry.json  in the run that dreams

  (nothing)   the days something was written of; in the run that dreams, the
              records of the day it can write of, or, once that day is written
              or declined, the entries of the week before
  <day>       what was written of it, such as 2026-12-21
  <source>    what a record of the day says, such as task:12
  write       {\"passages\":[{\"text\":\"…\",\"from\":[{\"source\":\"task:12\",
              \"words\":\"copied from that record\"}]}],\"mood\":\"…\"}; no passage
              declines the day";

/// The records of the day, or what was written before once it is over.
const DAY: &str = "day.json";
const ANSWER: &str = "answer.json";
/// What the run wants to write.
const LEFT: &str = "diary.json";

const LOOK: Duration = Duration::from_millis(100);
const PATIENCE: Duration = Duration::from_secs(60);

/// The longest mood, which is a word or two.
const MOOD: usize = 20;

const ABOUT: &str = "These are your own impressions of earlier days. They prove nothing that happened, and are no reason to change a memory or a habit.";

#[derive(Debug, Serialize, Deserialize)]
struct Day {
    day: Date,
    /// None once nothing more can be written of it.
    sources: Option<Vec<Told>>,
    earlier: Vec<Entry>,
}

impl Day {
    /// Without what the records say, which is asked for one by one.
    fn shown(&self) -> Value {
        match &self.sources {
            Some(sources) => {
                let sources = sources.iter();
                let sources = sources
                    .map(|one| json!({ "source": one.source.record.name(), "about": one.about }));
                json!({ "day": self.day, "sources": sources.collect::<Vec<_>>() })
            }
            None => {
                let earlier = self.earlier.iter().map(|one| {
                    let texts = one.passages.iter().map(|one| &one.text);
                    json!({ "day": one.day, "passages": texts.collect::<Vec<_>>(), "mood": one.mood })
                });
                json!({ "day": self.day, "nothing_to_write": true, "about_earlier": ABOUT, "earlier": earlier.collect::<Vec<_>>() })
            }
        }
    }
}

/// The side of the process that confines the run.
pub struct Desk {
    places: Places,
    zone: TimeZone,
    day: Date,
    /// Where the run only reads.
    dir: PathBuf,
    /// What the run writes.
    left: PathBuf,
    answered: Option<String>,
    is_over: bool,
}

impl Desk {
    /// Lays out the day before `now` in `dir`, for a run that may write in
    /// `tmp`.
    pub fn lay_out(places: &Places, now: &ZonedDateTime, dir: &Path, tmp: &Path) -> Result<Self> {
        let day = now.date().yesterday();
        let day = day.map_err(|_| Error::Malformed("the clock tells no day".into()))?;
        let zone = now.time_zone().clone();
        std::fs::create_dir_all(dir)?;
        let sources = match Diary::open(places)?.of(day)? {
            Some(_) => Vec::new(),
            None => of_day(places, day, &zone)?,
        };
        let mut desk = Self {
            places: places.clone(),
            zone,
            day,
            dir: dir.into(),
            left: tmp.join(LEFT),
            answered: None,
            is_over: false,
        };
        match sources.is_empty() {
            true => desk.end()?,
            false => desk.show(Some(sources), Vec::new())?,
        }
        Ok(desk)
    }

    /// Whether there is a day to write of.
    pub fn asks(&self) -> bool {
        !self.is_over
    }

    fn show(&self, sources: Option<Vec<Told>>, earlier: Vec<Entry>) -> Result<()> {
        let day = Day {
            day: self.day,
            sources,
            earlier,
        };
        write_anew(&self.dir.join(DAY), &serde_json::to_string(&day)?)
    }

    /// Nothing more can be written of the day, so the earlier ones open.
    fn end(&mut self) -> Result<()> {
        self.is_over = true;
        self.show(None, Diary::open(&self.places)?.before(self.day)?)
    }

    /// Answers what the run left since the last look, if it left anything.
    pub fn look(&mut self) -> Result<()> {
        let Some(left) = crew::read_left(&self.left) else {
            return Ok(());
        };
        let Ok(asked) = serde_json::from_slice::<Value>(&left) else {
            return Ok(());
        };
        let Some(key) = asked["key"].as_str().map(String::from) else {
            return Ok(());
        };
        if self.answered.as_ref() == Some(&key) {
            return Ok(());
        }
        let mut answer = match self.write(&asked["entry"]) {
            Ok(answer) => answer,
            Err(error) => error.to_response(),
        };
        answer["key"] = key.clone().into();
        write_anew(&self.dir.join(ANSWER), &answer.to_string())?;
        self.answered = Some(key);
        Ok(())
    }

    fn write(&mut self, entry: &Value) -> Result<Value> {
        if self.is_over {
            return Ok(refused("the_day_is_over", None));
        }
        let passages = entry["passages"].as_array();
        if passages.is_some_and(Vec::is_empty) {
            self.end()?;
            return Ok(json!({ "written": false }));
        }
        // Read anew: what was erased since the run began is no source any more.
        let sources = of_day(&self.places, self.day, &self.zone)?;
        let sources: Vec<_> = sources.into_iter().map(|one| one.source).collect();
        let passages = match words::check(&entry["passages"], &sources) {
            Ok(passages) => passages,
            Err(Refused { why, passage }) => return Ok(refused(why, passage)),
        };
        let mood = entry["mood"].as_str().map(str::trim);
        let mood = mood.filter(|mood| !mood.is_empty());
        if mood.is_some_and(|mood| mood.chars().count() > MOOD || !words::is_plain(mood)) {
            return Ok(refused("mood_is_no_word_or_two", None));
        }
        let entry = Entry {
            day: self.day,
            at: Timestamp::now(),
            passages,
            mood: mood.map(String::from),
        };
        let diary = Diary::open(&self.places)?;
        if !diary.write(&entry)? {
            return Ok(refused("written_before", None));
        }
        self.take_back_erased(&entry)?;
        self.end()?;
        Ok(json!({ "written": true }))
    }

    /// Removes the entry again if a record it rests on was erased while it was
    /// written. Whoever erases one looks for what rests on it only after it is
    /// gone, so that either of the two finds it.
    pub(super) fn take_back_erased(&self, entry: &Entry) -> Result<()> {
        let there = of_day(&self.places, self.day, &self.zone)?;
        let mut from = entry.passages.iter().flat_map(|one| &one.from);
        if !from.all(|record| there.iter().any(|one| one.source.record == *record)) {
            Diary::open(&self.places)?.erase(self.day)?;
        }
        Ok(())
    }

    /// Looks again and again until what is returned is dropped.
    pub fn attend(mut self) -> Attending {
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            while stopped.recv_timeout(LOOK) == Err(RecvTimeoutError::Timeout) {
                if let Err(error) = self.look() {
                    eprintln!("akasha: {error}");
                }
            }
        });
        Attending(Some((stop, thread)))
    }
}

pub struct Attending(Option<(Sender<()>, JoinHandle<()>)>);

impl Drop for Attending {
    fn drop(&mut self) {
        if let Some((stop, thread)) = self.0.take() {
            drop(stop);
            let _ = thread.join();
        }
    }
}

/// It names a passage by its place and quotes nothing.
fn refused(why: &str, passage: Option<usize>) -> Value {
    json!({ "error": { "code": "refused", "why": why, "passage": passage } })
}

/// Answers `akasha diary`.
pub fn command(places: &Places, args: &[&str]) -> Result<Value> {
    if let Some(dir) = std::env::var_os(DIARY) {
        let tmp = std::env::var_os(crew::DESK);
        let tmp = tmp.ok_or(Error::Unknown("temporary folder"))?;
        return in_dream(Path::new(&dir), Path::new(&tmp), args);
    }
    if std::env::var_os(crate::run::ITEMS).is_some() {
        return Err(Error::Malformed(
            "only the run that dreams can open the diary".into(),
        ));
    }
    let diary = Diary::open(places)?;
    match args {
        [] => Ok(json!({ "days": diary.days()? })),
        [day] => {
            let day = day.parse().map_err(|_| wrong())?;
            let entry = diary.of(day)?.ok_or(Error::Unknown("entry"))?;
            Ok(serde_json::to_value(entry)?)
        }
        _ => Err(wrong()),
    }
}

fn wrong() -> Error {
    Error::Malformed("see akasha diary --help".into())
}

fn in_dream(dir: &Path, tmp: &Path, args: &[&str]) -> Result<Value> {
    let day = || -> Result<Day> { Ok(serde_json::from_slice(&std::fs::read(dir.join(DAY))?)?) };
    match args {
        [] => Ok(day()?.shown()),
        ["write"] => {
            let entry = serde_json::from_reader(std::io::stdin().lock());
            let entry: Value =
                entry.map_err(|_| Error::Malformed("stdin must hold one JSON object".into()))?;
            let mut answer = leave(dir, tmp, &entry)?;
            if answer.get("error").is_none()
                && let (Some(answer), Value::Object(more)) =
                    (answer.as_object_mut(), day()?.shown())
            {
                answer.extend(more);
            }
            Ok(answer)
        }
        [source] => {
            let sources = day()?.sources.unwrap_or_default();
            let mut sources = sources.into_iter();
            let one = sources.find(|one| one.source.record.name() == *source);
            Ok(one.ok_or(Error::Unknown("record of the day"))?.source.shown)
        }
        _ => Err(wrong()),
    }
}

/// Leaves it for the process that confines the run and waits for the answer.
fn leave(dir: &Path, tmp: &Path, entry: &Value) -> Result<Value> {
    let now = Timestamp::now().as_nanosecond();
    let key = format!("{}-{now}", std::process::id());
    let whole = tmp.join(format!("{LEFT}.{}", std::process::id()));
    write_anew(&whole, &json!({ "key": key, "entry": entry }).to_string())?;
    std::fs::rename(&whole, tmp.join(LEFT))?;
    let begun = Instant::now();
    while begun.elapsed() < PATIENCE {
        let answer = std::fs::read(dir.join(ANSWER)).unwrap_or_default();
        // It can be read while it is written.
        if let Ok(mut answer) = serde_json::from_slice::<Value>(&answer)
            && answer["key"] == key.as_str()
        {
            if let Some(answer) = answer.as_object_mut() {
                answer.remove("key");
            }
            return Ok(answer);
        }
        std::thread::sleep(LOOK);
    }
    Err(Error::Component {
        command: "akasha diary".into(),
        code: "no_answer".into(),
    })
}
