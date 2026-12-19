//! Reflex stays up, keeps Senses watching beside it and starts a run when
//! something waits. It uses no model and reads no text of the person's.
//!
//! What it knows is in the records, in Senses and in Task. Ended at any
//! moment and started again, it goes on from there.

use crate::components::{Components, Due, Signal, read_line};
use crate::config::{Config, Runs};
use crate::confine::temporary;
use crate::error::{Error, Result};
use crate::places::Places;
use crate::plan::{Changes, Situation, Waiting};
use crate::process::Process;
use crate::records::{Ended, Job, Outcome, Records, Run};
use crate::run;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{File, TryLockError};
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

/// The longest sleep. The clock a sleep goes by can stand still while the
/// machine sleeps, and the one on the wall does not.
const LONGEST: Duration = Duration::from_secs(60);
/// How often a run is looked at that an earlier Reflex started.
const GLANCE: Duration = Duration::from_secs(1);
/// How long a run may take to write its first record.
const BEGIN: SignedDuration = SignedDuration::from_secs(30);
/// How much longer than a run may take its task is held, for the end.
const MARGIN: Duration = Duration::from_secs(300);
/// How long the folders of runs that went wrong are kept.
const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);

/// What Reflex says about itself, for whoever asks why nothing happens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub process: Process,
    pub since: Timestamp,
    pub watching: bool,
    /// What does not work, with the code of its error.
    pub problems: BTreeMap<String, String>,
    pub waiting: Vec<Waiting>,
}

enum Event {
    Watching,
    NotWatching(String),
    Signal(Signal),
    /// The process of a run ended.
    Ended(i64),
}

struct Reflex {
    places: Places,
    components: Components,
    records: Records,
    config: Config,
    events: mpsc::Sender<Event>,
    /// Signals that were not looked at.
    signals: Vec<(Timestamp, Signal)>,
    changes: Option<Changes>,
    unmoved: u32,
    changes_ended: Option<Timestamp>,
    due: Vec<Due>,
    /// When Task is asked again at the latest.
    look: Timestamp,
    exited: HashSet<i64>,
    report: Report,
    written: Option<Report>,
}

/// Runs until it is asked to end. The runs it started go on.
pub fn reflex(places: &Places) -> Result<()> {
    let lock = File::create(places.lock())?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(Error::AlreadyRunning),
        Err(TryLockError::Error(error)) => return Err(error.into()),
    }
    let config = Config::read(&places.config())?;
    let records = Records::open(places)?;
    let (changes_ended, unmoved) = records.last_changes()?.unzip();
    let process = Process::current().ok_or(Error::Io(std::io::ErrorKind::NotFound))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let (events, received) = mpsc::channel(64);
        let components = Components::new(places);
        tokio::spawn(keep_watching(components.clone(), events.clone()));
        let now = Timestamp::now();
        let reflex = Reflex {
            places: places.clone(),
            components,
            records,
            config,
            events,
            signals: Vec::new(),
            changes: None,
            unmoved: unmoved.unwrap_or_default(),
            changes_ended,
            due: Vec::new(),
            look: now,
            exited: HashSet::new(),
            report: Report {
                process,
                since: now,
                watching: false,
                problems: BTreeMap::new(),
                waiting: Vec::new(),
            },
            written: None,
        };
        reflex.stay(received).await
    })
}

impl Reflex {
    async fn stay(mut self, mut events: mpsc::Receiver<Event>) -> Result<()> {
        let mut asked = signal(SignalKind::terminate())?;
        let mut interrupted = signal(SignalKind::interrupt())?;
        loop {
            let wake = self.step().await?;
            let now = Timestamp::now();
            let sleep = Duration::try_from(wake.duration_since(now)).unwrap_or_default();
            tokio::select! {
                event = events.recv() => {
                    let mut event = event;
                    while let Some(next) = event {
                        self.take(next);
                        event = events.try_recv().ok();
                    }
                }
                () = tokio::time::sleep(sleep.min(LONGEST)) => {}
                _ = asked.recv() => return Ok(()),
                _ = interrupted.recv() => return Ok(()),
            }
        }
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Watching => {
                self.report.watching = true;
                self.report.problems.remove("senses");
            }
            Event::NotWatching(code) => {
                self.report.watching = false;
                self.report.problems.insert("senses".into(), code);
            }
            Event::Signal(signal) => self.signals.push((Timestamp::now(), signal)),
            Event::Ended(id) => {
                self.exited.insert(id);
            }
        }
    }

    /// Notes a failure of something outside, or that it works again. Either
    /// way there is a later time to try.
    fn note<T>(&mut self, what: &str, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => {
                self.report.problems.remove(what);
                Some(value)
            }
            Err(error) => {
                let code = match &error {
                    Error::Component { code, .. } => code.as_str(),
                    error => error.code(),
                };
                if self
                    .report
                    .problems
                    .insert(what.into(), code.into())
                    .as_deref()
                    != Some(code)
                {
                    eprintln!("akasha: {error}");
                }
                None
            }
        }
    }

    /// Does everything that can be done now and returns when to look again.
    async fn step(&mut self) -> Result<Timestamp> {
        // Limits count from the moment they are written. A file that is
        // wrong does not lift those in force.
        let config = Config::read(&self.places.config());
        if let Some(config) = self.note("config", config) {
            self.config = config;
        }
        let limits = self.config.runs.clone();

        self.sort_signals().await;
        let running = self.settle().await?;
        if Timestamp::now() >= self.look {
            let due = self.components.due().await;
            if let Some(all) = self.note("task", due) {
                self.due = all.due;
                self.look = after(Timestamp::now(), limits.look);
            } else {
                self.look = after(Timestamp::now(), LONGEST);
            }
        }

        let now = Timestamp::now();
        let plan = self.situation(&running)?.plan(&limits, now);
        let mut started = false;
        for due in &plan.ask {
            let question = self.tried_enough(due)?;
            let asked = self
                .components
                .put_question(&due.reference, None, &question)
                .await;
            if self.note("task", asked).is_some() {
                self.due.retain(|other| other.task != due.task);
            }
        }
        if plan.changes {
            started |= self.start_changes().await?;
        }
        for due in &plan.tasks {
            started |= self.start_task(due, &limits).await?;
        }

        // What was started changes what else waits and why.
        self.report.waiting = plan.waiting.clone();
        if self.written.as_ref() != Some(&self.report) {
            write(&self.places, &self.report)?;
            self.written = Some(self.report.clone());
        }
        let mut wake = plan.next().unwrap_or(Timestamp::MAX).min(self.look);
        if !running.is_empty() || started {
            wake = wake.min(after(now, GLANCE));
        }
        Ok(wake)
    }

    /// Turns signals into changes that wait, or into a question to Task when
    /// the source repeats what Task says.
    async fn sort_signals(&mut self) {
        if self.signals.is_empty() {
            return;
        }
        let position = self.components.position().await;
        let Some(position) = self.note("senses_status", position) else {
            return;
        };
        for (at, signal) in std::mem::take(&mut self.signals) {
            if position.task_sources.contains(&signal.source) {
                self.look = Timestamp::now();
                continue;
            }
            let changes = self.changes.get_or_insert_with(|| Changes {
                sources: BTreeSet::new(),
                urgent: false,
                since: at,
            });
            // What was given up before is worth another try now.
            if self
                .changes_ended
                .is_some_and(|ended| changes.since <= ended)
            {
                changes.since = at;
            }
            changes.urgent |= signal.urgent;
            changes.sources.insert(signal.source);
        }
    }

    fn situation(&self, running: &[Job]) -> Result<Situation> {
        let today = ZonedDateTime::now();
        let midnight = today.start_of_day().unwrap_or_else(|_| today.clone());
        let tomorrow = midnight
            .tomorrow()
            .map_or(Timestamp::MAX, |day| day.timestamp());
        let mut situation = Situation {
            changes: self.changes.clone(),
            unmoved: self.unmoved,
            changes_ended: self.changes_ended,
            due: self.due.clone(),
            today: self.records.created_since(midnight.timestamp())?,
            tomorrow,
            ..Situation::default()
        };
        for job in running {
            match job {
                Job::Changes { .. } => situation.reading_changes = true,
                Job::Task { task, .. } => {
                    situation.working_on.insert(*task);
                }
            }
        }
        for due in &self.due {
            if let Some(last) = self.records.last_of_task(due.task)?
                && let Some((ended, _)) = last.ended
            {
                situation.tasks_ended.insert(due.task, ended);
            }
        }
        Ok(situation)
    }

    /// Follows up the runs that ended, and returns what the others are for.
    async fn settle(&mut self) -> Result<Vec<Job>> {
        let mut running = Vec::new();
        for run in self.records.unsettled()? {
            let Some((at, ended)) = self.ended(&run)? else {
                running.push(run.job);
                continue;
            };
            let followed = match &run.job {
                Job::Task { task, hold } => self.follow_task(*task, hold, run.id, &ended).await,
                Job::Changes {
                    acked,
                    sources,
                    urgent,
                } => {
                    let changes = Changes {
                        sources: sources.iter().cloned().collect(),
                        urgent: *urgent,
                        since: at,
                    };
                    self.follow_changes(*acked, changes).await
                }
            };
            if self.note("follow_up", followed).is_none() {
                running.push(run.job);
                continue;
            }
            let unmoved = match run.job {
                Job::Changes { .. } => self.unmoved,
                Job::Task { .. } => 0,
            };
            self.records.settle(run.id, unmoved)?;
            self.exited.remove(&run.id);
            self.forget_folders(run.id, &ended);
            self.look = Timestamp::now();
        }
        Ok(running)
    }

    /// How the run ended. When its process is gone, that is noted here and
    /// what it left is cleared away.
    fn ended(&self, run: &Run) -> Result<Option<(Timestamp, Ended)>> {
        if run.ended.is_some() {
            return Ok(run.ended.clone());
        }
        let alive = match run.process {
            _ if self.exited.contains(&run.id) => false,
            Some(process) => process.runs(),
            None => Timestamp::now().duration_since(run.created) < BEGIN,
        };
        if alive {
            return Ok(None);
        }
        run::clean_up(&self.places, run.id);
        let died = Ended::with(Outcome::Died);
        self.records.end(run.id, &died, Timestamp::now())?;
        // It may have written its own end before it went.
        Ok(self.records.run(run.id)?.and_then(|run| run.ended))
    }

    /// A run ends its own hold. This is for one that did not.
    async fn follow_task(&self, task: i64, hold: &str, id: i64, ended: &Ended) -> Result<()> {
        let task = self.components.task(task).await?;
        let held = task.hold.as_ref().is_some_and(|held| held.id == hold);
        if !held || task.state != "held" {
            return Ok(());
        }
        if ended.refused > 0 {
            let question = format!(
                "Run {id} was refused what no rule of yours allows, and ended without finishing. {} lists what it was. Allow it in Akasha's config.json, or say how to go on.",
                self.places.run(id).join("log").display()
            );
            return self
                .components
                .put_question(&task.reference, Some(hold), &question)
                .await;
        }
        let note = format!("Run {id} ended without finishing: {}", reason(ended));
        self.components.release(&task, hold, &note).await
    }

    async fn follow_changes(&mut self, acked: i64, mut read: Changes) -> Result<()> {
        let position = self.components.position().await?;
        self.changes_ended = Some(read.since);
        if position.acked > acked || !position.waiting {
            self.unmoved = 0;
        } else {
            self.unmoved += 1;
        }
        if position.waiting {
            // What was signalled since then has its own time.
            if let Some(new) = self.changes.take() {
                read.sources.extend(new.sources);
                read.urgent |= new.urgent;
                read.since = new.since;
            }
            self.changes = Some(read);
        } else {
            self.changes = None;
        }
        Ok(())
    }

    async fn start_changes(&mut self) -> Result<bool> {
        let position = self.components.position().await;
        let Some(position) = self.note("senses_status", position) else {
            return Ok(false);
        };
        let Some(changes) = self.changes.take().filter(|_| position.waiting) else {
            return Ok(false);
        };
        self.start(&Job::Changes {
            sources: changes.sources.into_iter().collect(),
            urgent: changes.urgent,
            acked: position.acked,
        })?;
        Ok(true)
    }

    /// Holds the task and starts a run for it. Held before it starts, a run
    /// that dies before its first command counts as an attempt too.
    async fn start_task(&mut self, due: &Due, limits: &Runs) -> Result<bool> {
        self.due.retain(|other| other.task != due.task);
        let span = limits.limit.saturating_add(MARGIN);
        let key = format!("akasha-hold-{}", due.id);
        let held = self.components.hold(due, span, &key).await;
        let Some(Some(hold)) = self.note("task", held) else {
            return Ok(false);
        };
        let task = due.task;
        self.start(&Job::Task { task, hold })?;
        Ok(true)
    }

    fn start(&mut self, job: &Job) -> Result<()> {
        let id = self.records.create(job, Timestamp::now())?;
        let child = temporary().and_then(|outer| {
            let command = run::command(&self.places, &self.config, id, &outer.keep())?;
            Ok(tokio::process::Command::from(command).spawn()?)
        });
        match self.note("run", child) {
            Some(mut child) => {
                let events = self.events.clone();
                tokio::spawn(async move {
                    let _ = child.wait().await;
                    let _ = events.send(Event::Ended(id)).await;
                });
            }
            None => {
                let failed = Ended::with(Outcome::Failed);
                self.records.end(id, &failed, Timestamp::now())?;
            }
        }
        Ok(())
    }

    fn tried_enough(&self, due: &Due) -> Result<String> {
        let last = self.records.last_of_task(due.task)?;
        let last = match last.and_then(|run| run.ended) {
            Some((_, ended)) => format!(" The last one ended with: {}.", reason(&ended)),
            None => String::new(),
        };
        Ok(format!(
            "{} attempts moved nothing here, so Akasha stopped trying.{last} Should it try again, go about it in another way, or drop it?",
            due.attempts
        ))
    }

    /// Removes the folder of a run that went well, and of others after a
    /// time.
    fn forget_folders(&self, id: i64, ended: &Ended) {
        if ended.outcome == Outcome::Finished && ended.refused == 0 {
            let _ = std::fs::remove_dir_all(self.places.run(id));
        }
        let old = |entry: &std::fs::DirEntry| {
            let modified = entry.metadata().and_then(|meta| meta.modified());
            modified.is_ok_and(|at| {
                SystemTime::now()
                    .duration_since(at)
                    .is_ok_and(|age| age > KEEP)
            })
        };
        let entries = std::fs::read_dir(self.places.runs()).into_iter().flatten();
        for entry in entries.flatten().filter(old) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn reason(ended: &Ended) -> String {
    let outcome = ended.outcome.name();
    match &ended.error {
        Some(error) => format!("{outcome} ({error})"),
        None => outcome.into(),
    }
}

fn after(from: Timestamp, span: Duration) -> Timestamp {
    SignedDuration::try_from(span)
        .ok()
        .and_then(|span| from.checked_add(span).ok())
        .unwrap_or(Timestamp::MAX)
}

/// Replaces the report as a whole, so that no reader sees half of one.
fn write(places: &Places, report: &Report) -> Result<()> {
    let new = places.report().with_extension("new");
    std::fs::write(&new, serde_json::to_vec(report).expect("plain data"))?;
    Ok(std::fs::rename(new, places.report())?)
}

/// Keeps Senses watching, and starts it again when it ended.
async fn keep_watching(components: Components, events: mpsc::Sender<Event>) {
    const SHORTEST: Duration = Duration::from_secs(5);
    const LONGEST: Duration = Duration::from_secs(300);
    let mut pause = SHORTEST;
    loop {
        let started = Instant::now();
        let code = watch(&components, &events).await;
        if events.send(Event::NotWatching(code)).await.is_err() {
            return;
        }
        if started.elapsed() > LONGEST {
            pause = SHORTEST;
        }
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(LONGEST);
    }
}

/// Passes signals on until the watching ends, and returns why it did.
async fn watch(components: &Components, events: &mpsc::Sender<Event>) -> String {
    let mut child = match components.watch() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return "not installed".into();
        }
        Err(_) => return "io_error".into(),
    };
    // It ends when this is dropped.
    let _stdin = child.stdin.take();
    let mut lines = BufReader::new(child.stdout.take().expect("piped")).lines();
    let _ = events.send(Event::Watching).await;
    let mut code = "ended".to_owned();
    while let Ok(Some(line)) = lines.next_line().await {
        match read_line(&line) {
            Ok(signal) => {
                let _ = events.send(Event::Signal(signal)).await;
            }
            Err(error) => code = error,
        }
    }
    let _ = child.wait().await;
    code
}
