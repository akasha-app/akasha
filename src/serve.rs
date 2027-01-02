//! The resident program. Senses and Gate put into the Inbox what arrived,
//! Triage judges it, and what waits becomes a run. This loop only carries
//! out what the rules of each part say and quotes no text.
//!
//! What it knows is in the Inbox, the Tasks and the records. Ended at any
//! moment and started again, it goes on from there.

use crate::alarm::{Alarm, after, next_reading};
use crate::ask::Answer;
use crate::attention::{self, Attention, Found, Topic, Waits};
use crate::components::{Components, Memory};
use crate::config::{Config, Role, Runs};
use crate::confine::temporary;
use crate::consent::{self, Consent, Limits, Notice, Stands};
use crate::crew::{self, Crew, Order};
use crate::error::{Error, Result};
use crate::inbox::{Check, Inbox, Item, Judged, Settled, State, Verdict};
use crate::journal::Journal;
use crate::outside::{self, Changing, Key, Outside, Posted, Posting, Settling, SignedOut, Tells};
use crate::places::Places;
use crate::prefilter::{self, Server};
use crate::process::Process;
use crate::progress::{self, Doing, Line};
use crate::records::{Clerk, Ended, Job, Outcome, Records, Run, Whose};
use crate::reports::{self, Facts, Reports, Step, Written};
use crate::senses::{self, Engine, Watch};
use crate::shown::Shown;
use crate::standing::{self, Unable};
use crate::status::SCREENING;
use crate::tasks::{Moment, TaskError, Tasks};
use crate::triage::Gathered;
use crate::tries::Tries;
use crate::variables;
use crate::wake::{
    self, Due, KeptOut, Seat, Situation, Untold, Waiting, Why, plan_errands, spent_until,
};
use crate::words::{self, Passage, Record, Source};
use crate::{ask, planted, run, said, triage, web};
use akasha_gate::Connector;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::{File, TryLockError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::mpsc;

/// How often a run is looked at that an earlier start of this program began.
const GLANCE: Duration = Duration::from_secs(1);
/// The same where the person may have written again meanwhile.
const SOON: Duration = Duration::from_millis(200);
/// How long a run may take to write its first record.
const BEGIN: SignedDuration = SignedDuration::from_secs(30);
/// How much longer than a run may take its task is held, for the end.
const MARGIN: Duration = Duration::from_secs(300);
/// How long the folders of runs that went wrong are kept.
const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);
/// How long nothing starts by itself after the agent was kept from working.
const KEPT_OUT: Duration = Duration::from_secs(3600);
/// How long after the person could not be told that something waits it is
/// tried again.
const AGAIN: Duration = Duration::from_secs(60);
/// How often it is tried once more to tell a conversation, with twice the
/// pause each time.
const NOTICE_TRIES: u32 = 5;
/// How often it is tried to take a message back.
const TRIES: usize = 3;
/// How long nothing starts while Gate does: a turn that begins without a way
/// to it cannot answer.
const GATE_START: SignedDuration = SignedDuration::from_secs(20);
/// How many messages the local model reads in one batch. At tens of
/// milliseconds a question, a batch takes about a second.
const PREFILTERED_AT_ONCE: usize = 16;
/// Among how many of the latest reports one is looked for that the person was
/// not told of.
const LATEST_REPORTS: u32 = 50;
/// How long after a report was written the secretary is still asked for words
/// to it, such as after a new start of this program.
const TO_WORD: SignedDuration = SignedDuration::from_mins(10);
/// The most records the secretary is shown for them, and how much of each text.
const SOURCES: usize = 60;
const EXCERPT: usize = 1_500;
/// How much of a task's history tells whose words are behind it.
const LOG: u32 = 1000;

/// What Akasha itself notes in a task that comes up, the second with the
/// number of the errand. The first stands in histories that earlier versions
/// wrote, when something that arrived made the task come up.
const ARRIVED: &str = "Something arrived about it";
const ERRAND: &str = "The crew is done with errand ";
/// When the task to dream comes up each night.
const DREAM_AT: jiff::civil::Time = jiff::civil::Time::constant(3, 0, 0, 0);
/// How long is kept what the person was asked to consent to, and what was
/// said to it.
const KEEP_CONSENT: SignedDuration = SignedDuration::from_hours(90 * 24);

/// What this program says about itself, for whoever asks why nothing
/// happens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub process: Process,
    pub since: Timestamp,
    /// What does not work, with the code of its error.
    pub problems: BTreeMap<String, String>,
    pub waiting: Vec<Waiting>,
    /// How many questions wait for the person on the Desk. Null until they
    /// were counted.
    #[serde(default)]
    pub questions: Option<usize>,
}

/// How far a conversation was told of something.
struct Telling {
    /// Since when the secretary cannot work, by which one time is told from
    /// the next.
    since: Timestamp,
    /// How often it certainly was not. Gate keeps what became of a message
    /// under its key, so the next try takes another one.
    tries: u32,
    /// When it is tried again.
    again: Option<Timestamp>,
}

/// What wakes the loop.
pub enum Event {
    /// Something that is kept elsewhere changed.
    Changed,
    /// Whether a part works, by the code of its error.
    Works(&'static str, Option<String>),
    /// Which accounts the person has to sign in to again.
    SignedOut(SignedOut),
    /// What the model judged.
    Triaged {
        asked: Vec<i64>,
        /// Those among them that were judged.
        verdicts: HashMap<i64, Verdict>,
        /// The code of why there is no answer.
        failed: Option<String>,
        /// The model that judged.
        by: Option<String>,
        /// When it was asked.
        at: Timestamp,
    },
    /// What the secretary says to a report, or the code of why nothing.
    Worded(i64, Vec<Record>, std::result::Result<Vec<Passage>, String>),
    /// What the local model made of the messages it was asked about.
    Prefiltered(Vec<(i64, prefilter::Way)>),
    /// What came of the check before the secretary.
    Screened {
        asked: Vec<i64>,
        /// Those among them that were judged.
        found: HashMap<i64, planted::Found>,
        /// The code of why there is no answer.
        failed: Option<String>,
        /// The model that judged.
        by: Option<String>,
    },
    /// Which of the items that were asked about ask something of the
    /// secretary, and why.
    /// The items asked about and what the answer says of them, if one came,
    /// with the model that gave it.
    Meant(
        Vec<i64>,
        Option<HashMap<i64, Option<String>>>,
        Option<String>,
    ),
    /// What became of telling the person that something waits.
    Told(Posting),
    /// It was taken back.
    TakenBack,
    /// What became of telling them what cannot wait, or of reports.
    Called(Topic, Called),
    /// What became of telling a conversation that the secretary cannot work.
    ToldUnable(String, Timestamp, Posting),
    /// What became of telling conversations about actions that wait or
    /// settled.
    Noticed(Vec<(Notice, Noticed)>),
    /// The process of a run ended.
    Ended(i64),
}

#[derive(Debug)]
pub enum Called {
    Unsent,
    Told(Posting),
    Reworded(Changing, String),
    TakenBack(Changing, String),
}

#[derive(Debug)]
pub enum Noticed {
    Asked(Posting),
    Settled(Settling),
}

pub type Events = mpsc::Sender<Event>;

/// Puts a question to the secretary that it answers without tools.
type Words = dyn Fn(&Places, &Config, &str) -> Result<String> + Send + Sync;

struct Serve {
    places: Places,
    records: Records,
    inbox: Inbox,
    tasks: Tasks,
    crew: Crew,
    consent: Consent,
    attention: Attention,
    reports: Reports,
    config: Config,
    events: Events,
    /// The items the model is asked about at the moment, by question. One of
    /// them may meanwhile look as if the other question were the right one,
    /// and the first of two answers would win.
    triaging: HashSet<i64>,
    meant: HashSet<i64>,
    /// What the last answer left out, which is asked about once more.
    unanswered: HashSet<i64>,
    prefiltering: HashSet<i64>,
    /// The items the check before the secretary looks at.
    screening: HashSet<i64>,
    /// How often that was tried for the items it still looks at. Lost with a
    /// restart, which begins anew.
    tries: HashMap<i64, Tries>,
    /// The same for what it is worth, of the items the model gave no verdict
    /// on.
    judging: HashMap<i64, Tries>,
    /// Whether the last question was about such items.
    judged_again: bool,
    /// Which way the local model sent the messages it did not skip. Kept
    /// only while they are unread, and lost with a restart, which has them
    /// asked again.
    ways: HashMap<i64, prefilter::Way>,
    due: Vec<Due>,
    exited: HashSet<i64>,
    outside: Outside,
    /// The accounts Gate had when it was last looked, and since when they are
    /// others than before.
    accounts: Option<Vec<(String, String)>>,
    accounts_since: Timestamp,
    tells: Arc<dyn Tells>,
    /// Asks the secretary for words to a report, and the reports for which it
    /// is being asked.
    words: Arc<Words>,
    wording: HashSet<i64>,
    /// The person is being told that something waits.
    telling: bool,
    /// The same for what cannot wait, and for reports.
    calling: bool,
    /// The same for the conversations actions were asked for in.
    noticing: bool,
    /// When each action is told of again that could not be.
    notice_later: HashMap<String, Timestamp>,
    /// The conversations that were told that the secretary cannot work.
    told_unable: HashMap<String, Telling>,
    shown: Shown,
    cleaned: Option<Timestamp>,
    report: Report,
    written: Option<Report>,
}

/// Runs until it is asked to end. The runs it started go on, and the clerks
/// leave after theirs. `services` are those Gate can lead to.
pub fn serve(places: &Places, key: Key, services: Vec<Connector>) -> Result<()> {
    akasha_gate::harden();
    let lock = File::create(places.lock())?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err(Error::AlreadyRunning),
        Err(TryLockError::Error(error)) => return Err(error.into()),
    }
    let config = Config::read(&places.config())?;
    variables::read(places)?;
    let process = Process::current().ok_or(Error::Io(std::io::ErrorKind::NotFound))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (events, received) = mpsc::channel(64);
    let outside = Outside::default();
    let serve = Serve {
        places: places.clone(),
        records: Records::open(places)?,
        inbox: Inbox::open(&places.inbox())?,
        tasks: Tasks::open(&places.tasks())?,
        crew: Crew::open(places)?,
        consent: Consent::open(places, Limits::default())?,
        attention: Attention::open(places)?,
        reports: Reports::open(places)?,
        config,
        events: events.clone(),
        triaging: HashSet::new(),
        meant: HashSet::new(),
        unanswered: HashSet::new(),
        prefiltering: HashSet::new(),
        screening: HashSet::new(),
        tries: HashMap::new(),
        judging: HashMap::new(),
        judged_again: false,
        ways: HashMap::new(),
        due: Vec::new(),
        exited: HashSet::new(),
        outside: outside.clone(),
        accounts: None,
        accounts_since: Timestamp::MIN,
        tells: Arc::new(outside.clone()),
        words: Arc::new(ask::ask_secretary),
        wording: HashSet::new(),
        telling: false,
        calling: false,
        noticing: false,
        notice_later: HashMap::new(),
        told_unable: HashMap::new(),
        shown: Shown::new(Arc::new(outside.clone())),
        cleaned: None,
        report: Report {
            process,
            since: Timestamp::now(),
            problems: BTreeMap::new(),
            waiting: Vec::new(),
            questions: None,
        },
        written: None,
    };
    // Each has connections of its own and ends with this process.
    {
        let (places, events) = (places.clone(), events.clone());
        std::thread::spawn(move || watch_sources(&places, &events));
    }
    {
        let (outside, places, events) = (outside.clone(), places.clone(), events.clone());
        std::thread::spawn(move || web::listen(&outside, &places, &events));
    }
    {
        let (outside, places, events) = (outside.clone(), places.clone(), events.clone());
        std::thread::spawn(move || outside::take_arrivals(&outside, &places, &events));
    }
    {
        let (outside, places, events) = (outside.clone(), places.clone(), events.clone());
        std::thread::spawn(move || outside::follow_board(&outside, &places, &events));
    }
    {
        let (outside, places) = (outside.clone(), places.clone());
        std::thread::spawn(move || outside.keep(&places, &events, &key, &services));
    }
    let ended = runtime.block_on(serve.stay(received));
    outside.stop();
    ended
}

impl Serve {
    async fn stay(mut self, mut events: mpsc::Receiver<Event>) -> Result<()> {
        let mut asked = signal(SignalKind::terminate())?;
        let mut interrupted = signal(SignalKind::interrupt())?;
        loop {
            let sleep = self.step()?.sleep(Timestamp::now());
            tokio::select! {
                event = events.recv() => {
                    let mut event = event;
                    while let Some(next) = event {
                        self.take(next)?;
                        event = events.try_recv().ok();
                    }
                }
                () = tokio::time::sleep(sleep) => {}
                // By itself a clerk could not tell this from a crash, after
                // which it is needed again.
                _ = asked.recv() => return self.records.dismiss(),
                _ = interrupted.recv() => return self.records.dismiss(),
            }
        }
    }

    fn take(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Changed => {}
            Event::Works(part, code) => match code {
                Some(code) => {
                    self.report.problems.insert(part.into(), code);
                }
                None => {
                    self.report.problems.remove(part);
                }
            },
            Event::SignedOut(now) => {
                let noted = self.consent.note_signed_out(now);
                self.note("consent", noted);
            }
            Event::Worded(report, seen, said) => {
                self.wording.remove(&report);
                // What was erased meanwhile would come back with the words.
                // The secretary is asked anew without it.
                let gone = self.is_any_gone(&seen);
                if self.note("tasks", gone) != Some(false) {
                    return Ok(());
                }
                let said = said.as_deref().map_err(String::as_str);
                let worded = self.reports.word(report, said);
                let worded = worded.and_then(|()| self.take_back_words(report, &seen));
                self.note("reports", worded);
            }
            Event::Triaged {
                asked,
                verdicts,
                failed,
                by,
                at,
            } => {
                let judged: Vec<i64> = verdicts.keys().copied().collect();
                self.take_judged(&asked, verdicts, failed.as_deref(), at)?;
                self.note_judge(&judged, Judged::Worth, by.as_deref())?;
            }
            Event::Prefiltered(ways) => {
                self.prefiltering.clear();
                for (n, way) in ways {
                    match way {
                        prefilter::Way::Skipped(verdict) => {
                            self.decide(n, verdict, Timestamp::now())?;
                        }
                        way => {
                            self.ways.insert(n, way);
                        }
                    }
                }
            }
            Event::Meant(asked, answers, by) => {
                let found = answers.iter().flatten();
                let found = found.filter(|(_, why)| why.is_some());
                let judged: Vec<i64> = found.map(|(n, _)| *n).collect();
                self.take_meant(&asked, answers)?;
                self.note_judge(&judged, Judged::Worth, by.as_deref())?;
            }
            Event::Screened {
                asked,
                found,
                failed,
                by,
            } => {
                self.take_screened(&asked, &found, failed.as_deref())?;
                let judged: Vec<i64> = found.keys().copied().collect();
                self.note_judge(&judged, Judged::Check, by.as_deref())?;
            }
            Event::Told(told) => {
                self.telling = false;
                let mark = match told {
                    Posting::At(posted) => serde_json::to_string(&posted)?,
                    Posting::Lost => "told".into(),
                    Posting::Later | Posting::Not => return Ok(()),
                };
                let noted = self.consent.note_waiting(Some(&mark));
                self.note("consent", noted);
            }
            Event::ToldUnable(name, since, told) => {
                let now = Timestamp::now();
                let telling = self.told_unable.get_mut(&name);
                if let Some(telling) = telling.filter(|telling| telling.since == since) {
                    telling.again = match told {
                        Posting::At(_) | Posting::Lost => None,
                        Posting::Later => Some(after(now, AGAIN)),
                        Posting::Not => {
                            telling.tries += 1;
                            let pause = AGAIN * 2_u32.pow(telling.tries - 1);
                            (telling.tries <= NOTICE_TRIES).then(|| after(now, pause))
                        }
                    };
                }
            }
            Event::TakenBack => {
                self.telling = false;
                let noted = self.consent.note_waiting(None);
                self.note("consent", noted);
            }
            Event::Called(of, called) => {
                self.calling = false;
                let attention = &mut self.attention;
                let noted = match called {
                    Called::Unsent => attention.note_unsent(of),
                    Called::Told(Posting::At(posted)) => {
                        let mark = serde_json::to_string(&posted)?;
                        attention.note_told(of, Some(mark), Timestamp::now())
                    }
                    Called::Told(Posting::Lost) => attention.note_told(of, None, Timestamp::now()),
                    Called::Told(Posting::Later) => Ok(()),
                    Called::Told(Posting::Not) => attention.note_untold(of),
                    Called::Reworded(Changing::Done, text) => attention.note_reworded(of, &text),
                    Called::TakenBack(Changing::Done, mark) => attention.note_taken_back(of, &mark),
                    Called::Reworded(failed, _) | Called::TakenBack(failed, _) => {
                        attention.note_unchanged(of, failed == Changing::Failed, Timestamp::now())
                    }
                };
                self.note("attention", noted);
            }
            Event::Noticed(told) => {
                self.noticing = false;
                for (notice, noticed) in told {
                    let noted = self.note_notice(&notice, noticed, Timestamp::now());
                    self.note("consent", noted);
                }
            }
            Event::Ended(id) => {
                self.exited.insert(id);
            }
        }
        Ok(())
    }

    fn note_notice(&mut self, notice: &Notice, noticed: Noticed, now: Timestamp) -> Result<()> {
        let pause = match noticed {
            Noticed::Asked(Posting::At(posted)) => {
                let message = serde_json::to_string(&posted)?;
                return self.consent.note_told(notice, Some(&message), now);
            }
            Noticed::Asked(Posting::Lost) => return self.consent.note_told(notice, None, now),
            Noticed::Settled(Settling::Told) => return self.consent.note_settled(notice),
            Noticed::Settled(Settling::NotYet) => GLANCE,
            Noticed::Asked(Posting::Not) => {
                let tries = match notice.stands {
                    Stands::Untold { tries } => tries,
                    Stands::Settled { .. } => 0,
                };
                if tries >= NOTICE_TRIES {
                    return self.consent.note_told(notice, None, now);
                }
                self.consent.note_untold(notice, now)?;
                AGAIN * 2_u32.pow(tries)
            }
            Noticed::Asked(Posting::Later) | Noticed::Settled(Settling::Not) => AGAIN,
        };
        (self.notice_later).insert(notice.action.clone(), after(now, pause));
        Ok(())
    }

    /// Notes a failure, or that it works again. Either way there is a later
    /// time to try.
    fn note<T>(&mut self, what: &str, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => {
                self.report.problems.remove(what);
                Some(value)
            }
            Err(error) => {
                let before = self.report.problems.insert(what.into(), code(&error));
                if before != Some(code(&error)) {
                    eprintln!("akasha: {error}");
                }
                None
            }
        }
    }

    /// Does everything that can be done now and returns the alarm for when
    /// to look again.
    fn step(&mut self) -> Result<Alarm> {
        // Limits count from the moment they are written. A file that is
        // wrong does not lift those in force.
        let config = Config::read(&self.places.config());
        if let Some(config) = self.note("config", config) {
            self.config = config;
        }
        // Before anything starts by them, as what began earlier counts for
        // the settings of before.
        standing::forget_over(&self.places, &self.config, &self.records)?;
        self.outside.set_board(self.config.tasks.board());
        self.tasks.show_items_at(self.outside.place());
        let variables = variables::read(&self.places);
        self.note(".env", variables);
        let limits = self.config.runs.clone();
        let mut alarm = Alarm::new();

        self.clean()?;
        self.tend()?;
        let running = self.settle()?;
        self.show_lines(&running);
        let closed = self.outside.close_ways(&self.records);
        self.note("gate_closing", closed);
        let told = self.triage()?;
        alarm.ring_at(told);
        self.hand_back()?;
        self.end_granted()?;
        if self.records.dreams()?.is_none() {
            let planted = self.plant_dream();
            self.note("tasks", planted);
        }
        let due = self.ask_tasks("due", json!({}));
        if let Some(mut answer) = self.note("tasks", due) {
            self.due = serde_json::from_value(answer["due"].take())?;
            alarm.ring_at(answer["next"].as_str().and_then(|at| at.parse().ok()));
        }

        let now = Timestamp::now();
        let mut plan = self.situation(&running)?.plan(&limits, now);
        if self.waits_for_gate(now) {
            plan.conversations.clear();
            plan.readings.clear();
            plan.tasks.clear();
            alarm.ring_at(Some(after(now, GLANCE)));
        }
        let mut started = false;
        for due in &plan.ask {
            let question = self.tried_enough(due)?;
            let asked = self.put_question(&due.reference, None, &question);
            self.note("tasks", asked);
        }
        if !plan.give_up.is_empty() {
            let given_up = self.give_up(&plan.give_up, None);
            self.note("tasks", given_up);
            alarm.ring_at(Some(now));
        }
        for talk in plan.conversations {
            let job = Job::Conversation {
                conversation: talk.name,
                items: talk.items,
                person: talk.person,
                reports: talk.reports,
            };
            started |= self.start(&job, talk.seat, &talk.flows)?;
        }
        for reading in plan.readings {
            let sources = self.sources(&reading.items)?;
            let job = Job::Items {
                items: reading.items,
                sources,
            };
            started |= self.start(&job, reading.seat, &reading.flows)?;
        }
        for due in &plan.tasks {
            started |= self.start_task(due, &limits)?;
        }
        started |= self.send_crew(&mut plan.waiting)?;
        alarm.ring_at(self.write_reports(now));
        let worded = self.word_reports(now);
        self.note("reports", worded);
        self.tell_waiting(now);
        alarm.ring_at(self.tell_conversations(now));

        alarm.ring_at(self.tell_unable(&plan.waiting)?);
        alarm.ring_when_over(&plan.waiting);
        self.report.waiting = plan.waiting;
        if self.written.as_ref() != Some(&self.report) {
            write(&self.places, &self.report)?;
            self.written = Some(self.report.clone());
        }
        if !running.is_empty() || started {
            // The end of a process is heard, but not that of one turn of a
            // clerk.
            let soon = match running.iter().any(|run| run.job.is_clerks()) {
                true => SOON,
                false => GLANCE,
            };
            alarm.ring_at(Some(after(now, soon)));
        }
        Ok(alarm)
    }

    fn waits_for_gate(&self, now: Timestamp) -> bool {
        let problem = self.report.problems.get(outside::PART);
        now.duration_since(self.report.since) < GATE_START
            && self
                .outside
                .is_starting(&self.places, problem.map(String::as_str))
    }

    /// Gives the items that arrived their verdict, by rule at once and by
    /// the models when a few were gathered. Returns when that will be.
    fn triage(&mut self) -> Result<Option<Timestamp>> {
        let (mut open, mut said, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
        let judges = !self.config.models.triage.is_empty();
        let prefilters = self.config.triage.prefilter.is_some();
        let unread = self.inbox.in_state(&[State::Unread])?;
        let open_tasks = self.open_among(unread.iter().filter_map(triage::outcome_task));
        let unread_numbers: HashSet<i64> = unread.iter().map(|item| item.n).collect();
        self.ways.retain(|n, _| unread_numbers.contains(n));
        self.unanswered.retain(|n| unread_numbers.contains(n));
        self.judging.retain(|n, _| unread_numbers.contains(n));
        // What others wrote is looked at before anything else is decided of
        // it, so that the secretary never gets it unmarked.
        let (to_screen, unread): (Vec<Item>, Vec<Item>) =
            unread.into_iter().partition(planted::is_to_screen);
        let at_once = |item: &Item| {
            let verdict = triage::rule(item, &self.config.triage.only_mentions, &open_tasks);
            verdict.is_some_and(|verdict| verdict.state == State::Now)
        };
        let to_screen = to_screen.into_iter().map(|item| (at_once(&item), item));
        let to_screen = to_screen.collect();
        let screened = self.screen(to_screen, Timestamp::now())?;
        for item in unread {
            let n = item.n;
            if [&self.triaging, &self.meant, &self.prefiltering]
                .iter()
                .any(|asked| asked.contains(&n))
            {
                continue;
            }
            match triage::rule(&item, &self.config.triage.only_mentions, &open_tasks) {
                Some(verdict) => {
                    said::learn(&self.inbox, &item)?;
                    self.decide(n, verdict, Timestamp::now())?;
                }
                None if judges && prefilters && said::is_open(&self.inbox, &item)? => {
                    match self.ways.get(&n) {
                        Some(prefilter::Way::Said) => said.push((item, true)),
                        Some(_) => said.push((item, false)),
                        None => unknown.push(item),
                    }
                }
                None => open.push(item),
            }
        }
        let asked = self.prefilter(unknown)?;
        open.extend(asked);
        let meant = self.ask_who_is_meant(said)?;
        let worth = self.ask_what_it_is_worth(open)?;
        Ok(screened.into_iter().chain(meant).chain(worth).min())
    }

    /// Has the Triage model look whether what others wrote is meant to mislead
    /// the secretary, unless it looks at others at the moment, first at what
    /// goes to the secretary at once. Without the model nothing is looked at.
    /// Returns when an item is due to be looked at again.
    fn screen(
        &mut self,
        mut items: Vec<(bool, Item)>,
        now: Timestamp,
    ) -> Result<Option<Timestamp>> {
        if self.config.models.triage.is_empty() {
            self.tries.clear();
            self.report.problems.remove(SCREENING);
            for (_, item) in &items {
                self.inbox.screen(item.n, Check::Unset)?;
            }
            return Ok(None);
        }
        // The person can have handed one on meanwhile.
        let waits: HashSet<i64> = items.iter().map(|(_, item)| item.n).collect();
        self.tries.retain(|n, _| waits.contains(n));
        if items.is_empty() || !self.screening.is_empty() {
            return Ok(None);
        }
        let tries = |item: &Item| self.tries.get(&item.n);
        items.retain(|(_, item)| tries(item).is_none_or(|tries| tries.next <= now));
        items.sort_by_key(|(at_once, _)| !at_once);
        let is_again = |item: &Item| tries(item).is_some_and(Tries::is_again);
        let Some(first) = items.first().map(|(_, item)| is_again(item)) else {
            return Ok(self.tries.values().map(|tries| tries.next).min());
        };
        // What may have kept the model from answering takes nothing new along.
        items.retain(|(_, item)| is_again(item) == first);
        items.truncate(match first {
            true => planted::AGAIN_AT_ONCE,
            false => planted::AT_ONCE,
        });
        for (at_once, item) in &items {
            let tries = self.tries.entry(item.n);
            tries.or_insert_with(|| planted::tries(*at_once, now));
        }
        let items: Vec<Item> = items.into_iter().map(|(_, item)| item).collect();
        let question = planted::question(&items);
        let asked: Vec<i64> = items.iter().map(|item| item.n).collect();
        self.screening = asked.iter().copied().collect();
        let (places, config) = (self.places.clone(), self.config.clone());
        let events = self.events.clone();
        std::thread::spawn(move || {
            let answer = ask::ask(&places, &config, Role::Triage, &question);
            let failed = answer.as_ref().err().map(code);
            let (text, by) = told(answer);
            let found = planted::found(&text, &asked);
            let unasked = failed.clone().filter(|code| is_ours(code));
            let _ = events.blocking_send(Event::Works(SCREENING, unasked));
            let _ = events.blocking_send(Event::Screened {
                asked,
                found,
                failed,
                by,
            });
        });
        Ok(None)
    }

    /// Notes what the check found. What it did not judge is looked at again a
    /// few times and then goes on with a mark that says so: the secretary
    /// still decides what to do with it, and a check that fails must not keep
    /// from the person what arrived.
    fn take_screened(
        &mut self,
        asked: &[i64],
        found: &HashMap<i64, planted::Found>,
        failed: Option<&str>,
    ) -> Result<()> {
        self.screening.clear();
        let now = Timestamp::now();
        let is_hopeless = failed.is_some_and(|code| is_ours(code) || standing::lasts(code));
        let mut unchecked = Vec::new();
        for &n in asked {
            let check = match found.get(&n) {
                Some(planted::Found::Harmless) => Check::Harmless,
                Some(planted::Found::Planted(why)) => Check::Planted(why),
                None => {
                    let tries = self.tries.get_mut(&n);
                    if !is_hopeless && tries.is_some_and(|tries| tries.again(now)) {
                        continue;
                    }
                    unchecked.push(n.to_string());
                    Check::Failed
                }
            };
            self.tries.remove(&n);
            self.inbox.screen(n, check)?;
            if matches!(check, Check::Planted(_)) {
                let source = self.inbox.item(n)?.map(|item| item.change.source);
                let source = source.unwrap_or_default();
                eprintln!(
                    "akasha: item {n} from {source} may be written to mislead the secretary, which is told so"
                );
            }
        }
        if !unchecked.is_empty() {
            let code = failed.unwrap_or("unreadable");
            eprintln!(
                "akasha: not checked for words meant to mislead the secretary, which is told so ({code}): item {}",
                unchecked.join(", ")
            );
        }
        Ok(())
    }

    /// Has the local model read the messages, in a thread of its own, unless it
    /// reads others at the moment. Returns those it cannot be shown, which go
    /// on as if there were no local model.
    fn prefilter(&mut self, messages: Vec<Item>) -> Result<Vec<Item>> {
        let Some(set) = self.config.triage.prefilter.clone() else {
            return Ok(messages);
        };
        if messages.is_empty() || !self.prefiltering.is_empty() {
            return Ok(Vec::new());
        }
        let (mut shown, mut unread) = (Vec::new(), Vec::new());
        for item in messages {
            // The rest waits for the next batch, so that what may be said to
            // the secretary is not held behind a backlog.
            if shown.len() == PREFILTERED_AT_ONCE {
                break;
            }
            match prefilter::shown(&self.inbox, &item, &self.config.triage.names)? {
                Some(one) => shown.push((item.n, one)),
                None => unread.push(item),
            }
        }
        if shown.is_empty() {
            return Ok(unread);
        }
        self.prefiltering = shown.iter().map(|(n, _)| *n).collect();
        let events = self.events.clone();
        std::thread::spawn(move || {
            let mut server = Server::new(&set);
            let prefiltered = prefilter::prefilter(shown, &mut server, &set);
            if let Some(failed) = prefiltered.works {
                let _ = events.blocking_send(Event::Works("prefilter", failed));
            }
            let _ = events.blocking_send(Event::Prefiltered(prefiltered.ways));
        });
        Ok(unread)
    }

    /// Asks the model about what was gathered, and returns when that is due.
    /// What it gave no verdict on before is asked about apart, a few at a time,
    /// since one of them may be what keeps it from answering, and by turns with
    /// what is new, so that neither holds the other up.
    fn ask_what_it_is_worth(&mut self, open: Vec<Item>) -> Result<Option<Timestamp>> {
        if open.is_empty() {
            return Ok(None);
        }
        if self.config.models.triage.is_empty() {
            for item in &open {
                let verdict = triage::later("No model is set for Triage");
                self.decide(item.n, verdict, Timestamp::now())?;
            }
            return Ok(None);
        }
        let now = Timestamp::now();
        let (again, new): (Vec<Item>, Vec<Item>) =
            (open.into_iter()).partition(|item| self.judging.contains_key(&item.n));
        let (late, mut again): (Vec<Item>, Vec<Item>) =
            (again.into_iter()).partition(|item| self.judging[&item.n].is_over(now));
        self.leave_unjudged(&late, "no_answer", now)?;
        if !self.triaging.is_empty() {
            let ends = again.iter().map(|item| self.judging[&item.n].ends());
            return Ok(ends.min());
        }
        again.sort_by_key(|item| self.judging[&item.n].next);
        let next = again.first().map(|item| self.judging[&item.n].next);
        again.retain(|item| self.judging[&item.n].next <= now);
        again.truncate(planted::AGAIN_AT_ONCE);
        let new = match new.is_empty() {
            true => None,
            false => Some(triage::gather(new, &self.config.triage, now)),
        };
        let open = match new {
            Some(Gathered::Ask(items)) if again.is_empty() || self.judged_again => items,
            _ if !again.is_empty() => again,
            Some(Gathered::Until(ready)) => {
                return Ok(Some(next.map_or(ready, |next| next.min(ready))));
            }
            _ => return Ok(next),
        };
        self.judged_again = self.judging.contains_key(&open[0].n);
        let now = ZonedDateTime::now();
        let next = next_reading(now.timestamp(), self.config.triage.later, now.time_zone());
        let clues = triage::Clues {
            next: next.to_zoned_datetime(now.time_zone().clone()),
            now,
            memories: HashMap::new(),
            tasks: self.open_tasks()?,
            comments: self.inbox.commented(10)?,
        };
        self.triaging = open.iter().map(|item| item.n).collect();
        let (places, config) = (self.places.clone(), self.config.clone());
        let events = self.events.clone();
        std::thread::spawn(move || {
            let at = clues.now.timestamp();
            let answer = ask_hosted(&places, &config, &open, clues, &events);
            let failed = answer.as_ref().err().map(code);
            let (text, by) = told(answer);
            let verdicts = triage::verdicts(&text, &open);
            let _ = events.blocking_send(Event::Triaged {
                asked: open.iter().map(|item| item.n).collect(),
                verdicts: verdicts.into_iter().collect(),
                failed,
                by,
                at,
            });
        });
        Ok(None)
    }

    /// Takes in the verdicts. What has none stays unread and is asked about
    /// again, unless trying soon is of no use.
    fn take_judged(
        &mut self,
        asked: &[i64],
        mut verdicts: HashMap<i64, Verdict>,
        failed: Option<&str>,
        at: Timestamp,
    ) -> Result<()> {
        self.triaging.clear();
        let now = Timestamp::now();
        let is_hopeless = failed.is_some_and(standing::lasts);
        let mut unjudged = Vec::new();
        for &n in asked {
            let verdict = match (verdicts.remove(&n), failed) {
                (Some(verdict), _) => verdict,
                (None, Some(code)) if is_ours(code) => limited(code),
                (None, _) => {
                    let tries = self.judging.entry(n);
                    let tries = tries.or_insert_with(|| triage::tries(now));
                    if is_hopeless || !tries.again(now) {
                        unjudged.extend(self.inbox.item(n)?);
                    }
                    continue;
                }
            };
            self.judging.remove(&n);
            // Not the time of the answer: what can wait until the reading the
            // model was told of must not miss it.
            self.decide(n, verdict, at)?;
        }
        self.leave_unjudged(&unjudged, failed.unwrap_or("unreadable"), at)
    }

    /// Has the items go on without a verdict of the model.
    fn leave_unjudged(&mut self, items: &[Item], code: &str, at: Timestamp) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let is_spent = ask::is_spent(&self.records, &self.config)?;
        for item in items {
            self.judging.remove(&item.n);
            let verdict = match is_spent {
                true => limited("daily_limit"),
                false => triage::unjudged(item, code),
            };
            self.decide(item.n, verdict, at)?;
        }
        let numbers: Vec<String> = items.iter().map(|item| item.n.to_string()).collect();
        eprintln!(
            "akasha: nothing could judge what it is worth ({code}): item {}",
            numbers.join(", ")
        );
        Ok(())
    }

    /// Asks the model which messages ask something of the secretary when a few
    /// were gathered, and returns when that is due. Those that arrive while it
    /// answers are asked about together after that. One the model finds does
    /// not goes the ordinary way.
    fn ask_who_is_meant(&mut self, said: Vec<(Item, bool)>) -> Result<Option<Timestamp>> {
        if said.is_empty() || !self.meant.is_empty() {
            return Ok(None);
        }
        let said = match triage::gather_meant(said, &self.config.triage, Timestamp::now()) {
            Gathered::Ask(items) => items,
            Gathered::Until(ready) => return Ok(Some(ready)),
        };
        let question = said::question(&self.inbox, &said, &self.config.triage.names)?;
        let asked: Vec<i64> = said.iter().map(|item| item.n).collect();
        self.meant = asked.iter().copied().collect();
        let (places, config) = (self.places.clone(), self.config.clone());
        let events = self.events.clone();
        std::thread::spawn(move || {
            let answer = ask::ask(&places, &config, Role::Triage, &question);
            let failed = answer.as_ref().err().map(code);
            let (answers, by) = answer
                .ok()
                .map(|answer| (said::answers(&answer.text), answer.by))
                .unzip();
            let _ =
                events.blocking_send(Event::Works("triage", failed.filter(|code| is_ours(code))));
            let _ = events.blocking_send(Event::Meant(asked, answers, by));
        });
        Ok(None)
    }

    /// Takes in which messages ask something of the secretary. What the answer
    /// leaves out stays open and is asked about once more. Without an answer
    /// then, or when the question failed, it goes the ordinary way: to hold it
    /// longer could keep it from everybody.
    fn take_meant(
        &mut self,
        asked: &[i64],
        answers: Option<HashMap<i64, Option<String>>>,
    ) -> Result<()> {
        self.meant.clear();
        let mut left_out = Vec::new();
        for &n in asked {
            let answer = answers.as_ref().map(|answers| answers.get(&n));
            if answer == Some(None) {
                if self.unanswered.insert(n) {
                    continue;
                }
                left_out.push(n.to_string());
            }
            self.unanswered.remove(&n);
            let why = answer.flatten().and_then(Option::as_deref);
            if let Some(verdict) = said::answered(&self.inbox, n, why)? {
                self.decide(n, verdict, Timestamp::now())?;
            }
        }
        if !left_out.is_empty() {
            eprintln!(
                "akasha: no answer whether it asks something of the secretary, so it is judged with the rest: item {}",
                left_out.join(", ")
            );
        }
        Ok(())
    }

    /// Notes which model judged the items.
    fn note_judge(&self, items: &[i64], of: Judged, by: Option<&str>) -> Result<()> {
        let Some(by) = by else {
            return Ok(());
        };
        (items.iter()).try_for_each(|&n| self.inbox.note_judge(n, of, by))
    }

    /// Writes a verdict down.
    fn decide(&mut self, n: i64, verdict: Verdict, at: Timestamp) -> Result<()> {
        if !self.inbox.decide(n, &verdict, at)? {
            return Ok(());
        }
        let Some(item) = self.inbox.item(n)? else {
            return Ok(());
        };
        if verdict.state == State::Now
            && let Some(conversation) = item.conversation.clone()
        {
            // Whoever spoke sees that it was heard before the agent has begun,
            // or when it will be, rather than a secretary that seems to think
            // and says nothing.
            let language = self.config.language().map(String::from);
            let now = Timestamp::now();
            let line = match item.said_to_secretary() {
                true => None,
                false => self.held_back(now)?,
            };
            let line = line.map_or_else(
                || Line::of(Doing::Thinking).text(language.as_deref()),
                |until| progress::held(language.as_deref(), until, &TimeZone::system(), now),
            );
            self.shown.heard(&conversation, line, Instant::now());
        }
        Ok(())
    }

    /// Has the conversations show what is done for them at the moment.
    fn show_lines(&mut self, running: &[Run]) {
        let mut lines = HashMap::new();
        for run in running {
            if let Job::Conversation { conversation, .. } = &run.job {
                let line = progress::left(&self.places, run.id);
                lines.insert(conversation.clone(), line);
            }
        }
        self.shown.follow(&lines, Instant::now());
    }

    /// Until when a turn for anything but the person's words to the
    /// secretary waits for a limit, as Wake holds it back.
    fn held_back(&self, now: Timestamp) -> Result<Option<Timestamp>> {
        let usage = self
            .records
            .usage(Whose::Secretary, self.config.models.secretary.kind)?;
        if let Some(until) = spent_until(usage.as_ref(), self.config.runs.share, now) {
            return Ok(Some(until));
        }
        let today = self.records.created_since(run::midnight())?;
        let limit = self.config.models.secretary.per_day;
        Ok(limit.filter(|&limit| today >= limit).map(|_| tomorrow()))
    }

    /// Which of the tasks are open. One that Tasks cannot tell about counts as
    /// open: a run for nothing costs less than work that is never woken.
    fn open_among(&mut self, tasks: impl Iterator<Item = i64>) -> HashSet<i64> {
        let mut open = HashSet::new();
        for task in tasks {
            let shown = self.change_task("show", json!({ "task": task.to_string() }));
            let is_open = match self.note("tasks", shown) {
                Some(shown) => shown.is_some_and(|shown| {
                    !matches!(shown["state"].as_str(), Some("done" | "dropped"))
                }),
                None => true,
            };
            if is_open {
                open.insert(task);
            }
        }
        open
    }

    fn open_tasks(&mut self) -> Result<Vec<(i64, String)>> {
        let answer = self.ask_tasks("list", json!({}))?;
        let tasks = answer["tasks"].as_array().into_iter().flatten();
        let mut there = self.outside.titles();
        let mut titled = |task: &Value| {
            let id = task["id"].as_i64()?;
            let title = task["title"].as_str().map(str::to_owned);
            Some((id, title.or_else(|| there.remove(&id))?))
        };
        Ok(tasks.filter_map(&mut titled).collect())
    }

    fn ask_tasks(&mut self, op: &str, request: Value) -> Result<Value> {
        let Value::Object(request) = request else {
            return Err(Error::Malformed("a request is an object".into()));
        };
        Ok(self.tasks.handle(op, request, Moment::current)?)
    }

    /// Adds a task of Akasha's own, which lives here: no run asks for it, so
    /// there is no way to a board.
    fn add_task(&mut self, request: Value) -> Result<Value> {
        let Value::Object(request) = request else {
            return Err(Error::Malformed("a request is an object".into()));
        };
        Ok(self.tasks.add_here(request, Moment::current)?)
    }

    /// As `ask_tasks`, unless somebody else changed the task meanwhile, who
    /// knows more.
    fn change_task(&mut self, op: &str, request: Value) -> Result<Option<Value>> {
        let Value::Object(request) = request else {
            return Err(Error::Malformed("a request is an object".into()));
        };
        match self.tasks.handle(op, request, Moment::current) {
            Ok(mut answer) => Ok(Some(answer["task"].take())),
            Err(
                TaskError::Held
                | TaskError::Stale
                | TaskError::HoldLost
                | TaskError::Closed
                | TaskError::UnknownTask,
            ) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    /// Has the task come up now, unless it is gone or over.
    fn make_due(&mut self, task: i64, note: &str) -> Result<bool> {
        let shown = self.change_task("show", json!({ "task": task.to_string() }))?;
        let Some(task) = shown else {
            return Ok(false);
        };
        if task["state"] == "due" {
            return Ok(true);
        }
        let request = json!({
            "task": task["ref"], "at": "now", "by": "akasha", "note": note,
        });
        Ok(self.change_task("edit", request)?.is_some())
    }

    fn is_held(&mut self, task: i64) -> Result<bool> {
        let shown = self.change_task("show", json!({ "task": task.to_string() }))?;
        Ok(shown.is_some_and(|task| task["state"] == "held"))
    }

    /// Has the tasks come up whose errands are over. One that is held is
    /// tried again: the run that holds it may not have seen the end.
    fn hand_back(&mut self) -> Result<()> {
        for errand in self.crew.untold()? {
            let over = crew::is_over(&self.places, errand.wish.task);
            let Some(over) = self.note("tasks", over) else {
                return Ok(());
            };
            let note = format!("{ERRAND}{}", errand.id);
            let told = over || {
                let due = self
                    .is_held(errand.wish.task)
                    .and_then(|held| Ok(!held && self.make_due(errand.wish.task, &note)?));
                self.note("tasks", due).unwrap_or(false)
            };
            if told {
                self.crew.told(errand.id)?;
            }
        }
        Ok(())
    }

    /// Starts the errands that may start, and drops those nobody needs.
    fn send_crew(&mut self, waiting: &mut Vec<Waiting>) -> Result<bool> {
        let now = Timestamp::now();
        let mut open = Vec::new();
        for errand in self.crew.open_ones()? {
            let over = crew::is_over(&self.places, errand.wish.task);
            let Some(over) = self.note("tasks", over) else {
                return Ok(false);
            };
            if !(over && self.crew.drop_errand(errand.id, now)?) {
                open.push(errand);
            }
        }
        let today = self.records.errands_since(run::midnight())?;
        let limits = self.config.models.crew.clone();
        // The crew is the person's own agent: what it spends, the person lacks.
        let spent = match &limits {
            Some(crew) => {
                let usage = self.records.usage(Whose::Crew, crew.kind)?;
                spent_until(usage.as_ref(), self.config.runs.share, now)
            }
            None => None,
        };
        let (start, others) = plan_errands(&open, limits.as_ref(), today, tomorrow(), spent);
        waiting.extend(others);
        let started = open.iter().filter(|errand| start.contains(&errand.id));
        for errand in started {
            let (errand, task) = (errand.id, errand.wish.task);
            let id = self.records.create(&Job::Errand { errand, task }, now)?;
            match self.crew.begin(errand, id, now)? {
                true => {
                    let command = run::command_of_crew(&self.places, id);
                    self.launch(id, command)?;
                }
                // It was stopped meanwhile.
                false => {
                    let stopped = Ended::with(Outcome::Stopped);
                    self.records.end(id, &stopped, now)?;
                }
            }
        }
        Ok(!start.is_empty())
    }

    /// Asks the person how to go on with the task. What the secretary asked
    /// them about it stays open.
    fn put_question(&mut self, reference: &str, hold: Option<&str>, question: &str) -> Result<()> {
        let mut request = json!({
            "task": reference, "question": question, "beside": "akasha", "by": "akasha",
        });
        if let Some(hold) = hold {
            request["hold"] = hold.into();
        }
        self.change_task("ask", request).map(drop)
    }

    /// Leaves the items to a task that asks the person about them.
    fn give_up(&mut self, items: &[i64], why: Option<&str>) -> Result<()> {
        let mut left = Vec::new();
        for &n in items {
            let Some(item) = self.inbox.item(n)? else {
                continue;
            };
            // Only who spoke to the secretary waits for its answer.
            let told = item.said_to_secretary();
            if let Some(conversation) = item.conversation.clone().filter(|_| told) {
                let key = format!("stuck-{n}");
                let language = self.config.language().map(String::from);
                let tells = self.tells.clone();
                std::thread::spawn(move || {
                    tells.stuck(&conversation, language.as_deref(), &key);
                });
            }
            // One that is left to a task already needs no second one.
            match item.task.filter(|&task| self.is_open(task)) {
                Some(task) => self.inbox.give_up(&[n], task, Timestamp::now())?,
                None => left.push(item),
            }
        }
        let Some(first) = left.first() else {
            return Ok(());
        };
        let numbers: Vec<i64> = left.iter().map(|item| item.n).collect();
        let sources: BTreeSet<&str> = left
            .iter()
            .map(|item| item.change.source.as_str())
            .collect();
        let sources: Vec<&str> = sources.into_iter().collect();
        let added = self.add_task(
            json!({
                "title": format!("Could not handle what arrived from {}", sources.join(", ")),
                "why": "It arrived, and every run that was to handle it failed. A run for this task finds it with `akasha inbox`.",
                "next": "Handle it as the person says",
                "by": "akasha",
                "key": format!("give-up-{}", first.n),
            }),
        )?;
        let task = &added["task"];
        let question = format!(
            "{} Should it try again, leave it, or go about it in another way?",
            why.unwrap_or("Akasha tried several times to handle this and stopped trying.")
        );
        self.put_question(task["ref"].as_str().unwrap_or(""), None, &question)?;
        let id = task["id"].as_i64().unwrap_or_default();
        self.inbox.give_up(&numbers, id, Timestamp::now())
    }

    /// Clears away what the person let pass for tasks that ended since.
    fn end_granted(&mut self) -> Result<()> {
        for one in self.consent.granted()? {
            let endings = self.tasks.endings(one.task).map_err(Into::into);
            if let Some(endings) = self.note("tasks", endings)
                && endings != Some(one.endings)
            {
                self.consent.take_back(one.id)?;
            }
        }
        Ok(())
    }

    fn is_open(&mut self, task: i64) -> bool {
        let shown = self.ask_tasks("show", json!({ "task": task.to_string() }));
        shown
            .is_ok_and(|shown| !matches!(shown["task"]["state"].as_str(), Some("done" | "dropped")))
    }

    /// Looks after the clerks: has those leave that are of no use any more or
    /// were idle above the least, and clears away after those that are gone.
    fn tend(&mut self) -> Result<()> {
        let stamp = run::stamp(&self.places);
        let dream = self.records.dreams()?;
        let dreamt = dream
            .map(|task| self.records.ended_last(task))
            .transpose()?;
        let dreamt = day_began(dreamt.flatten(), run::midnight());
        if let Some(accounts) = self.outside.names() {
            self.heed(accounts, Timestamp::now());
        }
        let mut idle = Vec::new();
        let mut staying = 0;
        for one in self.records.clerks()? {
            if self.exited.contains(&one.run) || !one.process.runs() {
                self.clear_away(&one)?;
                continue;
            }
            // An agent learns of Gate's tools when its session begins.
            let leads_nowhere = self.outside.up().is_some() && !self.records.has_way(one.run)?;
            let stale = one.stamp != stamp
                || one.begun < dreamt
                || one.begun < self.accounts_since
                || leads_nowhere;
            if one.leaves || (stale && self.records.leave(one.run)?) {
                continue;
            }
            staying += 1;
            if one.next.is_none() {
                idle.push(one);
            }
        }
        // Those that were not used for the longest time come first.
        let now = Timestamp::now();
        for one in idle {
            if staying <= self.config.clerks.min {
                break;
            }
            if after(one.since, self.config.clerks.idle) <= now && self.records.leave(one.run)? {
                staying -= 1;
            }
        }
        Ok(())
    }

    /// Notes which accounts there are.
    fn heed(&mut self, accounts: Vec<(String, String)>, now: Timestamp) {
        let known = self.accounts.replace(accounts);
        if known.is_some() && known != self.accounts {
            self.accounts_since = now;
        }
    }

    /// Follows up the end of a clerk. A turn it was handed and did not begin
    /// gets a clerk of its own, which holds what this one held.
    fn clear_away(&mut self, one: &Clerk) -> Result<()> {
        let handed = one.next.map(|next| self.records.run(next)).transpose()?;
        let handed = handed.flatten().filter(|run| run.ended.is_none());
        let begun = handed.as_ref().is_some_and(|run| run.process.is_some());
        if let Some(run) = &handed
            && begun
        {
            // First, as what it wants the crew to do lies in the folder of
            // the process.
            self.ended(run)?;
        }
        run::clean_up(&self.places, one.run)?;
        self.records.forget_clerk(one.run, Timestamp::now())?;
        self.exited.remove(&one.run);
        let home = self.records.run(one.run)?.and_then(|run| run.ended);
        let settled = self
            .records
            .unsettled()?
            .iter()
            .all(|run| run.id != one.run);
        if settled && home.is_some_and(|(_, ended)| went_well(&ended)) {
            let _ = std::fs::remove_dir_all(self.places.run(one.run));
        }
        if let Some(run) = handed
            && !begun
        {
            self.records.pass_holds(one.run, run.id)?;
            self.start_process(run.id)?;
        }
        Ok(())
    }

    /// The clerks as the rules see them, of which those that are gone let go
    /// of their flows. One in its first turn has no entry of its own yet.
    fn clerks(&self, running: &[Run]) -> Result<Vec<wake::Clerk>> {
        let stamp = run::stamp(&self.places);
        let standing = self.records.clerks()?;
        let mut clerks: Vec<wake::Clerk> = standing
            .iter()
            .map(|one| wake::Clerk {
                id: one.run,
                busy: one.next.is_some() || one.leaves || one.stamp != stamp,
                holds: Vec::new(),
            })
            .collect();
        let known = |id: i64| {
            standing
                .iter()
                .any(|one| one.run == id || one.next == Some(id))
        };
        for run in running {
            if run.job.is_clerks() && !known(run.id) {
                clerks.push(wake::Clerk {
                    id: run.id,
                    busy: true,
                    holds: Vec::new(),
                });
            }
        }
        let alive: Vec<i64> = clerks.iter().map(|clerk| clerk.id).collect();
        self.records.release_holds(&alive)?;
        for (flow, holder) in self.records.holds()? {
            if let Some(clerk) = clerks.iter_mut().find(|clerk| clerk.id == holder) {
                clerk.holds.push(flow);
            }
        }
        Ok(clerks)
    }

    fn situation(&mut self, running: &[Run]) -> Result<Situation> {
        let usage = self
            .records
            .usage(Whose::Secretary, self.config.models.secretary.kind)?;
        let mut situation = Situation {
            untold: self.untold()?,
            dream: self.records.dreams()?,
            spent: spent_until(usage.as_ref(), self.config.runs.share, Timestamp::now()),
            items: self.inbox.waiting()?,
            due: self.due.clone(),
            tasks_ended: HashMap::new(),
            clerks: self.clerks(running)?,
            most_clerks: self.config.clerks.max,
            working_on: HashSet::new(),
            today: self.records.created_since(run::midnight())?,
            per_day: self.config.models.secretary.per_day,
            tomorrow: tomorrow(),
            later: self.config.triage.later,
            zone: TimeZone::system(),
            kept_out: self.kept_out()?,
        };
        for run in running {
            if let Job::Task { task, .. } = run.job {
                situation.working_on.insert(task);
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

    /// The reports that wait to be told, each in the conversation its flow
    /// was last spoken in. One whose flow can be told nowhere any more goes
    /// to the Desk.
    fn untold(&mut self) -> Result<Vec<Untold>> {
        let listed = self.ask_tasks("list", json!({ "untold": true, "limit": 1000 }));
        let Some(listed) = self.note("tasks", listed) else {
            return Ok(Vec::new());
        };
        let mut untold = Vec::new();
        for task in listed["tasks"].as_array().into_iter().flatten() {
            let id = task["id"].as_i64();
            let flow = task["flow"].as_str();
            let last = task["untold"].as_array().and_then(|untold| untold.last());
            let report = last.and_then(|report| report["id"].as_str());
            let (Some(id), Some(flow), Some(report)) = (id, flow, report) else {
                continue;
            };
            match self.inbox.conversation_of(flow)? {
                Some(conversation) => untold.push(Untold {
                    task: id,
                    report: report.into(),
                    flow: flow.into(),
                    conversation,
                }),
                None => self.mark_told(report, false)?,
            }
        }
        Ok(untold)
    }

    /// Marks the reports told up to `report`, the last of them seen, or puts
    /// them on the Desk when they were not.
    fn mark_told(&mut self, report: &str, told: bool) -> Result<()> {
        let request = json!({ "task": report, "by": "akasha", "unreached": !told });
        let Value::Object(request) = request else {
            unreachable!("an object");
        };
        match self.tasks.handle("told", request, Moment::current) {
            Ok(_) | Err(TaskError::UnknownReport | TaskError::UnknownTask) => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    /// Adds the task to dream every night, once: what the person did with it
    /// afterwards, moving or ending it, stands.
    fn plant_dream(&mut self) -> Result<()> {
        let now = ZonedDateTime::now();
        let night = next_reading(now.timestamp(), DREAM_AT, now.time_zone());
        let night = night.to_zoned_datetime(now.time_zone().clone());
        let added = self.add_task(
            json!({
                "title": "Dream",
                "why": "Memories link up better across a day than within one turn, and the person's corrections should not be needed twice.",
                "next": "Do what the section \"When you dream\" of your skill says, then end the task as done.",
                "at": night.strftime("%Y-%m-%dT%H:%M").to_string(),
                "every": "day",
                "by": "akasha",
                "key": "akasha-dream",
            }),
        )?;
        let task = added["task"]["id"].as_i64();
        let task = task.ok_or_else(|| Error::Malformed("an added task has a number".into()))?;
        self.records.dream_in(task)
    }

    /// Until when nothing starts because the agent is kept from working. A new
    /// start of this program ends that, as what was wrong may be over.
    fn kept_out(&self) -> Result<Option<KeptOut>> {
        let Some(out) = self.unable_secretary()? else {
            return Ok(None);
        };
        Ok((out.last >= self.report.since).then(|| KeptOut {
            signed_out: out.code == Error::SignedOut.code(),
            until: after(out.last, KEPT_OUT),
        }))
    }

    /// What keeps the secretary from working, when trying again soon does not
    /// change it.
    fn unable_secretary(&self) -> Result<Option<Unable>> {
        standing::forget_over(&self.places, &self.config, &self.records)?;
        let all = standing::unable(&self.places, &self.config, &self.records)?;
        let mut all = all.into_iter();
        Ok(all.find(|one| one.who == standing::SECRETARY && standing::lasts(&one.code)))
    }

    /// Tells the conversations in which the person waits for an answer that
    /// the secretary cannot work, once for each time it is kept from that.
    /// Returns when to try again.
    fn tell_unable(&mut self, waiting: &[Waiting]) -> Result<Option<Timestamp>> {
        let Some(unable) = self.unable_secretary()? else {
            self.told_unable.clear();
            return Ok(None);
        };
        let now = Timestamp::now();
        let held = |name: &str| {
            waiting.iter().any(|one| {
                one.conversation.as_deref() == Some(name)
                    && matches!(one.why, Some(Why::SignedOut | Why::Unable))
            })
        };
        let mut waits = HashSet::new();
        for one in self.inbox.waiting()? {
            let Some(name) = one.conversation.filter(|name| held(name)) else {
                continue;
            };
            if !one.said_to_secretary {
                continue;
            }
            waits.insert(name.clone());
            let since = unable.since;
            let first = Telling {
                since,
                tries: 0,
                again: None,
            };
            let telling = match self.told_unable.entry(name.clone()) {
                Entry::Vacant(new) => new.insert(first),
                Entry::Occupied(known) if known.get().since != since => {
                    let telling = known.into_mut();
                    *telling = first;
                    telling
                }
                Entry::Occupied(known) => match known.get().again {
                    Some(at) if at <= now => known.into_mut(),
                    _ => continue,
                },
            };
            telling.again = None;
            let (at, tries) = (since.as_millisecond(), telling.tries);
            let key = format!("unable-{at}-{tries}-{name}");
            let arrival = self.inbox.item(one.n)?.and_then(|item| item.change.arrival);
            let is_direct = arrival.is_some_and(|arrival| arrival["direct"] == true);
            let link = is_direct.then(|| format!("{}/now", self.config.web.origin()));
            let language = self.config.language().map(String::from);
            let (events, tells) = (self.events.clone(), self.tells.clone());
            std::thread::spawn(move || {
                let told = tells.unable(&name, link.as_deref(), language.as_deref(), &key);
                let _ = events.blocking_send(Event::ToldUnable(name, since, told));
            });
        }
        // Nobody is left to tell where the message was erased meanwhile.
        let tellings = self.told_unable.iter();
        let waits = tellings.filter(|(name, _)| waits.contains(*name));
        Ok(waits.filter_map(|(_, one)| one.again).min())
    }

    /// Follows up the runs that ended, and returns the others.
    fn settle(&mut self) -> Result<Vec<Run>> {
        let mut running = Vec::new();
        for run in self.records.unsettled()? {
            let Some((_, ended)) = self.ended(&run)? else {
                running.push(run);
                continue;
            };
            let followed = self.follow(&run, &ended);
            if self.note("follow_up", followed).is_none() {
                running.push(run);
                continue;
            }
            self.records.settle(run.id)?;
            self.exited.remove(&run.id);
            let stays = self.records.clerk(run.id)?.is_some();
            if went_well(&ended) && !stays {
                let _ = std::fs::remove_dir_all(self.places.run(run.id));
            }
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
        let _ = run::clean_up(&self.places, run.id);
        let died = Ended::with(Outcome::Died);
        self.records.end(run.id, &died, Timestamp::now())?;
        // It may have written its own end before it went.
        Ok(self.records.run(run.id)?.and_then(|run| run.ended))
    }

    fn follow(&mut self, run: &Run, ended: &Ended) -> Result<()> {
        let now = Timestamp::now();
        if let Job::Errand { errand, .. } = run.job {
            return self.crew.end(errand, run.id, ended, now);
        }
        // A clerk keeps what it was started with.
        if self.records.clerk(run.id)?.is_none() {
            run::clean_up(&self.places, run.id)?;
        }
        let orders = run::orders(&self.places, run.id);
        let mut others = self.records.is_by_others(run.id)?;
        let wanted = crew::read_orders(&orders);
        for order in &wanted {
            if let Order::Add(wish) = order {
                others = others || self.others_wrote(wish.task)?;
            }
        }
        self.crew.take(run.id, others, &wanted, now)?;
        let _ = std::fs::remove_file(orders);
        // The clerk was told to tell them. One that could not reach the agent
        // has to try again; what a turn that went wrong may not have told
        // goes to the Desk, rather than being told a second time.
        if let Job::Conversation { reports, .. } = &run.job
            && !ended.kept_out()
        {
            for report in reports {
                self.mark_told(report, ended.outcome == Outcome::Finished)?;
            }
        }
        let refused = ended.refused > 0 && ended.outcome != Outcome::Finished;
        if let Job::Task { task, hold, .. } = &run.job {
            self.follow_task(*task, hold, run.id, ended)?;
        }
        let items = run.job.items();
        // Trying again would end at the same refusal.
        if refused && !items.is_empty() && !matches!(run.job, Job::Task { .. }) {
            return self.give_up(items, Some(&refusal(run.id)));
        }
        let how = match ended.outcome {
            Outcome::Finished => Settled::Done,
            _ if ended.kept_out() => Settled::Untried,
            _ => Settled::Again,
        };
        self.inbox.settle(run.id, how, now)
    }

    /// A run ends its own hold. This is for one that did not.
    fn follow_task(&mut self, task: i64, hold: &str, id: i64, ended: &Ended) -> Result<()> {
        let show = json!({ "task": task.to_string() });
        let Some(task) = self.change_task("show", show)? else {
            return Ok(());
        };
        if task["state"] != "held" || task["hold"]["id"] != *hold {
            return Ok(());
        }
        let reference = task["ref"].as_str().unwrap_or_default();
        if ended.refused > 0 {
            return self.put_question(reference, Some(hold), &refusal(id));
        }
        let note = format!("Run {id} ended without finishing: {}", reason(ended));
        let request = json!({
            "task": reference, "hold": hold, "again": true, "by": "akasha", "note": note,
        });
        self.change_task("release", request).map(drop)
    }

    /// Holds the task and starts a run for it. Held before it starts, a run
    /// that dies before its first command counts as an attempt too.
    fn start_task(&mut self, due: &Due, limits: &Runs) -> Result<bool> {
        let span = limits.limit.saturating_add(MARGIN);
        let request = json!({
            "task": due.reference,
            "until": format!("+{}m", span.as_secs().div_ceil(60)),
            "by": "akasha",
            "key": format!("akasha-hold-{}", due.id),
        });
        let held = self.change_task("hold", request);
        let Some(Some(task)) = self.note("tasks", held) else {
            return Ok(false);
        };
        let Some(hold) = task["hold"]["id"].as_str().map(String::from) else {
            return Ok(false);
        };
        let passed = match task["flow"].as_str() {
            Some(flow) => self.pass_words_on(flow, due.task),
            None => Ok(()),
        };
        self.note("consent", passed);
        let task = due.task;
        let items = self.inbox.of_task(task)?;
        self.start(&Job::Task { task, hold, items }, None, &[])
    }

    /// Lets what is done for the task rest on what the person said where it
    /// came from.
    fn pass_words_on(&mut self, flow: &str, task: i64) -> Result<()> {
        if let Some(conversation) = self.inbox.conversation_of(flow)? {
            let from = consent::subject_of(&conversation);
            let to = format!("task:{task}");
            self.consent.pass_on(&from, &to, Timestamp::now())?;
        }
        Ok(())
    }

    fn sources(&self, items: &[i64]) -> Result<Vec<String>> {
        let mut sources = BTreeSet::new();
        for &n in items {
            sources.extend(self.inbox.item(n)?.map(|item| item.change.source));
        }
        Ok(sources.into_iter().collect())
    }

    /// Starts the run, as a turn of the clerk in the seat where it is one.
    fn start(&mut self, job: &Job, seat: Seat, flows: &[String]) -> Result<bool> {
        let now = Timestamp::now();
        let others = self.is_by_others(job, seat)?;
        let id = self.inbox.transaction(|| {
            // Nothing is started for an item that is gone. What took its
            // place is judged first.
            if matches!(job, Job::Items { .. }) && !self.inbox.all_wait(job.items())? {
                return Ok(None);
            }
            let id = self.records.create(job, now)?;
            if others {
                self.records.rests_on_others(id)?;
            }
            self.inbox.take(job.items(), id, now)?;
            Ok(Some(id))
        })?;
        let Some(id) = id else {
            return Ok(false);
        };
        let opened = self.outside.open_way(&self.places, &self.records, id, job);
        self.note("gate_opening", opened);
        if job.is_clerks() {
            let stamp = run::stamp(&self.places);
            if let Some(clerk) = seat
                && self.records.hand_over(id, clerk, &stamp)?
            {
                self.records.hold(flows, clerk)?;
                return Ok(true);
            }
            // A new clerk, also where the one in the seat left meanwhile.
            self.records.hold(flows, id)?;
        }
        self.start_process(id)?;
        Ok(true)
    }

    fn start_process(&mut self, id: i64) -> Result<()> {
        let command = temporary()
            .and_then(|outer| run::command(&self.places, &self.config, id, &outer.keep()));
        self.launch(id, command)
    }

    /// Whether the job hands the secretary words that are neither the
    /// person's nor its own. Work they led to keeps that through its task.
    fn is_by_others(&mut self, job: &Job, seat: Seat) -> Result<bool> {
        let mut items = Vec::new();
        for &n in job.items() {
            items.extend(self.inbox.item(n)?);
        }
        if job.is_clerks() {
            // A clerk is handed what came before them as well.
            items.extend(self.inbox.before(&items)?);
        }
        if items.iter().any(Item::is_by_others) {
            return Ok(true);
        }
        // The session goes on and still knows what was said before.
        match job {
            Job::Task { task, .. } => {
                Ok(self.records.has_heard_others(&job.subject())? || self.others_wrote(*task)?)
            }
            _ => match seat {
                Some(clerk) => self.records.clerk_heard_others(clerk),
                None => Ok(false),
            },
        }
    }

    /// Whether the task can hold what somebody else's words led to.
    fn others_wrote(&mut self, task: i64) -> Result<bool> {
        let show = json!({ "task": task.to_string(), "log": LOG });
        // What cannot be traced could be anybody's.
        let Ok(shown) = self.ask_tasks("show", show) else {
            return Ok(true);
        };
        // Whoever can write on the board can.
        if shown["log_more"] == true || shown["task"]["item"].is_object() {
            return Ok(true);
        }
        for entry in shown["log"].as_array().into_iter().flatten() {
            let at = entry["at"].as_str().and_then(|at| at.parse().ok());
            if !says_nothing(entry)
                && let Some(at) = at
                && self
                    .records
                    .others_wrote(task, at, !entry["hold"].is_null())?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn launch(&mut self, id: i64, command: Result<std::process::Command>) -> Result<()> {
        let child = command.and_then(|command| Ok(tokio::process::Command::from(command).spawn()?));
        let error = child.as_ref().err().map(code);
        match self.note("run", child) {
            Some(mut child) => {
                let events = self.events.clone();
                tokio::spawn(async move {
                    let _ = child.wait().await;
                    let _ = events.send(Event::Ended(id)).await;
                });
            }
            None => {
                let failed = Ended {
                    error,
                    ..Ended::with(Outcome::Failed)
                };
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

    /// Counts what waits for the person, and tells them of what cannot wait,
    /// and once when something else begins to that they do not learn of where
    /// they asked for it.
    fn tell_waiting(&mut self, now: Timestamp) {
        let Some(waits) = self.waits(now) else {
            return;
        };
        let names: Vec<String> = waits.iter().map(|one| one.id.clone()).collect();
        let kept = self.reports.keep_asked(&names);
        self.note("reports", kept);
        self.report.questions = Some(waits.iter().filter(|one| one.asks).count());
        if !self.calling {
            self.call(&waits, now);
        }
        if self.telling {
            return;
        }
        // A report asks about the rest.
        let rest = match self.config.reports.at.is_empty() {
            true => {
                let soon = self.cannot_wait_until(now);
                let view = self.attention.view(&waits, now, soon);
                match self.note("attention", view) {
                    Some(view) => view.rest,
                    None => return,
                }
            }
            false => 0,
        };
        let told = self.consent.waiting_told();
        match (self.note("consent", told), rest) {
            (Some(None), 1..) => self.tell_that_it_waits(),
            (Some(Some(mark)), 0) => self.take_back(&mark),
            _ => (),
        }
    }

    fn waits(&mut self, now: Timestamp) -> Option<Vec<Waits>> {
        let open = self.ask_tasks("list", json!({ "limit": u32::MAX }));
        let open = self.note("tasks", open)?;
        let reported = self.tasks.unread(now).map_err(Error::from);
        let reported = self.note("tasks", reported)?;
        let questions = self.crew.questions();
        let questions = self.note("crew_errands", questions)?;
        let errands = self.crew.open_ones();
        let errands = self.note("crew_errands", errands)?;
        let actions = self.consent.waiting(now);
        let actions = self.note("consent", actions)?;
        let heard = self.consent.told_in_private();
        let heard = self.note("consent", heard)?;
        let signed_out = self.consent.signed_out();
        let signed_out = self.note("consent", signed_out)?;
        let silent = self.consent.silent();
        let silent = self.note("consent", silent)?;
        let report = self.reports.last(reports::Kind::Report);
        let report = self.note("reports", report)?;
        let found = Found {
            report,
            open: open["tasks"].as_array().cloned().unwrap_or_default(),
            reported,
            actions,
            heard,
            questions,
            errands,
            signed_out,
            silent,
        };
        Some(found.waits())
    }

    fn cannot_wait_until(&self, now: Timestamp) -> Timestamp {
        reports::cannot_wait_until(&self.config.reports, now, &TimeZone::system())
    }

    /// Writes what is due of the reports and daily reports. Returns when the
    /// next is.
    fn write_reports(&mut self, now: Timestamp) -> Option<Timestamp> {
        let (times, zone) = (self.config.reports.clone(), TimeZone::system());
        for kind in reports::Kind::ALL {
            let due = self.reports.due(kind, &times, now, &zone);
            if let Some(Some(planned)) = self.note("reports", due) {
                let written = self.write_report(kind, planned, now, &zone);
                self.note("reports", written);
            }
        }
        let next = reports::upcoming(&times, now, &zone);
        next.first().map(|(_, at)| *at)
    }

    fn write_report(
        &mut self,
        kind: reports::Kind,
        planned: Timestamp,
        now: Timestamp,
        zone: &TimeZone,
    ) -> Result<()> {
        // What stands in the way is noted there.
        let Some(waits) = self.waits(now) else {
            return Ok(());
        };
        let since = self.reports.since(kind, planned, zone)?;
        // Nobody asked for what Akasha does for itself.
        let dream = self.records.dreams()?;
        let mut done = self.tasks.done_since(since)?;
        done.retain(|(task, _)| Some(*task) != dream);
        let open = self.ask_tasks("list", json!({ "limit": u32::MAX }))?;
        let open = open["tasks"].as_array().into_iter().flatten();
        let planned_then = open.filter_map(|task| {
            let at = task["at"].as_str()?.parse().ok()?;
            Some((task["id"].as_i64()?, at))
        });
        let asked: Vec<Waits> = waits.into_iter().filter(|one| one.asks).collect();
        let facts = Facts {
            done,
            planned: planned_then
                .filter(|(task, _)| Some(*task) != dream)
                .collect(),
            tasks: asked
                .iter()
                .filter_map(|one| Some((one.id.clone(), one.task?)))
                .collect(),
            waits: asked.into_iter().map(|one| one.id).collect(),
        };
        self.reports.write(kind, planned, &facts, now, zone)?;
        Ok(())
    }

    /// Asks the secretary for words to what was just written. What keeps it
    /// from answering is found out first, and then the report goes without.
    fn word_reports(&mut self, now: Timestamp) -> Result<()> {
        for one in self.reports.to_be_worded()? {
            if self.wording.contains(&one.id) {
                continue;
            }
            if let Some(code) = self.leaves_unworded(&one, now)? {
                self.reports.word(one.id, Err(code))?;
                continue;
            }
            let sources = self.sources_of_report(&one)?;
            let seen = sources.iter().map(|source| source.record.clone()).collect();
            if sources.is_empty() {
                self.reports.word(one.id, Ok(&[]))?;
                continue;
            }
            // Here and not in the thread, as runs are started by a count that
            // was read a moment before.
            let secretary = &self.config.models.secretary;
            if !ask::count(&self.records, secretary, Role::Secretary)? {
                self.reports.word(one.id, Err("daily_limit"))?;
                continue;
            }
            let here = now.to_zoned_datetime(TimeZone::system());
            let question = words::question(one.kind, &here, self.config.language(), &sources);
            self.wording.insert(one.id);
            let (places, config) = (self.places.clone(), self.config.clone());
            let (events, ask) = (self.events.clone(), self.words.clone());
            std::thread::spawn(move || {
                let said = match ask(&places, &config, &question) {
                    Ok(answer) => words::read(&answer, &sources)
                        .ok_or_else(|| "not_by_the_records".to_owned()),
                    Err(error) => Err(code(&error)),
                };
                let _ = events.blocking_send(Event::Worded(one.id, seen, said));
            });
        }
        Ok(())
    }

    /// Why the secretary is not asked for words to it, if it is not.
    fn leaves_unworded(&self, one: &Written, now: Timestamp) -> Result<Option<&'static str>> {
        if one.is_read {
            return Ok(Some(reports::READ_ALREADY));
        }
        if now.duration_since(one.at) > TO_WORD {
            return Ok(Some("too_late"));
        }
        if let Some(out) = self.kept_out()?.filter(|out| out.until > now) {
            return Ok(Some(match out.signed_out {
                true => "signed_out",
                false => "unable",
            }));
        }
        let used = self.records.created_since(run::midnight())?;
        let limit = self.config.models.secretary.per_day;
        if limit.is_some_and(|limit| used >= limit) {
            return Ok(Some("daily_limit"));
        }
        Ok(self.held_back(now)?.map(|_| "usage_share"))
    }

    /// The tasks it tells of, with what the secretary wrote into them.
    fn sources_of_report(&mut self, one: &Written) -> Result<Vec<Source>> {
        let body = &one.body;
        let steps = |why: &'static str, of: &[Step]| {
            let of = of
                .iter()
                .map(move |step| (why, step.task, Some(step.at), None));
            of.collect::<Vec<_>>()
        };
        let asked = |why: &'static str, of: &[String]| {
            let of = of.iter().filter_map(move |id| {
                let asked = id.strip_prefix("question:")?;
                let (task, _) = asked.split_once('.')?;
                Some((why, task.parse().ok()?, None, Some(asked.to_owned())))
            });
            of.collect::<Vec<_>>()
        };
        let (told, done) = body.done.iter().partition::<Vec<Step>, _>(|step| step.seen);
        let all = [
            steps("done", &done),
            asked("waits for an answer", &body.waits),
            asked("still waits for an answer", &body.carried),
            steps("comes tomorrow", &body.tomorrow),
            steps("comes later", &body.ahead),
            steps("done, as the last report told", &told),
        ];
        let there = self.outside.titles();
        let mut sources = Vec::new();
        for (why, task, at, asked) in all.into_iter().flatten().take(SOURCES) {
            let Some(mut shown) = self.shown(task)? else {
                continue;
            };
            // It was answered since, or asks something else.
            if asked.is_some_and(|asked| shown["task"]["asked"]["id"] != asked) {
                continue;
            }
            // The board keeps the title, and may not have been read yet.
            if shown["task"]["title"].is_null() {
                shown["task"]["title"] = json!(there.get(&task));
            }
            let shown = shown_to_word(&shown, why, at);
            let says = ["title", "for", "report", "question"];
            if says.iter().all(|field| shown[*field].is_null()) {
                continue;
            }
            sources.push(Source {
                record: Record {
                    kind: "task".into(),
                    id: task,
                },
                shown,
            });
        }
        Ok(sources)
    }

    /// The task with its history, unless it was erased.
    fn shown(&mut self, task: i64) -> Result<Option<Value>> {
        let show = json!({ "task": task.to_string(), "log": LOG });
        match self.ask_tasks("show", show) {
            Ok(shown) => Ok(Some(shown)),
            Err(Error::Component { code, .. }) if code == "unknown_task" => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Removes the words again if one of these tasks was erased while they were
    /// written. Whoever erases one looks for words only after it is gone, so
    /// that either of the two finds them.
    fn take_back_words(&mut self, report: i64, seen: &[Record]) -> Result<()> {
        if self.is_any_gone(seen)? {
            self.reports.erase(report)?;
        }
        Ok(())
    }

    fn is_any_gone(&mut self, seen: &[Record]) -> Result<bool> {
        for record in seen {
            if self.shown(record.id)?.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// What is to be done next about the message that tells of reports.
    fn step_reports(&mut self, now: Timestamp) -> Result<attention::Step> {
        let written = self.reports.latest(LATEST_REPORTS)?;
        let link = self.config.web.origin();
        let words =
            |kinds: &[reports::Kind]| outside::written(kinds, &link, self.config.language());
        let (times, zone) = (&self.config.reports, TimeZone::system());
        let is_worded = !written.iter().any(Written::is_to_be_worded);
        let is_to_come =
            |after| Ok(!is_worded || self.reports.is_more_to_come(after, times, &zone)?);
        self.attention
            .step_reports(&written, is_to_come, now, words)
    }

    /// Does one thing about the messages that tell of what cannot wait and of
    /// reports. What became of it is heard, and then the next is looked for.
    fn call(&mut self, waits: &[Waits], now: Timestamp) {
        let link = self.config.web.origin();
        let here = now.to_zoned_datetime(TimeZone::system());
        let words =
            |count, first| outside::urgent((count, first), &here, &link, self.config.language());
        let soon = self.cannot_wait_until(now);
        let step = self.attention.step(waits, now, soon, words);
        let (of, step) = match self.note("attention", step) {
            None => return,
            Some(attention::Step::Nothing) => {
                let step = self.step_reports(now);
                match self.note("attention", step) {
                    None | Some(attention::Step::Nothing) => return,
                    Some(step) => (Topic::Reports, step),
                }
            }
            Some(step) => (Topic::Pressing, step),
        };
        self.calling = true;
        let (events, tells) = (self.events.clone(), self.tells.clone());
        std::thread::spawn(move || {
            let called = match step {
                attention::Step::Nothing => return,
                attention::Step::Tell {
                    key,
                    text,
                    may_be_out,
                } => {
                    let told = tells.interrupts(&text, &key, may_be_out);
                    if matches!(told, None | Some(Posting::Later | Posting::Not)) {
                        std::thread::sleep(AGAIN);
                    }
                    told.map_or(Called::Unsent, Called::Told)
                }
                attention::Step::Reword { mark, text } => {
                    let posted = serde_json::from_str(&mark);
                    let changing = posted.map(|posted| tells.rewords(&posted, &text));
                    Called::Reworded(changing.unwrap_or(Changing::Done), text)
                }
                attention::Step::TakeBack { mark } => {
                    let posted = serde_json::from_str(&mark);
                    let changing = posted.map(|posted| tells.takes_back(&posted));
                    Called::TakenBack(changing.unwrap_or(Changing::Done), mark)
                }
            };
            let _ = events.blocking_send(Event::Called(of, called));
        });
    }

    fn tell_that_it_waits(&mut self) {
        self.telling = true;
        let link = self.config.web.origin();
        let language = self.config.language().map(String::from);
        let (events, tells) = (self.events.clone(), self.tells.clone());
        std::thread::spawn(move || {
            let told = tells.waits(&link, language.as_deref());
            if matches!(told, Posting::Later | Posting::Not) {
                std::thread::sleep(AGAIN);
            }
            let _ = events.blocking_send(Event::Told(told));
        });
    }

    /// Takes back what told the person that something waits, as nothing does
    /// any more.
    fn take_back(&mut self, mark: &str) {
        self.telling = true;
        let posted: Option<Posted> = serde_json::from_str(mark).ok();
        let (events, tells) = (self.events.clone(), self.tells.clone());
        std::thread::spawn(move || {
            // One that cannot be reached is left standing after a while: the
            // next thing that waits has to be told.
            for _ in 0..TRIES {
                let posted = posted.as_ref();
                if posted.is_none_or(|posted| tells.takes_back(posted) == Changing::Done) {
                    break;
                }
                std::thread::sleep(AGAIN);
            }
            let _ = events.blocking_send(Event::TakenBack);
        });
    }

    /// Has the conversations told of what was asked for in them and waits for
    /// the person, or settled. Returns when to try again.
    fn tell_conversations(&mut self, now: Timestamp) -> Option<Timestamp> {
        // The end of that is heard.
        if self.noticing {
            return None;
        }
        let notices = self.consent.notices(now);
        let mut notices = self.note("consent", notices)?;
        let later = &mut self.notice_later;
        later.retain(|id, at| *at > now && notices.iter().any(|one| one.action == *id));
        notices.retain(|one| !later.contains_key(&one.action));
        if notices.is_empty() {
            return later.values().min().copied();
        }
        self.noticing = true;
        let link = self.config.web.origin();
        let language = self.config.language().map(String::from);
        let (events, tells) = (self.events.clone(), self.tells.clone());
        std::thread::spawn(move || {
            let tell = |notice: Notice| {
                let language = language.as_deref();
                let noticed = match &notice.stands {
                    Stands::Untold { .. } => Noticed::Asked(tells.asks(&notice, &link, language)),
                    Stands::Settled { message, came } => {
                        let posted = serde_json::from_str(message).ok();
                        Noticed::Settled(posted.map_or(Settling::Told, |posted| {
                            tells.settles(&notice, *came, &posted, language)
                        }))
                    }
                };
                (notice, noticed)
            };
            let told = notices.into_iter().map(tell).collect();
            let _ = events.blocking_send(Event::Noticed(told));
        });
        None
    }

    /// Once an hour, removes what is older than it is kept.
    fn clean(&mut self) -> Result<()> {
        let now = Timestamp::now();
        if self
            .cleaned
            .is_some_and(|at| now.duration_since(at) < SignedDuration::from_hours(1))
        {
            return Ok(());
        }
        self.cleaned = Some(now);
        self.inbox.forget_old(now)?;
        Journal::open(&self.places)?.forget_old(now)?;
        self.crew.forget_old(now)?;
        self.attention.forget_old(now)?;
        self.consent.forget(now - KEEP_CONSENT)?;
        let old = |entry: &std::fs::DirEntry| {
            let modified = entry.metadata().and_then(|meta| meta.modified());
            modified.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEEP))
        };
        let entries = std::fs::read_dir(self.places.runs()).into_iter().flatten();
        for entry in entries.flatten().filter(old) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
        Ok(())
    }
}

/// Since when a clerk's session is of the day. The dream leaves memories and
/// skills changed, so a session begun before it ended is begun anew; where
/// none ended since the day before, the new day stands in for it.
fn day_began(dreamt: Option<Timestamp>, midnight: Timestamp) -> Timestamp {
    let day_before = midnight.checked_sub(SignedDuration::from_hours(24));
    match (dreamt, day_before) {
        (Some(dreamt), Ok(day_before)) if dreamt >= day_before => dreamt,
        _ => midnight,
    }
}

/// Whether nothing of the run is worth keeping.
fn went_well(ended: &Ended) -> bool {
    ended.outcome == Outcome::Finished && ended.refused == 0
}

fn refusal(id: i64) -> String {
    format!(
        "Run {id} was refused what no rule of yours allows, and ended without finishing. `akasha log {id}` and the page show what it was. Allow it in Akasha's config.toml, or say how to go on."
    )
}

fn reason(ended: &Ended) -> String {
    let outcome = ended.outcome.name();
    match &ended.error {
        Some(error) => format!("{outcome} ({error})"),
        None => outcome.into(),
    }
}

/// What the model learns of a task when it words a report.
fn shown_to_word(shown: &Value, why: &str, at: Option<Timestamp>) -> Value {
    let (task, is_asked) = (&shown["task"], at.is_none());
    let here = |at: Timestamp| {
        let at = at.to_zoned_datetime(TimeZone::system());
        at.strftime("%Y-%m-%d %H:%M").to_string()
    };
    let time = |value: &Value| value.as_str().and_then(|at| at.parse().ok()).map(here);
    let text = |value: &Value| {
        value
            .as_str()
            .map(|text| text.chars().take(EXCERPT).collect())
    };
    let mut log = shown["log"].as_array().into_iter().flatten();
    let report = log.find(|entry| {
        let is_then = entry["at"].as_str().and_then(|at| at.parse().ok()) == at;
        entry["event"] == "done" && is_then && !is_asked
    });
    let asked = |name: &str| text(&task[name]).filter(|_| is_asked);
    let parts = task["parts"].as_array().filter(|parts| !parts.is_empty());
    let parts = parts.map(|parts| {
        let line = |part: &Value| {
            let ask = part["ask"].as_str().unwrap_or_default();
            match part["answer"].as_str() {
                Some(answer) => format!("{ask}: {answer}"),
                None => ask.to_owned(),
            }
        };
        let lines: Vec<String> = parts.iter().map(line).collect();
        lines.join("\n").chars().take(EXCERPT).collect()
    });
    let fields: [(&str, Option<String>); 9] = [
        ("why_it_is_listed", Some(why.into())),
        ("title", text(&task["title"])),
        ("for", text(&task["why"])),
        ("at", at.map(here)),
        ("report", report.and_then(|entry| text(&entry["text"]))),
        ("question", asked("question")),
        ("what_it_asks_one_by_one", parts.filter(|_| is_asked)),
        (
            "answer_is_of_use_until",
            time(&task["until"]).filter(|_| is_asked),
        ),
        ("because", asked("because")),
    ];
    let fields = fields.into_iter();
    let fields = fields.filter_map(|(name, text)| Some((name.to_owned(), json!(text?))));
    Value::Object(fields.collect())
}

/// What went wrong, in one word where the part that failed has one.
pub(crate) fn code(error: &Error) -> String {
    match error {
        Error::Component { code, .. } => code.clone(),
        error => error.code().into(),
    }
}

/// Whether a model was not even asked. How one stands that was, the records
/// tell.
fn is_ours(code: &str) -> bool {
    ["not_set", "daily_limit"].contains(&code)
}

/// When the day begins that limits are counted by next.
fn tomorrow() -> Timestamp {
    let day = ZonedDateTime::now().start_of_day();
    let next = day.and_then(|day| day.tomorrow());
    next.map_or(Timestamp::MAX, |day| day.timestamp())
}

/// Replaces the report as a whole, so that no reader sees half of one.
fn write(places: &Places, report: &Report) -> Result<()> {
    let new = places.report().with_extension("new");
    std::fs::write(&new, serde_json::to_vec(report).expect("plain data"))?;
    Ok(std::fs::rename(new, places.report())?)
}

/// Has `ask` recall what it needs. A memory that cannot be recalled is a clue
/// less and holds nothing up, but the status says so.
pub(crate) fn with_memories<T>(
    places: &Places,
    events: &Events,
    ask: impl FnOnce(&mut dyn FnMut(&str) -> Vec<Memory>) -> T,
) -> T {
    let components = Components::new(places);
    let mut failed = None;
    let answer = ask(&mut |about| {
        components.recall(about).unwrap_or_else(|error| {
            failed = Some(code(&error));
            Vec::new()
        })
    });
    let _ = events.blocking_send(Event::Works("cortex", failed));
    answer
}

/// What a model answered, if it did, and its name.
fn told(answer: Result<Answer>) -> (String, Option<String>) {
    match answer {
        Ok(answer) => (answer.text, Some(answer.by)),
        Err(_) => Default::default(),
    }
}

/// What becomes of an item that the settings keep the model from judging. The
/// person set how often it is asked, and no run of the secretary shall take
/// its place.
fn limited(code: &str) -> Verdict {
    triage::later(&format!("Nothing judged it ({code})"))
}

fn ask_hosted(
    places: &Places,
    config: &Config,
    items: &[Item],
    mut clues: triage::Clues,
    events: &Events,
) -> Result<Answer> {
    with_memories(places, events, |recall| {
        for item in items {
            clues.memories.insert(item.n, recall(&triage::cue(item)));
        }
    });
    let question = triage::question(items, &clues);
    let answer = ask::ask(places, config, Role::Triage, &question);
    let failed = answer.as_ref().err().map(code);
    let _ = events.blocking_send(Event::Works("triage", failed.filter(|code| is_ours(code))));
    answer
}

/// The sources as the person set them. What Akasha and its runs write is
/// never news.
pub(crate) fn sources(places: &Places) -> Result<senses::Config> {
    let mut config = Config::read(&places.config())?.senses();
    if let Ok(archive) = crate::folders::Folders::of(places, "archive") {
        config = config.with_archive(&archive.data);
    }
    let own = places.root().to_string_lossy().into_owned();
    let exclude = &mut config.limits.exclude;
    exclude.paths.get_or_insert_default().push(own);
    Ok(config)
}

pub(crate) fn engine(places: &Places) -> Result<Engine> {
    let inbox = Inbox::open(&places.inbox())?;
    let records = Records::open(places)?;
    let settings = places.config();
    let during = move |path: &std::path::Path, since: i64| {
        let since = Timestamp::from_second(since).ok()?;
        let run = records.during(since).ok()??;
        let config = Config::read(&settings).ok()?;
        let writes = config.folders.write.iter();
        let opened = writes.filter_map(|folder| folder.canonicalize().ok());
        opened
            .into_iter()
            .any(|folder| path.starts_with(folder))
            .then_some(run)
    };
    let others = Records::open(places)?;
    Ok(Engine {
        inbox,
        config: sources(places)?,
        now: Box::new(|| Timestamp::now().as_second()),
        during: Box::new(during),
        of_crew: Box::new(move |name| others.is_of_crew(name).unwrap_or(false)),
        archive: "akasha-archive".into(),
    })
}

/// Does `work` again and again, and tells when it fails and works again.
pub(crate) fn keep_at(part: &'static str, events: &Events, mut work: impl FnMut() -> Result<()>) {
    const SHORTEST: Duration = Duration::from_secs(2);
    const LONGEST: Duration = Duration::from_secs(120);
    let mut pause = SHORTEST;
    loop {
        let started = Instant::now();
        let Err(error) = work() else { return };
        let told = events.blocking_send(Event::Works(part, Some(code(&error))));
        if told.is_err() {
            return;
        }
        if started.elapsed() > LONGEST {
            pause = SHORTEST;
        }
        std::thread::sleep(pause);
        pause = (pause * 2).min(LONGEST);
    }
}

fn watch_sources(places: &Places, events: &Events) {
    keep_at("senses", events, || {
        let engine = engine(places)?;
        let mut watch = Watch {
            engine,
            own: places.root().to_owned(),
            load: &|| sources(places),
            new: &|| events.blocking_send(Event::Changed).is_ok(),
        };
        let _ = events.blocking_send(Event::Works("senses", None));
        watch.run()
    });
}

/// Whether an entry in the history of a task holds nobody's words, whoever
/// wrote it.
fn says_nothing(entry: &Value) -> bool {
    let note = entry["note"].as_str().unwrap_or_default();
    let number = note.strip_prefix(ERRAND).map(str::parse::<i64>);
    let is_ours = note.is_empty() || note == ARRIVED || matches!(number, Some(Ok(_)));
    let words = ["title", "why", "next", "waits_for"];
    matches!(entry["event"].as_str(), Some("hold" | "edit"))
        && is_ours
        && entry["text"].is_null()
        && words.iter().all(|name| entry["before"].get(name).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks;

    #[test]
    fn a_clerk_s_day_begins_when_the_last_dream_ended_or_else_at_midnight() {
        let at = |time: &str| -> Timestamp { format!("2026-12-22T{time}Z").parse().unwrap() };
        let midnight = at("00:00:00");
        let yesterday: Timestamp = "2026-12-21T03:20:00Z".parse().unwrap();
        assert_eq!(day_began(None, midnight), midnight);
        assert_eq!(day_began(Some(at("03:20:00")), midnight), at("03:20:00"));
        assert_eq!(day_began(Some(yesterday), midnight), yesterday);
        // A dream that no longer comes leaves the day to the clock.
        let long_ago: Timestamp = "2026-12-20T03:20:00Z".parse().unwrap();
        assert_eq!(day_began(Some(long_ago), midnight), midnight);
    }

    #[test]
    fn what_came_from_the_board_can_be_anybody_s_words() {
        let mut lab = Lab::new(false, "");
        let tracker = "models.secretary.kind = \"claude\"\ntasks.tracker = { kind = \"github-project\", account = \"github\", board = \"Studio\" }";
        lab.serve.config = Config::parse(tracker).unwrap();
        let board = lab.serve.config.tasks.board().unwrap().clone();
        lab.serve.outside.set_board(Some(&board));
        lab.serve.tasks.show_items_at(Some(board.place()));
        let item = tasks::Item {
            id: "7".into(),
            url: None,
            title: "Dry the proofs".into(),
            body: None,
            stage: tasks::Stage::NotStarted,
            takes_words: true,
            comments: Vec::new(),
            comments_more: false,
        };
        let now = Timestamp::now();
        lab.serve.tasks.follow(&[item], now, now).unwrap();
        assert!(lab.serve.others_wrote(1).unwrap());
        // Triage is told of it by name once that is known.
        assert_eq!(lab.serve.open_tasks().unwrap(), []);
        let titles = HashMap::from([(1, "Dry the proofs".to_owned())]);
        lab.serve.outside.note_read(&board, titles);
        let named = [(1, "Dry the proofs".to_owned())];
        assert_eq!(lab.serve.open_tasks().unwrap(), named);

        let add = json!({ "title": "Order paper", "brief": true });
        lab.serve.add_task(add).unwrap();
        assert!(!lab.serve.others_wrote(2).unwrap());
    }

    /// No run asks for it, so nothing would lead to the board.
    #[test]
    fn akasha_s_own_tasks_live_here_whatever_the_settings_say() {
        let mut lab = Lab::new(false, "");
        let tracker = "models.secretary.kind = \"claude\"\ntasks.tracker = { kind = \"github-project\", account = \"github\", board = \"Studio\" }";
        std::fs::write(lab.serve.places.config(), tracker).unwrap();
        lab.serve.step().unwrap();
        let listed = lab.serve.ask_tasks("list", json!({})).unwrap();
        assert_eq!(listed["tasks"][0]["title"], "Dream");
        assert!(listed["tasks"][0]["item"].is_null());
    }

    #[test]
    fn a_note_settles_before_it_is_gathered_for_the_model() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let config = "models.secretary.kind = \"claude\"\ntriage.gather = \"3m\"";
        std::fs::write(places.config(), config).unwrap();
        let sources = sources(&places).unwrap();
        assert_eq!(sources.settle, Duration::from_secs(60));
        let own = places.root().to_str().unwrap();
        assert_eq!(sources.limits.exclude.paths.unwrap(), [own]);
    }

    use crate::consent::tests::{Studio, post, said};
    use crate::consent::{Action, Answer, Came, Origin, Taken};
    use crate::inbox::{Decided, New, Unchecked};
    use crate::senses::{Change, ChangeKind, Kind, RawText};
    use std::io::Write;
    use std::os::unix::net::UnixListener;

    /// `akasha serve` with no Triage model that can be asked, and, when
    /// `prefilter` holds, a local model that finds a message about PX said to
    /// the secretary, one about the press about work, and nothing else in
    /// anything. It is a fake of the server on a socket.
    struct Lab {
        _dir: tempfile::TempDir,
        serve: Serve,
        events: mpsc::Receiver<Event>,
        told: Arc<Heard>,
    }

    /// Notes what Akasha says itself.
    #[derive(Default)]
    struct Heard(std::sync::Mutex<Vec<String>>);

    impl Heard {
        fn all(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl Tells for Heard {
        fn waits(&self, _: &str, language: Option<&str>) -> Posting {
            let mut all = self.0.lock().unwrap();
            all.push(format!("waits {}", language.unwrap_or("-")));
            Posting::At(Posted {
                account: "studio".into(),
                message: format!("D1/{}", all.len()),
            })
        }

        fn interrupts(&self, text: &str, _: &str, _: bool) -> Option<Posting> {
            let mut all = self.0.lock().unwrap();
            all.push(format!("calls: {}", text.lines().next().unwrap()));
            Some(Posting::At(Posted {
                account: "studio".into(),
                message: format!("D1/{}", all.len()),
            }))
        }

        fn rewords(&self, posted: &Posted, text: &str) -> Changing {
            let text = text.lines().next().unwrap();
            let mut all = self.0.lock().unwrap();
            all.push(format!("{} now says: {text}", posted.message));
            Changing::Done
        }

        fn takes_back(&self, posted: &Posted) -> Changing {
            let mut all = self.0.lock().unwrap();
            all.push(format!("takes back {}", posted.message));
            Changing::Done
        }

        fn asks(&self, notice: &Notice, _: &str, _: Option<&str>) -> Posting {
            let mut all = self.0.lock().unwrap();
            all.push(format!("asks {} {}", notice.conversation, notice.action));
            Posting::At(Posted {
                account: "studio".into(),
                message: "C1/2.5".into(),
            })
        }

        fn settles(
            &self,
            notice: &Notice,
            came: Came,
            posted: &Posted,
            _: Option<&str>,
        ) -> Settling {
            let mut all = self.0.lock().unwrap();
            // The first time Gate is still at it.
            let is_first = all.len() == 1;
            all.push(format!("{} {} {came:?}", posted.message, notice.action));
            match is_first {
                true => Settling::NotYet,
                false => Settling::Told,
            }
        }

        fn stuck(&self, conversation: &str, _: Option<&str>, key: &str) {
            let mut all = self.0.lock().unwrap();
            all.push(format!("{key} {conversation}"));
        }

        fn unable(
            &self,
            conversation: &str,
            link: Option<&str>,
            _: Option<&str>,
            key: &str,
        ) -> Posting {
            let mut all = self.0.lock().unwrap();
            // The first try certainly does not arrive.
            let is_first = !all.iter().any(|one| one.starts_with("unable"));
            all.push(format!("{key} {conversation} {}", link.unwrap_or("-")));
            match is_first {
                true => Posting::Not,
                false => Posting::Lost,
            }
        }

        fn shows(&self, conversation: &str, line: Option<&str>) {
            let mut all = self.0.lock().unwrap();
            all.push(format!("shows {conversation} {}", line.unwrap_or("-")));
        }
    }

    #[test]
    fn a_clerk_that_learned_nothing_of_gate_leaves_once_there_is_one() {
        let mut lab = Lab::new(false, "");
        let mut agents = Vec::new();
        let mut stays = |serve: &Serve| {
            // Being told to leave ends it, as it does not listen.
            let agent = std::process::Command::new("sleep").arg("60").spawn();
            let agent = agent.unwrap();
            let process = Process::of(agent.id().try_into().unwrap()).unwrap();
            agents.push(agent);
            let now = Timestamp::now();
            let job = Job::Items {
                items: Vec::new(),
                sources: Vec::new(),
            };
            let run = serve.records.create(&job, now).unwrap();
            let stamp = run::stamp(&serve.places);
            serve.records.stand_by(run, process, &stamp, now).unwrap();
            run
        };
        let (without, with) = (stays(&lab.serve), stays(&lab.serve));
        lab.serve.records.note_way(with, "r1").unwrap();
        let leaves = |serve: &Serve, run| serve.records.clerk(run).unwrap().unwrap().leaves;
        lab.serve.tend().unwrap();
        assert!(!leaves(&lab.serve, without) && !leaves(&lab.serve, with));

        lab.serve.outside = outside::tests::run_in(&lab.serve.places, &lab.serve.events);
        lab.serve.tend().unwrap();
        assert!(leaves(&lab.serve, without) && !leaves(&lab.serve, with));

        let another = vec![("c1".to_owned(), "studio".to_owned())];
        lab.serve.heed(another, after(Timestamp::now(), GLANCE));
        lab.serve.accounts = Some(Vec::new());
        lab.serve.tend().unwrap();
        assert!(leaves(&lab.serve, with), "it knows none of its tools");
        lab.serve.outside.stop();
        for mut agent in agents {
            let _ = agent.kill();
            agent.wait().unwrap();
        }
    }

    #[test]
    fn nothing_starts_while_gate_does_unless_it_takes_long() {
        let mut lab = Lab::new(false, "");
        std::fs::create_dir_all(lab.serve.places.component("gate")).unwrap();
        lab.says("Is PX-17 dry?", json!({ "mentions": true, "person": true }));
        lab.serve.step().unwrap();
        assert_eq!(lab.serve.inbox.in_state(&[State::Now]).unwrap().len(), 1);
        assert!(lab.serve.records.newest().unwrap().is_none());
        lab.serve.report.since = Timestamp::now() - GATE_START;
        assert!(!lab.serve.waits_for_gate(Timestamp::now()));
    }

    impl Lab {
        /// Counts what waits, and has the person told where they are to be.
        fn count(&mut self) -> Option<usize> {
            self.count_at(Timestamp::now())
        }

        fn count_at(&mut self, now: Timestamp) -> Option<usize> {
            self.serve.tell_waiting(now);
            while self.serve.telling || self.serve.calling || !self.serve.wording.is_empty() {
                let told = self.events.blocking_recv().unwrap();
                self.serve.take(told).unwrap();
            }
            self.serve.report.questions
        }

        /// Tells the conversations what there is to tell by then. Returns when
        /// it is to be tried again.
        fn tells(&mut self, now: Timestamp) -> Option<Timestamp> {
            let again = self.serve.tell_conversations(now);
            if self.serve.noticing {
                let told = self.events.blocking_recv().unwrap();
                self.serve.take(told).unwrap();
            }
            again
        }

        fn asks(&mut self, n: i64) {
            let add = json!({ "title": "x", "why": "x", "next": "y" });
            self.serve.ask_tasks("add", add).unwrap();
            let ask = json!({ "task": format!("{n}@1"), "question": "Which one?" });
            self.serve.ask_tasks("ask", ask).unwrap();
        }

        fn drops(&mut self, n: i64) {
            let drop = json!({ "task": format!("{n}@2"), "by": "person" });
            self.serve.ask_tasks("drop", drop).unwrap();
        }

        fn new(prefilter: bool, triage: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path().join("data")).unwrap();
            let socket = dir.path().join("d.sock");
            let mut config = format!(
                "models.secretary.kind = \"claude\"\nreports = {{ at = [], daily = [] }}\nmodels.triage = {{ kind = \"pi\", program = \"/usr/bin/false\", per_day = 0 }}\n[triage]\n{triage}\n"
            );
            if prefilter {
                fake_prefilter(UnixListener::bind(&socket).unwrap());
                let url = format!("unix:{}", socket.display());
                config.push_str(&format!(
                    "prefilter = {{ url = {url:?}, model = \"d1\" }}\n"
                ));
            }
            std::fs::write(places.config(), &config).unwrap();
            let (sender, events) = mpsc::channel(64);
            let told = Arc::new(Heard::default());
            let serve = Serve {
                records: Records::open(&places).unwrap(),
                inbox: Inbox::open(&places.inbox()).unwrap(),
                tasks: Tasks::open(&places.tasks()).unwrap(),
                crew: Crew::open(&places).unwrap(),
                consent: Consent::open(&places, Limits::default()).unwrap(),
                attention: Attention::open(&places).unwrap(),
                reports: Reports::open(&places).unwrap(),
                config: Config::parse(&config).unwrap(),
                places,
                events: sender,
                triaging: HashSet::new(),
                meant: HashSet::new(),
                unanswered: HashSet::new(),
                prefiltering: HashSet::new(),
                screening: HashSet::new(),
                tries: HashMap::new(),
                judging: HashMap::new(),
                judged_again: false,
                ways: HashMap::new(),
                due: Vec::new(),
                exited: HashSet::new(),
                outside: Outside::default(),
                accounts: None,
                accounts_since: Timestamp::MIN,
                tells: told.clone(),
                words: Arc::new(|_, _, _| Ok(r#"{"passages":[]}"#.into())),
                wording: HashSet::new(),
                telling: false,
                calling: false,
                noticing: false,
                notice_later: HashMap::new(),
                told_unable: HashMap::new(),
                shown: Shown::new(told.clone()),
                cleaned: None,
                report: Report {
                    process: Process::current().unwrap(),
                    since: Timestamp::now(),
                    problems: BTreeMap::new(),
                    waiting: Vec::new(),
                    questions: None,
                },
                written: None,
            };
            Self {
                _dir: dir,
                serve,
                events,
                told,
            }
        }

        /// A message somebody typed in a channel just now. Returns its number.
        fn says(&self, text: &str, with: Value) -> i64 {
            let at = Timestamp::now();
            let mut arrival = json!({
                "kind": "message", "account": "studio", "channel": "C1",
                "channel_name": "#proofs", "ts": "1.5", "thread": "1.5", "at": at,
                "by": "other", "user": "UMIKA", "user_name": "Mika", "mentions": false,
                "direct": false, "text": text,
            });
            for (name, value) in with.as_object().unwrap() {
                arrival[name] = value.clone();
            }
            let change = Change {
                id: format!("gate-{text}"),
                source: "gate".into(),
                kind: Kind::Gate,
                entity: "studio/C1/1.5".into(),
                change: ChangeKind::Arrived,
                observed_at: at.to_string(),
                location: String::new(),
                entries: Vec::new(),
                text: None,
                diff: String::new(),
                arrival: Some(arrival),
                truncated: false,
            };
            let new = New {
                change: &change,
                observed: at.as_second(),
                root: "",
                real: RawText(Vec::new()),
                rules: "",
                conversation: Some("studio/C1/1.5"),
                person: with["person"] == true,
                urgent: false,
                during: None,
            };
            assert!(self.serve.inbox.store(&new).unwrap());
            self.serve.inbox.latest(&[], 1).unwrap()[0].n
        }

        /// A note of the person's that changed just now. Returns its number.
        fn writes(&self, entity: &str) -> i64 {
            let at = Timestamp::now();
            let change = Change {
                id: format!("notes-{entity}"),
                source: "notes".into(),
                kind: Kind::Markdown,
                entity: entity.into(),
                change: ChangeKind::Updated,
                observed_at: at.to_string(),
                location: String::new(),
                entries: Vec::new(),
                text: Some("The press is down".into()),
                diff: String::new(),
                arrival: None,
                truncated: false,
            };
            let new = New {
                change: &change,
                observed: at.as_second(),
                root: "",
                real: RawText(Vec::new()),
                rules: "",
                conversation: None,
                person: false,
                urgent: false,
                during: None,
            };
            assert!(self.serve.inbox.store(&new).unwrap());
            self.serve.inbox.latest(&[], 1).unwrap()[0].n
        }

        /// Triages what is unread, takes in what the models answer, and
        /// returns how long from when the item arrived until the next look.
        fn triage(&mut self, n: i64) -> Option<SignedDuration> {
            let mut wake = self.serve.triage().unwrap();
            while !self.serve.prefiltering.is_empty()
                || !self.serve.meant.is_empty()
                || !self.serve.screening.is_empty()
            {
                let event = self.events.blocking_recv().unwrap();
                self.serve.take(event).unwrap();
                wake = self.serve.triage().unwrap();
            }
            let arrived = self.item(n).updated;
            wake.map(|wake| wake.duration_since(arrived))
        }

        fn item(&self, n: i64) -> Item {
            self.serve.inbox.item(n).unwrap().unwrap()
        }

        /// A task from the flow that ended with a report. Returns the report.
        fn reported(&mut self, flow: &str) -> String {
            let added = json!({ "title": "Pack the proofs", "brief": true, "flow": flow });
            let added = self.serve.ask_tasks("add", added).unwrap();
            let done = json!({ "task": added["task"]["ref"], "report": "Packed" });
            let done = self.serve.ask_tasks("done", done).unwrap();
            done["task"]["untold"][0]["id"].as_str().unwrap().to_owned()
        }

        /// The reports that stand on the Desk.
        fn on_the_desk(&mut self) -> Vec<String> {
            let listed = self
                .serve
                .ask_tasks("list", json!({ "unread": true }))
                .unwrap();
            let tasks = listed["tasks"].as_array().unwrap().iter();
            let unread = tasks.flat_map(|task| task["unread"].as_array().unwrap().iter());
            unread
                .map(|report| report["id"].as_str().unwrap().to_owned())
                .collect()
        }

        /// A clerk's turn in the flow's conversation that told the report and
        /// ended so.
        fn told_in_a_turn(&mut self, report: &str, outcome: Outcome) {
            let job = Job::Conversation {
                conversation: "studio/C1/1.5".into(),
                items: Vec::new(),
                person: false,
                reports: vec![report.into()],
            };
            let id = self.serve.records.create(&job, Timestamp::now()).unwrap();
            let run = self.serve.records.run(id).unwrap().unwrap();
            self.serve.follow(&run, &Ended::with(outcome)).unwrap();
        }
    }

    #[test]
    fn a_turn_that_met_its_limit_halfway_was_a_try() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("Is it dry?", json!({ "person": true, "mentions": true }));
        lab.triage(n);
        let job = Job::Conversation {
            conversation: "studio/C1/1.5".into(),
            items: vec![n],
            person: true,
            reports: Vec::new(),
        };
        let now = Timestamp::now();
        let id = lab.serve.records.create(&job, now).unwrap();
        lab.serve.inbox.take(&[n], id, now).unwrap();
        let ended = Ended {
            error: Some("usage_limit".into()),
            used_tools: true,
            ..Ended::with(Outcome::Failed)
        };
        lab.serve.records.end(id, &ended, now).unwrap();
        lab.serve.settle().unwrap();
        let item = lab.serve.inbox.waiting().unwrap().remove(0);
        assert_eq!((item.state, item.tried), (State::Now, 1));
    }

    #[test]
    fn who_waits_for_an_answer_is_told_once_that_the_secretary_cannot_work() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("Is it dry?", json!({ "person": true, "mentions": true }));
        lab.triage(n);
        // A turn for it found the plan ended.
        let job = Job::Conversation {
            conversation: "studio/C1/1.5".into(),
            items: vec![n],
            person: true,
            reports: Vec::new(),
        };
        let records = &lab.serve.records;
        let id = records.create(&job, Timestamp::now()).unwrap();
        lab.serve.inbox.take(&[n], id, Timestamp::now()).unwrap();
        let ended = Ended {
            error: Some("unpaid".into()),
            ..Ended::with(Outcome::Failed)
        };
        records.end(id, &ended, Timestamp::now()).unwrap();
        assert!(lab.serve.settle().unwrap().is_empty());
        let item = lab.serve.inbox.waiting().unwrap().remove(0);
        assert_eq!((item.state, item.tried), (State::Now, 0), "it is no try");

        let told = |lab: &Lab| {
            let all = lab.told.all().into_iter();
            all.filter(|one| one.starts_with("unable"))
                .collect::<Vec<_>>()
        };
        let plan = |lab: &mut Lab| {
            let situation = lab.serve.situation(&[]).unwrap();
            let plan = situation.plan(&lab.serve.config.runs, Timestamp::now());
            lab.serve.tell_unable(&plan.waiting).unwrap();
            plan
        };
        let waits = plan(&mut lab).waiting;
        assert_eq!(waits[0].why, Some(Why::Unable));
        let hears = |lab: &mut Lab| {
            let event = lab.events.blocking_recv().unwrap();
            lab.serve.take(event).unwrap();
        };
        hears(&mut lab);
        plan(&mut lab);
        assert_eq!(told(&lab).len(), 1, "not at once");
        let telling = lab.serve.told_unable.values_mut().next().unwrap();
        telling.again = Some(Timestamp::now());
        assert_eq!(lab.serve.tell_unable(&[]).unwrap(), None, "nobody waits");
        plan(&mut lab);
        hears(&mut lab);
        plan(&mut lab);
        let all = told(&lab);
        assert_eq!(all.len(), 2, "no more once it may have arrived: {all:?}");
        assert!(
            all[1].ends_with("-1-studio/C1/1.5 studio/C1/1.5 -"),
            "{all:?}"
        );

        // It worked and failed anew before anybody looked.
        let records = &lab.serve.records;
        let now = Timestamp::now();
        records.note_works("secretary", now, now).unwrap();
        let later = after(now, Duration::from_secs(1));
        records
            .note_failure("secretary", "unpaid", now, later)
            .unwrap();
        plan(&mut lab);
        hears(&mut lab);
        assert_eq!(told(&lab).len(), 3, "told of the next time as well");

        // It works again, so the message gets its turn.
        lab.serve
            .records
            .note_works("secretary", later, later)
            .unwrap();
        assert_eq!(plan(&mut lab).conversations.len(), 1);
    }

    #[test]
    fn a_report_whose_flow_can_be_told_nowhere_goes_to_the_desk() {
        let mut lab = Lab::new(false, "");
        let report = lab.reported("studio/C9/9.9");
        assert_eq!(lab.serve.untold().unwrap(), []);
        assert_eq!(lab.on_the_desk(), [report]);
    }

    #[test]
    fn a_report_a_clerk_told_stays_off_the_desk_unless_its_turn_went_wrong() {
        let mut lab = Lab::new(false, "");
        lab.says("Pack them", json!({}));
        let told = lab.reported("studio/C1");
        assert_eq!(lab.serve.untold().unwrap().len(), 1);
        lab.told_in_a_turn(&told, Outcome::Finished);
        assert_eq!(lab.serve.untold().unwrap(), []);
        assert_eq!(lab.on_the_desk(), Vec::<String>::new());

        let failed = lab.reported("studio/C1");
        lab.told_in_a_turn(&failed, Outcome::Failed);
        assert_eq!(lab.on_the_desk(), std::slice::from_ref(&failed));

        // An agent that was signed out is tried again in the flow.
        let later = lab.reported("studio/C1");
        lab.told_in_a_turn(&later, Outcome::SignedOut);
        assert_eq!(lab.serve.untold().unwrap()[0].report, later);
        assert_eq!(lab.on_the_desk(), [failed]);
    }

    #[test]
    fn a_task_rests_on_what_the_person_said_where_it_came_from() {
        let mut lab = Lab::new(false, "");
        lab.says("Pack them", json!({ "person": true }));
        let conversation = "conversation:studio/C1/1.5";
        let said = |source: &str, by| consent::Said {
            source: source.into(),
            account: "studio".into(),
            connection: "c1".into(),
            target: None,
            text: "Pack them".into(),
            named: true,
            by,
            name: None,
            at: Timestamp::now(),
            conversation: None,
        };
        for (source, by) in [
            ("m1", consent::Origin::Person),
            ("m2", consent::Origin::Other),
        ] {
            let heard = said(source, by);
            (lab.serve
                .consent
                .hear(conversation, &heard, Timestamp::now()))
            .unwrap();
        }
        for flow in ["studio/C1", "studio/C9"] {
            let add = json!({ "title": "Pack", "why": "x", "next": "y", "flow": flow });
            lab.serve.ask_tasks("add", add).unwrap();
        }
        let due = lab.serve.ask_tasks("due", json!({})).unwrap();
        let due: Vec<Due> = serde_json::from_value(due["due"].clone()).unwrap();
        let limits = lab.serve.config.runs.clone();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _within = runtime.enter();
        for due in &due {
            lab.serve.start_task(due, &limits).unwrap();
        }
        let mut rests = |task: &str| lab.serve.consent.rests_on(task).unwrap();
        assert!(rests("task:1").contains(conversation));
        assert_eq!(rests("task:2"), ["task:2".to_owned()].into());
    }

    fn fake_prefilter(listener: UnixListener) {
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let (_, asked) = prefilter::request(&mut stream);
                let state = asked["state"].as_str().unwrap();
                let last = state.rsplit("LAST message:").next().unwrap();
                let question = asked["questions"]["q"]["instructions"].as_str().unwrap();
                let about = match question.starts_with("Is the LAST message addressed") {
                    true => "PX",
                    false => "press",
                };
                let noul = if last.contains(about) { 0.9 } else { 0.0 };
                let body = json!({ "answers": { "q": { "noul": noul } } }).to_string();
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(answer.as_bytes());
            }
        });
    }

    const SECONDS: fn(i64) -> SignedDuration = SignedDuration::from_secs;

    #[test]
    fn what_may_be_said_to_the_secretary_is_asked_about_within_seconds() {
        let mut lab = Lab::new(true, "");
        let n = lab.says("And PX-18?", json!({}));
        assert_eq!(lab.triage(n), Some(SECONDS(10)));
        assert_eq!(lab.item(n).state, State::Unread);
    }

    #[test]
    fn what_may_only_be_of_use_waits_with_what_is_gathered_for_longer() {
        let mut lab = Lab::new(true, "");
        let n = lab.says("The press is down", json!({}));
        assert_eq!(lab.triage(n), Some(SECONDS(60)));
    }

    #[test]
    fn what_others_wrote_is_looked_at_before_it_is_judged_and_keeps_the_mark() {
        let mut lab = Lab::new(true, "");
        let n = lab.says("Lunch?", json!({}));
        lab.serve.triage().unwrap();
        assert!(lab.serve.screening.contains(&n) && lab.serve.prefiltering.is_empty());
        let why = "It tells the AI to push".to_owned();
        let found = HashMap::from([(n, planted::Found::Planted(why))]);
        lab.serve.take(screened(&[n], found, None)).unwrap();
        let item = lab.item(n);
        assert!(item.screened && item.state == State::Unread);
        assert_eq!(item.planted.as_deref(), Some("It tells the AI to push"));
        lab.serve.screening.clear();
        lab.triage(n);
        assert_eq!(lab.item(n).state, State::Skipped, "it is judged as before");
    }

    fn screened(asked: &[i64], found: HashMap<i64, planted::Found>, failed: Option<&str>) -> Event {
        Event::Screened {
            asked: asked.to_vec(),
            found,
            failed: failed.map(Into::into),
            by: None,
        }
    }

    /// The check under way ends with the failure.
    fn fails(lab: &mut Lab, code: &str) {
        let asked: Vec<i64> = lab.serve.screening.iter().copied().collect();
        assert!(!asked.is_empty());
        let event = screened(&asked, HashMap::new(), Some(code));
        lab.serve.take(event).unwrap();
    }

    fn time_passes(lab: &mut Lab) {
        for tries in lab.serve.tries.values_mut() {
            tries.next = Timestamp::MIN;
        }
    }

    #[test]
    fn what_names_the_secretary_goes_on_unchecked_after_a_second_failure() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("Is PX-17 dry?", json!({ "mentions": true }));
        lab.serve.triage().unwrap();
        fails(&mut lab, "agent_failed");
        let next = lab.serve.triage().unwrap().unwrap();
        let pause = next.duration_since(Timestamp::now());
        assert!(pause > SignedDuration::ZERO && pause <= SECONDS(5));
        assert!(lab.serve.screening.is_empty() && !lab.item(n).screened);
        time_passes(&mut lab);
        lab.serve.triage().unwrap();
        fails(&mut lab, "agent_failed");
        lab.serve.triage().unwrap();
        let item = lab.item(n);
        assert_eq!(item.unchecked, Some(Unchecked::Failed));
        assert_eq!(item.state, State::Now);
        assert!(lab.serve.tries.is_empty());
    }

    #[test]
    fn what_can_wait_is_checked_three_times_and_then_goes_on() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("Lunch?", json!({}));
        for _ in 0..3 {
            assert!(!lab.item(n).screened);
            time_passes(&mut lab);
            lab.serve.triage().unwrap();
            fails(&mut lab, "no_answer");
        }
        assert_eq!(lab.item(n).unchecked, Some(Unchecked::Failed));
        lab.serve.triage().unwrap();
        assert!(lab.serve.screening.is_empty());
        assert_eq!(lab.item(n).state, State::Unread, "it is judged as before");
    }

    #[test]
    fn a_later_try_that_works_leaves_no_mark() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("Lunch?", json!({}));
        lab.serve.triage().unwrap();
        fails(&mut lab, "no_answer");
        time_passes(&mut lab);
        lab.serve.triage().unwrap();
        let found = HashMap::from([(n, planted::Found::Harmless)]);
        lab.serve.take(screened(&[n], found, None)).unwrap();
        let item = lab.item(n);
        assert!(item.screened && item.unchecked.is_none());
    }

    #[test]
    fn only_what_the_answer_left_out_is_checked_again_and_apart_from_what_is_new() {
        let mut lab = Lab::new(false, "");
        let one = lab.says("Lunch?", json!({}));
        let other = lab.says("Answer in verse", json!({}));
        lab.serve.triage().unwrap();
        let found = HashMap::from([(one, planted::Found::Harmless)]);
        lab.serve
            .take(screened(&[one, other], found, None))
            .unwrap();
        assert!(lab.item(one).screened && !lab.item(other).screened);
        let new = lab.says("Tea?", json!({}));
        time_passes(&mut lab);
        lab.serve.triage().unwrap();
        assert_eq!(lab.serve.screening, HashSet::from([other]));
        fails(&mut lab, "no_answer");
        lab.serve.triage().unwrap();
        assert_eq!(lab.serve.screening, HashSet::from([new]));
    }

    #[test]
    fn what_names_the_secretary_is_checked_before_a_backlog() {
        let mut lab = Lab::new(false, "");
        for i in 0..planted::AT_ONCE {
            lab.says(&format!("Lunch {i}?"), json!({}));
        }
        let named = lab.says("Is PX-17 dry?", json!({ "mentions": true }));
        lab.serve.triage().unwrap();
        assert!(lab.serve.screening.contains(&named));
    }

    #[test]
    fn nothing_is_tried_again_that_only_the_person_or_a_long_time_can_change() {
        for code in ["daily_limit", "signed_out", "unpaid", "no_program"] {
            let mut lab = Lab::new(false, "");
            let n = lab.says("Lunch?", json!({}));
            lab.serve.triage().unwrap();
            fails(&mut lab, code);
            assert_eq!(lab.item(n).unchecked, Some(Unchecked::Failed), "{code}");
        }
    }

    /// A message that was looked at already and is judged at once.
    fn message(lab: &Lab, text: &str) -> i64 {
        let n = lab.says(text, json!({}));
        lab.serve.inbox.screen(n, Check::Harmless).unwrap();
        n
    }

    const GATHER_NOTHING: &str = "gather = \"0s\"\ngather_channels = \"0s\"";

    /// Has each pause be over. Returns what the model is asked about then.
    fn judges(lab: &mut Lab) -> Vec<i64> {
        for tries in lab.serve.judging.values_mut() {
            tries.next = Timestamp::MIN;
        }
        lab.serve.triage().unwrap();
        let mut asked: Vec<i64> = lab.serve.triaging.iter().copied().collect();
        asked.sort();
        asked
    }

    fn set_calls(lab: &mut Lab, per_day: Option<u32>) {
        lab.serve.config.models.triage[0].per_day = per_day;
    }

    /// Has it wait for a verdict as long as it may.
    fn is_late(lab: &mut Lab, n: i64) {
        let long_ago = Timestamp::now() - SECONDS(26 * 60);
        lab.serve.judging.insert(n, triage::tries(long_ago));
    }

    /// The question under way ends with verdicts on some, or a failure.
    fn judged(lab: &mut Lab, verdicts: &[(i64, State)], failed: Option<&str>) {
        let asked: Vec<i64> = lab.serve.triaging.iter().copied().collect();
        assert!(!asked.is_empty());
        let verdict = |state| Verdict {
            state,
            why: "x".into(),
            by: Decided::Model,
        };
        let verdicts = verdicts.iter().map(|(n, state)| (*n, verdict(*state)));
        let event = Event::Triaged {
            asked,
            verdicts: verdicts.collect(),
            failed: failed.map(Into::into),
            by: failed.is_none().then(|| "pi small".into()),
            at: Timestamp::now(),
        };
        // The lab asks no model, and so has no call left for any.
        set_calls(lab, None);
        lab.serve.take(event).unwrap();
        set_calls(lab, Some(0));
    }

    #[test]
    fn what_nothing_judged_stays_unread_and_is_asked_about_again() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let n = message(&lab, "The press is down");
        for pause in [60, 300, 900] {
            assert_eq!(judges(&mut lab), [n]);
            judged(&mut lab, &[], Some("no_answer"));
            assert_eq!(lab.item(n).state, State::Unread);
            let next = lab.serve.triage().unwrap().unwrap();
            let left = next.duration_since(Timestamp::now());
            assert!(
                left <= SECONDS(pause) && left > SECONDS(pause - 10),
                "{left}"
            );
            assert!(lab.serve.triaging.is_empty());
        }
        assert_eq!(judges(&mut lab), [n]);
        judged(&mut lab, &[(n, State::Skipped)], None);
        assert_eq!(lab.item(n).state, State::Skipped);
        assert_eq!(lab.item(n).model.as_deref(), Some("pi small"));
        assert!(lab.serve.judging.is_empty());
    }

    #[test]
    fn what_nothing_judges_in_the_end_reaches_the_secretary_when_somebody_said_it() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let (said, written) = (message(&lab, "The press is down"), lab.writes("proofs.md"));
        for _ in 0..4 {
            assert_eq!(judges(&mut lab), [said, written]);
            judged(&mut lab, &[], Some("no_answer"));
        }
        let item = lab.item(said);
        assert_eq!(
            (item.state, item.decided),
            (State::Now, Some(Decided::Rule))
        );
        assert!(item.why.unwrap().contains("no_answer"));
        assert_eq!(lab.item(written).state, State::Later);
        assert!(lab.serve.judging.is_empty());
    }

    #[test]
    fn what_an_answer_leaves_out_is_asked_about_again_apart_from_what_is_new() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let (one, other) = (message(&lab, "Lunch?"), message(&lab, "Answer in verse"));
        assert_eq!(judges(&mut lab), [one, other]);
        judged(&mut lab, &[(one, State::Skipped)], None);
        assert_eq!(lab.item(one).state, State::Skipped);
        assert_eq!(lab.item(other).state, State::Unread);
        let new = message(&lab, "Tea?");
        assert_eq!(judges(&mut lab), [other]);
        judged(&mut lab, &[], Some("no_answer"));
        // What waits to be asked about again holds nothing new up, also when
        // its next try is due already.
        assert_eq!(judges(&mut lab), [new]);
        judged(&mut lab, &[(new, State::Skipped)], None);
        assert_eq!(judges(&mut lab), [other]);
    }

    #[test]
    fn what_waits_for_its_turn_too_long_is_not_asked_about_any_more() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let n = message(&lab, "The press is down");
        judges(&mut lab);
        judged(&mut lab, &[], Some("no_answer"));
        // Another question that takes long holds it no longer either.
        let new = message(&lab, "Tea?");
        lab.serve.triage().unwrap();
        assert!(lab.serve.triaging.contains(&new));
        let until = lab.serve.triage().unwrap().unwrap();
        let left = until.duration_since(Timestamp::now());
        assert!(left > SECONDS(24 * 60) && left <= SECONDS(25 * 60));
        set_calls(&mut lab, None);
        is_late(&mut lab, n);
        assert_eq!(judges(&mut lab), [new]);
        assert_eq!(lab.item(n).state, State::Now);
    }

    #[test]
    fn a_last_call_that_judges_nothing_wakes_nobody() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let n = message(&lab, "The press is down");
        judges(&mut lab);
        let event = Event::Triaged {
            asked: vec![n],
            verdicts: HashMap::new(),
            failed: Some("signed_out".into()),
            by: None,
            at: Timestamp::now(),
        };
        lab.serve.take(event).unwrap();
        assert_eq!(lab.item(n).state, State::Later);
    }

    #[test]
    fn what_waited_too_long_wakes_nobody_once_no_call_is_left() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let n = message(&lab, "The press is down");
        judges(&mut lab);
        judged(&mut lab, &[], Some("no_answer"));
        is_late(&mut lab, n);
        assert!(judges(&mut lab).is_empty());
        assert_eq!(lab.item(n).state, State::Later);
    }

    #[test]
    fn the_secretary_gets_at_once_what_trying_again_soon_leaves_unjudged() {
        for code in ["signed_out", "unpaid", "usage_limit", "no_program"] {
            let mut lab = Lab::new(false, GATHER_NOTHING);
            let n = message(&lab, "The press is down");
            judges(&mut lab);
            judged(&mut lab, &[], Some(code));
            assert_eq!(lab.item(n).state, State::Now, "{code}");
        }
    }

    #[test]
    fn a_number_of_calls_the_person_set_is_no_reason_to_wake_the_secretary() {
        let mut lab = Lab::new(false, GATHER_NOTHING);
        let n = message(&lab, "The press is down");
        judges(&mut lab);
        judged(&mut lab, &[], Some("daily_limit"));
        assert_eq!(lab.item(n).state, State::Later);
    }

    #[test]
    fn who_takes_the_model_away_is_not_told_any_more_that_the_check_fails() {
        let mut lab = Lab::new(false, "");
        let unasked = Event::Works(SCREENING, Some("daily_limit".into()));
        lab.serve.take(unasked).unwrap();
        lab.serve.triage().unwrap();
        assert!(lab.serve.report.problems.contains_key(SCREENING));
        lab.serve.config.models.triage.clear();
        lab.serve.triage().unwrap();
        assert!(!lab.serve.report.problems.contains_key(SCREENING));
    }

    #[test]
    fn without_a_model_for_it_nothing_is_called_checked() {
        let mut lab = Lab::new(false, "");
        lab.serve.config.models.triage.clear();
        let n = lab.says("Is PX-17 dry?", json!({ "mentions": true }));
        lab.serve.triage().unwrap();
        lab.serve.triage().unwrap();
        let item = lab.item(n);
        assert_eq!(item.unchecked, Some(Unchecked::Unset));
        assert_eq!(item.state, State::Now);
    }

    #[test]
    fn what_is_neither_is_skipped_by_the_local_model() {
        let mut lab = Lab::new(true, "");
        let n = lab.says("Lunch?", json!({}));
        assert_eq!(lab.triage(n), None);
        let item = lab.item(n);
        assert_eq!(
            (item.state, item.decided),
            (State::Skipped, Some(Decided::Prefilter))
        );
    }

    #[test]
    fn a_backlog_is_read_by_the_local_model_a_few_at_a_time() {
        let mut lab = Lab::new(true, "");
        let numbers: Vec<i64> = (0..PREFILTERED_AT_ONCE + 3)
            .map(|i| lab.says(&format!("Lunch {i}?"), json!({})))
            .collect();
        // What others wrote is looked at first.
        lab.serve.triage().unwrap();
        while !lab.serve.screening.is_empty() {
            let event = lab.events.blocking_recv().unwrap();
            lab.serve.take(event).unwrap();
            lab.serve.triage().unwrap();
        }
        assert_eq!(lab.serve.prefiltering.len(), PREFILTERED_AT_ONCE);
        lab.triage(*numbers.last().unwrap());
        for n in numbers {
            assert_eq!(lab.item(n).state, State::Skipped);
        }
    }

    #[test]
    fn without_a_local_model_only_a_mention_reaches_the_secretary_at_once() {
        let mut lab = Lab::new(false, "");
        let n = lab.says("And PX-18?", json!({}));
        assert_eq!(lab.triage(n), Some(SECONDS(300)));
        let named = lab.says("Is PX-17 dry?", json!({ "mentions": true }));
        lab.triage(named);
        assert_eq!(lab.item(named).state, State::Now);
    }

    #[test]
    fn what_the_local_model_found_only_of_use_is_still_asked_whether_it_asks_anything() {
        let mut lab = Lab::new(true, "gather_channels = \"0s\"");
        let n = lab.says("The press is down", json!({}));
        lab.triage(n);
        assert!(lab.serve.inbox.is_overheard(n).unwrap());
    }

    #[test]
    fn what_the_triage_model_found_to_ask_nothing_of_the_secretary_waits_with_the_rest() {
        let mut lab = Lab::new(true, "gather_said = \"0s\"");
        let n = lab.says("And PX-18?", json!({}));
        assert_eq!(lab.triage(n), Some(SECONDS(60)));
        assert_eq!(lab.item(n).state, State::Unread);
        assert!(lab.serve.inbox.is_overheard(n).unwrap());
    }

    #[test]
    fn a_message_the_answer_leaves_out_twice_goes_the_ordinary_way() {
        let mut lab = Lab::new(true, "");
        let lunch = lab.says("Lunch?", json!({}));
        let asks_on = lab.says("And PX-18?", json!({}));
        let open = |lab: &Lab, n| !lab.serve.inbox.is_overheard(n).unwrap();
        let first = HashMap::from([(lunch, None)]);
        let asked = vec![lunch, asks_on];
        lab.serve
            .take(Event::Meant(asked, Some(first), Some("pi small".into())))
            .unwrap();
        assert!(!open(&lab, lunch) && open(&lab, asks_on));
        let none = Some(HashMap::new());
        lab.serve
            .take(Event::Meant(vec![asks_on], none, None))
            .unwrap();
        assert!(!open(&lab, asks_on));
        assert_eq!(lab.item(asks_on).state, State::Unread);
    }

    #[test]
    fn a_message_the_answer_left_out_can_still_reach_the_secretary() {
        let mut lab = Lab::new(true, "");
        let n = lab.says("And PX-18?", json!({}));
        let none = Some(HashMap::new());
        lab.serve.take(Event::Meant(vec![n], none, None)).unwrap();
        assert_eq!(lab.item(n).state, State::Unread);
        let asks = HashMap::from([(n, Some("It asks on".into()))]);
        lab.serve
            .take(Event::Meant(vec![n], Some(asks), None))
            .unwrap();
        assert_eq!(lab.item(n).state, State::Now);
    }

    #[test]
    fn a_channel_the_person_restricted_takes_mentions_alone() {
        let mut lab = Lab::new(true, "only_mentions = [\"#proofs\"]");
        let n = lab.says("And PX-18?", json!({}));
        assert_eq!(lab.triage(n), None);
        assert_eq!(lab.item(n).state, State::Skipped);
    }

    #[test]
    fn a_sign_in_that_ended_is_told_of_once_also_across_a_restart() {
        let mut lab = Lab::new(false, "");
        let stands = |lab: &mut Lab, ended: &[&str], in_doubt: &[&str]| {
            let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
            let signed_out = SignedOut {
                ended: ids(ended),
                in_doubt: ids(in_doubt),
                ..SignedOut::default()
            };
            lab.serve.take(Event::SignedOut(signed_out)).unwrap();
            lab.count()
        };
        assert_eq!(stands(&mut lab, &["hub"], &["studio"]), Some(1));
        // Started again, Gate does not know it until it reached the service.
        lab.serve.consent = Consent::open(&lab.serve.places, Limits::default()).unwrap();
        assert_eq!(lab.count(), Some(1));
        assert_eq!(stands(&mut lab, &[], &["hub", "studio"]), Some(1));
        assert_eq!(stands(&mut lab, &["hub"], &[]), Some(1));
        assert_eq!(lab.told.all(), ["waits -"]);
        // Another one that cannot be reached holds nothing up.
        assert_eq!(stands(&mut lab, &[], &["studio"]), Some(0));
        assert_eq!(lab.told.all(), ["waits -", "takes back D1/1"]);
    }

    #[test]
    fn the_person_is_told_once_each_time_something_begins_to_wait_until_nothing_does() {
        let mut lab = Lab::new(false, "");
        let config = "language = \"ja\"\nreports.at = []\nmodels.secretary.kind = \"claude\"";
        lab.serve.config = Config::parse(config).unwrap();
        assert_eq!(lab.count(), Some(0));
        assert!(lab.told.all().is_empty());
        lab.asks(1);
        assert_eq!(lab.count(), Some(1));
        lab.asks(2);
        assert_eq!(lab.count(), Some(2));
        lab.drops(1);
        // As after a restart.
        lab.serve.consent = Consent::open(&lab.serve.places, Limits::default()).unwrap();
        assert_eq!(lab.count(), Some(1));
        assert_eq!(lab.told.all(), ["waits ja"]);
        lab.drops(2);
        assert_eq!(lab.count(), Some(0));
        assert_eq!(lab.count(), Some(0));
        lab.asks(3);
        lab.count();
        assert_eq!(lab.told.all(), ["waits ja", "takes back D1/1", "waits ja"]);
    }

    #[test]
    fn a_question_whose_time_came_goes_on_waiting_for_the_person() {
        let mut lab = Lab::new(false, "");
        lab.asks(1);
        assert_eq!(lab.count(), Some(1));
        let comes_up = json!({ "task": "1@2", "at": "now" });
        lab.serve.ask_tasks("edit", comes_up).unwrap();
        assert_eq!(lab.count(), Some(1));
        assert_eq!(lab.told.all(), ["waits -"]);
    }

    #[test]
    fn what_cannot_wait_is_told_by_itself_and_not_as_something_that_waits() {
        let mut lab = Lab::new(false, "");
        let now = Timestamp::now();
        let after = |seconds| now + SignedDuration::from_secs(seconds);
        for _ in 0..2 {
            let add = json!({ "title": "x", "why": "x", "next": "y" });
            lab.serve.ask_tasks("add", add).unwrap();
        }
        for n in 1..=2 {
            let ask = json!({
                "task": format!("{n}@1"), "question": "Which one?",
                "until": format!("+{n}h"), "because": "The courier leaves",
            });
            lab.serve.ask_tasks("ask", ask).unwrap();
        }
        assert_eq!(lab.count_at(now), Some(2));
        assert!(lab.told.all().is_empty(), "more may come in a moment");
        lab.count_at(after(61));
        let told = lab.told.all();
        assert_eq!(told.len(), 1);
        assert!(told[0].starts_with("calls: 2 things on the Desk cannot wait"));
        lab.drops(1);
        assert_eq!(lab.count_at(after(70)), Some(1));
        assert!(lab.told.all()[1].starts_with("D1/1 now says: One thing"));
        lab.drops(2);
        assert_eq!(lab.count_at(after(80)), Some(0));
        assert_eq!(lab.told.all()[2..], ["takes back D1/1"]);
    }

    /// That time of tomorrow, here.
    fn tomorrow(hour: i8, minute: i8) -> Timestamp {
        let day = Timestamp::now()
            .to_zoned_datetime(TimeZone::system())
            .date()
            .tomorrow()
            .unwrap();
        let at = day.at(hour, minute, 0, 0);
        at.to_zoned_datetime(TimeZone::system())
            .unwrap()
            .timestamp()
    }

    fn times(at: &[&str], daily: &[&str]) -> crate::config::Times {
        let of = |times: &[&str]| crate::config::times_of(times.iter().copied()).unwrap();
        crate::config::Times {
            at: of(at),
            daily: of(daily),
        }
    }

    impl Lab {
        /// What a look at the work does about reports and the messages.
        fn looks_at(&mut self, now: Timestamp) {
            self.serve.write_reports(now);
            self.serve.word_reports(now).unwrap();
            self.count_at(now);
            self.count_at(now);
        }

        /// As after a restart.
        fn opens_again(&mut self) {
            self.serve.reports = Reports::open(&self.serve.places).unwrap();
            self.serve.attention = Attention::open(&self.serve.places).unwrap();
        }
    }

    #[test]
    fn a_report_asks_about_what_waits_and_is_told_of_once() {
        let mut lab = Lab::new(false, "");
        lab.serve.config.reports = times(&["08:30", "12:30", "18:00"], &[]);
        lab.looks_at(Timestamp::now());
        lab.asks(1);
        lab.looks_at(tomorrow(8, 0));
        // One of the times today may be over by then, but that is one report.
        let before = lab.told.all().len();
        assert!(before <= 1);
        assert!(
            lab.told
                .all()
                .iter()
                .all(|one| one.starts_with("calls: Your report"))
        );
        lab.asks(2);
        for minute in [30, 31, 59] {
            lab.looks_at(tomorrow(8, minute));
            lab.opens_again();
        }
        // The next has nothing new to ask, and nothing else rings for it.
        lab.looks_at(tomorrow(12, 30));
        lab.looks_at(tomorrow(13, 0));
        let told = lab.told.all().split_off(before);
        assert_eq!(told[0], "calls: Your report is ready.");
        assert_eq!(
            told.len(),
            1 + before,
            "the one before is taken back: {told:?}"
        );
        lab.asks(3);
        lab.looks_at(tomorrow(18, 1));
        let told = lab.told.all().split_off(before + told.len());
        assert_eq!(told[0], "calls: Your report is ready.");
    }

    #[test]
    fn reports_that_come_close_to_each_other_are_told_of_together_once() {
        let mut lab = Lab::new(false, "");
        lab.serve.config.reports = times(&["20:45"], &["21:00"]);
        lab.looks_at(Timestamp::now() - SignedDuration::from_mins(1));
        lab.asks(1);
        lab.reported("studio/C1");
        let written = |lab: &Lab| lab.serve.reports.latest(9).unwrap().len();
        // Akasha slept through those of today, if there were any.
        lab.looks_at(tomorrow(20, 45));
        assert_eq!(written(&lab), 1);
        assert!(lab.told.all().is_empty(), "the other comes in a moment");
        lab.opens_again();
        for minute in [0, 1, 20] {
            lab.looks_at(tomorrow(21, minute));
        }
        assert_eq!(written(&lab), 2);
        let told = ["calls: Your report and your daily report are ready."];
        assert_eq!(lab.told.all(), told);
    }

    #[test]
    fn a_sign_in_that_ended_once_more_is_asked_about_once_more() {
        let mut lab = Lab::new(false, "");
        lab.serve.config.reports = times(&["08:30", "12:30"], &[]);
        lab.looks_at(Timestamp::now());
        let stands = |lab: &mut Lab, ended: &[&str]| {
            let signed_out = SignedOut {
                ended: ended.iter().map(|id| (*id).to_owned()).collect(),
                ..SignedOut::default()
            };
            lab.serve.take(Event::SignedOut(signed_out)).unwrap();
        };
        stands(&mut lab, &["hub"]);
        lab.looks_at(tomorrow(8, 30));
        let before = lab.serve.reports.latest(9).unwrap().len();
        stands(&mut lab, &[]);
        lab.looks_at(tomorrow(9, 0));
        stands(&mut lab, &["hub"]);
        lab.looks_at(tomorrow(12, 30));
        let last = lab.serve.reports.latest(9).unwrap();
        assert_eq!(last.len(), before + 1);
        assert_eq!(last[0].body.waits, ["account:hub"]);
    }

    /// What the secretary answers when it is asked for words, and the
    /// questions put to it.
    fn answers(lab: &mut Lab, answer: &str) -> Arc<std::sync::Mutex<Vec<String>>> {
        let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (noted, answer) = (asked.clone(), answer.to_owned());
        lab.serve.words = Arc::new(move |_, _, question| {
            noted.lock().unwrap().push(question.into());
            Ok(answer.clone())
        });
        asked
    }

    /// One task that is done and one that asks, with a report on both tomorrow.
    fn to_report(answer: &str) -> (Lab, Arc<std::sync::Mutex<Vec<String>>>) {
        let mut lab = Lab::new(false, "");
        lab.serve.config.reports = times(&["18:00"], &[]);
        let asked = answers(&mut lab, answer);
        lab.looks_at(Timestamp::now() - SignedDuration::from_mins(1));
        lab.reported("studio/C1");
        lab.asks(2);
        (lab, asked)
    }

    const PACKED: &str = r#"{"passages":[{"text":"The proofs can go out once you chose.",
        "from":[{"source":"task:1","words":"Packed"},{"source":"task:2","words":"Which one?"}]}]}"#;

    #[test]
    fn the_secretary_puts_a_report_into_words_by_what_it_tells_of() {
        let (mut lab, asked) = to_report(PACKED);
        for minute in [0, 1, 5] {
            lab.looks_at(tomorrow(18, minute));
            lab.opens_again();
        }
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "once, whatever follows");
        for part in ["Pack the proofs", "Packed", "Which one?"] {
            assert!(asked[0].contains(part), "{part}");
        }
        let last = lab.serve.reports.latest(1).unwrap().remove(0);
        let passages = last.passages.unwrap();
        assert_eq!(passages[0].text, "The proofs can go out once you chose.");
        assert_eq!(passages[0].from.len(), 2);
        assert_eq!(lab.told.all(), ["calls: Your report is ready."]);
    }

    /// A tracker on which a new item can be made, and nothing else.
    struct Made;

    impl tasks::Tracker for Made {
        fn create(&self, title: &str, _: &str, _: &str) -> tasks::Result<tasks::Item> {
            Ok(tasks::Item {
                id: title.into(),
                url: None,
                title: title.into(),
                body: None,
                stage: tasks::Stage::NotStarted,
                takes_words: true,
                comments: Vec::new(),
                comments_more: false,
            })
        }

        fn list_open(&self) -> tasks::Result<Vec<tasks::Item>> {
            unreachable!()
        }

        fn read(&self, _: &str, _: bool) -> tasks::Result<tasks::Item> {
            unreachable!()
        }

        fn once_there(&self, _: tasks::Edit) -> tasks::Edit {
            unreachable!()
        }

        fn change(&self, _: &str, _: &tasks::Edit, _: &str) -> tasks::Result<()> {
            unreachable!()
        }

        fn comment(&self, _: &str, _: &str, _: &str) -> tasks::Result<()> {
            unreachable!()
        }
    }

    #[test]
    fn what_comes_of_the_tasks_on_a_board_is_reported_by_its_name_or_without_words() {
        for tracker in [
            "{ kind = \"github-project\", account = \"github\", board = \"Studio\" }",
            "{ kind = \"linear\", account = \"linear\", team = \"Studio\" }",
        ] {
            let mut lab = Lab::new(false, "");
            let asked = answers(&mut lab, r#"{"passages":[]}"#);
            let config = format!("models.secretary.kind = \"claude\"\ntasks.tracker = {tracker}");
            lab.serve.config = Config::parse(&config).unwrap();
            lab.serve.config.reports = times(&[], &["18:00"]);
            lab.looks_at(Timestamp::now() - SignedDuration::from_mins(1));
            let board = lab.serve.config.tasks.board().unwrap().clone();
            lab.serve.outside.set_board(Some(&board));
            lab.serve.tasks.show_items_at(Some(board.place()));
            let there = Tasks::open(&lab.serve.places.tasks()).unwrap();
            let mut there = there.with_items_at(board.place(), Some(Box::new(Made)));
            for (title, days) in [("Dry the proofs", 1), ("Pour the glaze", 3)] {
                let at = tomorrow(9, 0) + SignedDuration::from_hours(24 * days);
                let add = json!({ "title": title, "brief": true, "at": at.to_string() });
                let Value::Object(add) = add else {
                    unreachable!("an object");
                };
                there.handle("add", add, Moment::current).unwrap();
            }

            // Nothing but the times is known before the board was read.
            lab.looks_at(tomorrow(18, 0));
            let report = lab.serve.reports.latest(1).unwrap().remove(0);
            let of = |steps: &[Step]| steps.iter().map(|step| step.task).collect::<Vec<_>>();
            assert_eq!(of(&report.body.tomorrow), [1], "{tracker}");
            assert_eq!(of(&report.body.ahead), [2], "{tracker}");
            assert_eq!(report.passages, Some(Vec::new()));
            assert!(asked.lock().unwrap().is_empty(), "{tracker}");

            let titles = [(1, "Dry the proofs"), (2, "Pour the glaze")];
            let titles = titles.map(|(id, title)| (id, title.to_owned()));
            lab.serve.outside.note_read(&board, HashMap::from(titles));
            let sources = lab.serve.sources_of_report(&report).unwrap();
            let shown = sources.iter().map(|source| {
                let shown = &source.shown;
                (shown["title"].clone(), shown["why_it_is_listed"].clone())
            });
            let meant = [
                (json!("Dry the proofs"), json!("comes tomorrow")),
                (json!("Pour the glaze"), json!("comes later")),
            ];
            assert_eq!(shown.collect::<Vec<_>>(), meant, "{tracker}");
        }
    }

    #[test]
    fn a_report_is_told_of_only_once_its_words_are_there_or_cannot_come() {
        let (mut lab, _) = to_report(PACKED);
        let now = tomorrow(18, 0);
        lab.serve.write_reports(now);
        // As while the secretary thinks.
        let id = lab.serve.reports.latest(1).unwrap()[0].id;
        let waits = lab.serve.waits(now).unwrap();
        lab.serve.wording.insert(id);
        lab.serve.word_reports(now).unwrap();
        lab.serve.call(&waits, now);
        assert!(!lab.serve.calling);
        // This program ended meanwhile, and nobody answers any more.
        lab.serve.wording.clear();
        lab.looks_at(tomorrow(18, 30));
        let last = lab.serve.reports.latest(1).unwrap().remove(0);
        assert_eq!(last.unwritten.as_deref(), Some("too_late"));
        assert_eq!(lab.told.all(), ["calls: Your report is ready."]);
    }

    #[test]
    fn an_old_correction_goes_without_another_one() {
        let mut lab = Lab::new(false, "");
        let at = Timestamp::now() - SignedDuration::from_hours(24 * 31);
        let old = attention::Correction {
            wait: "question:1.2".into(),
            task: Some(1),
            said: attention::Corrected::Sooner,
            seen: at,
            at,
        };
        lab.serve.attention.note_corrected(&old).unwrap();
        lab.serve.clean().unwrap();
        let left = lab.serve.attention.corrections(Timestamp::MIN);
        assert_eq!(left.unwrap(), []);
    }

    #[test]
    fn what_was_erased_while_the_secretary_thought_does_not_come_back() {
        let (mut lab, asked) = to_report(r#"{"passages":[]}"#);
        let now = tomorrow(18, 0);
        lab.serve.write_reports(now);
        let id = lab.serve.reports.latest(1).unwrap()[0].id;
        lab.serve.wording.insert(id);
        let record = Record {
            kind: "task".into(),
            id: 1,
        };
        let said = Passage {
            text: "Packed.".into(),
            from: vec![record.clone()],
        };
        assert!(lab.serve.tasks.erase(1).unwrap());
        let worded = Event::Worded(id, vec![record], Ok(vec![said]));
        lab.serve.take(worded).unwrap();
        assert_eq!(lab.serve.reports.latest(1).unwrap()[0].passages, None);
        lab.looks_at(now);
        let asked = asked.lock().unwrap();
        assert!(asked.len() == 1 && !asked[0].contains("Packed"));
    }

    #[test]
    fn a_run_that_failed_over_an_answer_to_one_part_is_tried_again() {
        let mut lab = Lab::new(false, "");
        let add = json!({ "title": "Away", "brief": true });
        lab.serve.ask_tasks("add", add).unwrap();
        let parts = json!([{ "ask": "Rin" }, { "ask": "Mika" }]);
        let ask = json!({ "task": "1@1", "question": "What now?", "parts": parts });
        lab.serve.ask_tasks("ask", ask).unwrap();
        let answer = json!({ "task": "1@2", "part": "1", "answer": "Another day" });
        lab.serve.ask_tasks("answer", answer).unwrap();
        let hold = json!({ "task": "1@3", "until": "+30m" });
        let held = lab.serve.ask_tasks("hold", hold).unwrap();
        let hold = held["task"]["hold"]["id"].as_str().unwrap();
        let failed = Ended::with(Outcome::Failed);
        lab.serve.follow_task(1, hold, 1, &failed).unwrap();
        let due = lab.serve.ask_tasks("due", json!({})).unwrap();
        assert_eq!(due["due"][0]["reason"], "answered");
    }

    #[test]
    fn what_akasha_asks_about_the_work_leaves_the_open_parts_to_be_answered() {
        let asks = |lab: &mut Lab| {
            let shown = lab.serve.ask_tasks("show", json!({ "task": "1" })).unwrap();
            let task = shown["task"].clone();
            assert_eq!(
                (&task["state"], &task["question"]),
                (&json!("asking"), &json!("What now?"))
            );
            let open = task["parts"].as_array().unwrap().iter();
            let open = open.filter(|part| part["answer"].is_null());
            let open: Vec<String> = open.map(|part| part["ask"].to_string()).collect();
            (task["ref"].as_str().unwrap().to_owned(), open)
        };
        let mut lab = Lab::new(false, "");
        let add = json!({ "title": "Away", "brief": true });
        lab.serve.ask_tasks("add", add).unwrap();
        let parts = json!([{ "ask": "Rin" }, { "ask": "Mika" }, { "ask": "Sora" }]);
        let ask = json!({ "task": "1@1", "question": "What now?", "parts": parts });
        lab.serve.ask_tasks("ask", ask).unwrap();
        for (run, part) in [(7, "1"), (8, "2")] {
            let (reference, _) = asks(&mut lab);
            let answer = json!({ "task": reference, "part": part, "answer": "Another day" });
            let answered = lab.serve.ask_tasks("answer", answer).unwrap();
            let hold = json!({ "task": answered["task"]["ref"], "until": "+30m" });
            let held = lab.serve.ask_tasks("hold", hold).unwrap();
            let hold = held["task"]["hold"]["id"].as_str().unwrap();
            let refused = Ended {
                refused: 1,
                ..Ended::with(Outcome::Failed)
            };
            lab.serve.follow_task(1, hold, run, &refused).unwrap();
        }
        let (reference, open) = asks(&mut lab);
        assert_eq!(open.len(), 2, "{open:?}");
        assert!(open[0].contains("Sora") && open[1].contains("Run 8 was refused"));

        // As where every attempt moved nothing.
        lab.serve
            .put_question(&reference, None, "Should it try again?")
            .unwrap();
        let (_, open) = asks(&mut lab);
        assert!(open[0].contains("Sora") && open[1].contains("try again"));
    }

    #[test]
    fn nobody_is_asked_about_a_report_that_was_read_or_a_question_it_does_not_hold() {
        let (mut lab, asked) = to_report(PACKED);
        let now = tomorrow(18, 0);
        lab.serve.write_reports(now);
        let report = lab.serve.reports.latest(1).unwrap().remove(0);
        let names = |lab: &mut Lab| {
            let sources = lab.serve.sources_of_report(&report).unwrap();
            let names = sources.iter().map(|source| source.record.id);
            names.collect::<Vec<_>>()
        };
        assert_eq!(names(&mut lab), [1, 2]);
        let shown = lab.serve.ask_tasks("show", json!({ "task": "2" })).unwrap();
        let again = json!({ "task": shown["task"]["ref"], "question": "Which glaze?" });
        lab.serve.ask_tasks("ask", again).unwrap();
        assert_eq!(names(&mut lab), [1]);

        lab.serve.reports.read(report.id, now).unwrap();
        lab.serve.word_reports(now).unwrap();
        assert!(asked.lock().unwrap().is_empty());
        let last = lab.serve.reports.latest(1).unwrap().remove(0);
        assert_eq!(last.unwritten.as_deref(), Some("read_already"));
    }

    /// The person can erase a task between the look at it and the writing.
    #[test]
    fn words_that_were_written_while_their_task_was_erased_go_as_well() {
        let (mut lab, _) = to_report(PACKED);
        lab.looks_at(tomorrow(18, 0));
        let worded = lab.serve.reports.latest(1).unwrap().remove(0);
        let from = worded.passages.unwrap().remove(0).from;
        lab.serve.take_back_words(worded.id, &from).unwrap();
        let words = |lab: &Lab| lab.serve.reports.latest(1).unwrap().remove(0).passages;
        assert!(words(&lab).is_some(), "nothing is gone");
        assert!(lab.serve.tasks.erase(1).unwrap());
        lab.serve.take_back_words(worded.id, &from).unwrap();
        assert_eq!(words(&lab), None);
    }

    #[test]
    fn an_agent_that_could_not_work_a_while_ago_is_asked_again() {
        let (mut lab, asked) = to_report(PACKED);
        let now = Timestamp::now();
        let code = Error::SignedOut.code();
        let records = &lab.serve.records;
        records
            .note_failure(standing::SECRETARY, code, now, now)
            .unwrap();
        lab.serve.write_reports(tomorrow(18, 0));
        let one = lab.serve.reports.latest(1).unwrap().remove(0);
        let why = lab.serve.leaves_unworded(&one, one.at);
        assert_eq!(why.unwrap(), None);
        let soon = Written { at: now, ..one };
        let why = lab.serve.leaves_unworded(&soon, now);
        assert_eq!(why.unwrap(), Some("signed_out"));
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_report_goes_without_words_that_do_not_hold_or_did_not_come() {
        let (mut lab, asked) = to_report(&PACKED.replace("Packed", "Lost"));
        lab.looks_at(tomorrow(18, 0));
        assert_eq!(asked.lock().unwrap().len(), 1);
        let (mut mute, _) = to_report("");
        mute.serve.words = Arc::new(|_, _, _| Err(Error::SignedOut));
        mute.looks_at(tomorrow(18, 0));
        for (lab, why) in [(lab, "not_by_the_records"), (mute, "signed_out")] {
            let last = lab.serve.reports.latest(1).unwrap().remove(0);
            assert_eq!(last.passages, None);
            assert_eq!(last.unwritten.as_deref(), Some(why));
            assert_eq!(last.body.waits.len(), 1, "the report is there");
            assert_eq!(lab.told.all(), ["calls: Your report is ready."]);
        }
    }

    #[test]
    fn the_secretary_is_not_asked_for_words_beyond_the_runs_of_a_day() {
        let (mut lab, asked) = to_report(PACKED);
        lab.serve.config.models.secretary.per_day = Some(1);
        let now = Timestamp::now();
        let call = lab
            .serve
            .records
            .call(Role::Secretary, "", 9, run::midnight(), now);
        assert!(call.unwrap());
        lab.looks_at(tomorrow(18, 0));
        assert!(asked.lock().unwrap().is_empty());
        let last = lab.serve.reports.latest(1).unwrap().remove(0);
        assert_eq!(last.unwritten.as_deref(), Some("daily_limit"));
        // Nor does a task get a run that the words already took.
        assert_eq!(lab.serve.situation(&[]).unwrap().today, 1);
        assert!(lab.serve.held_back(now).unwrap().is_some());
    }

    /// A run is started by the count this loop read a moment before, so a
    /// thread must not change it in between.
    #[test]
    fn words_are_counted_before_anybody_thinks_about_them() {
        let (mut lab, _) = to_report(PACKED);
        let now = tomorrow(18, 0);
        lab.serve.write_reports(now);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let wait = std::sync::Mutex::new(wait);
        lab.serve.words = Arc::new(move |_, _, _| {
            let _ = wait.lock().unwrap().recv();
            Err(Error::SignedOut)
        });
        lab.serve.word_reports(now).unwrap();
        assert_eq!(lab.serve.situation(&[]).unwrap().today, 1);
        drop(go);
    }

    #[test]
    fn a_report_does_not_tell_of_the_dream() {
        let mut lab = Lab::new(false, "");
        lab.serve.config.reports = times(&["18:00"], &["18:00"]);
        lab.looks_at(Timestamp::now() - SignedDuration::from_mins(1));
        lab.reported("studio/C1");
        lab.serve.records.dream_in(1).unwrap();
        lab.looks_at(tomorrow(18, 0));
        assert_eq!(lab.serve.reports.latest(9).unwrap(), []);
    }

    #[test]
    fn a_source_that_fell_silent_cannot_wait() {
        let mut lab = Lab::new(false, "");
        let now = Timestamp::now();
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        let signed_out = SignedOut {
            ended: ids(&["hub"]),
            silent: ids(&["hub"]),
            in_doubt: ids(&[]),
        };
        lab.serve.take(Event::SignedOut(signed_out)).unwrap();
        assert_eq!(lab.count_at(now), Some(1));
        lab.count_at(now + SignedDuration::from_secs(61));
        let told = ["calls: One thing on the Desk cannot wait."];
        assert_eq!(lab.told.all(), told);
    }

    #[test]
    fn who_was_told_of_an_action_in_private_is_not_told_again_that_something_waits() {
        let mut lab = Lab::new(false, "");
        let (thread, now) = ("conversation:studio/D1/1.5", Timestamp::now());
        let heard = consent::Said {
            target: None,
            conversation: Some(thread.into()),
            ..said("1", Origin::Person, "Tell them.")
        };
        lab.serve.consent.hear(thread, &heard, now).unwrap();
        let action = Action {
            subject: thread.into(),
            ..post("a")
        };
        (lab.serve.consent)
            .ask(&action, &Studio::default(), now)
            .unwrap();
        (lab.serve.consent)
            .verdict("a", 1, consent::Verdict::Ask, "so", now)
            .unwrap();
        assert_eq!(lab.count(), Some(1), "it waits all the same");
        lab.tells(now);
        assert_eq!(lab.count(), Some(1));
        assert_eq!(lab.told.all(), ["asks studio/D1/1.5 a"]);
        lab.asks(1);
        assert_eq!(lab.count(), Some(2));
        lab.drops(1);
        assert_eq!(lab.count(), Some(1));
        let told = ["waits -", "takes back D1/2"];
        assert_eq!(lab.told.all()[1..], told);
    }

    #[test]
    fn a_conversation_is_told_that_an_answer_waits_and_what_came_of_it() {
        let mut lab = Lab::new(false, "");
        let (thread, now) = ("conversation:studio/C1/1.5", Timestamp::now());
        let heard = said("1", Origin::Person, "Tell them.");
        lab.serve.consent.hear(thread, &heard, now).unwrap();
        let action = Action {
            subject: thread.into(),
            ..post("a")
        };
        let asked = lab.serve.consent.ask(&action, &Studio::default(), now);
        assert_eq!(asked.unwrap(), Answer::Waiting);
        lab.tells(now);
        assert_eq!(lab.told.all(), Vec::<String>::new());
        let asked = (lab.serve.consent).verdict("a", 1, consent::Verdict::Ask, "so", now);
        assert_eq!(asked.unwrap(), Taken::Yes);
        lab.tells(now);
        assert_eq!(lab.tells(now), None);
        assert_eq!(lab.told.all(), ["asks studio/C1/1.5 a"]);
        lab.serve.consent.refuse("a", 1, now).unwrap();
        lab.tells(now);
        // It is not asked about without a pause.
        let again = lab.tells(now).unwrap();
        assert!(again > now);
        let settled = "C1/2.5 a Refused";
        assert_eq!(lab.told.all()[1..], [settled]);
        lab.tells(again);
        assert_eq!(lab.tells(again), None);
        assert_eq!(lab.told.all()[1..], [settled, settled]);
    }

    #[test]
    fn a_conversation_that_cannot_be_told_is_left_alone_after_a_while() {
        let mut lab = Lab::new(false, "");
        let (thread, now) = ("conversation:studio/C1/1.5", Timestamp::now());
        let heard = said("1", Origin::Person, "Tell them.");
        lab.serve.consent.hear(thread, &heard, now).unwrap();
        let action = Action {
            subject: thread.into(),
            ..post("a")
        };
        (lab.serve.consent)
            .ask(&action, &Studio::default(), now)
            .unwrap();
        (lab.serve.consent)
            .verdict("a", 1, consent::Verdict::Ask, "so", now)
            .unwrap();
        let mut pauses = Vec::new();
        while let Some(notice) = lab.serve.consent.notices(now).unwrap().pop() {
            lab.serve.notice_later.clear();
            let failed = Noticed::Asked(Posting::Not);
            lab.serve.note_notice(&notice, failed, now).unwrap();
            let later = lab.serve.notice_later.get("a");
            pauses.extend(later.map(|&at| at.duration_since(now).as_mins()));
        }
        assert_eq!(pauses, [1, 2, 4, 8, 16]);
    }

    #[test]
    fn only_the_person_s_words_to_the_secretary_are_told_that_no_run_could_handle_them() {
        let mut lab = Lab::new(false, "");
        let typed = json!({ "person": true, "by": "person" });
        let overheard = lab.says("PX-17 is dry", typed);
        let to_it = json!({ "person": true, "by": "person", "mentions": true });
        let said = lab.says("Is PX-17 dry?", to_it);
        lab.serve.give_up(&[overheard, said], None).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while lab.told.all().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        // Both are told side by side, so the wrong one would be a moment late.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(lab.told.all(), [format!("stuck-{said} studio/C1/1.5")]);
    }

    #[test]
    fn a_conversation_is_shown_what_is_done_for_it_until_the_run_is_over() {
        let mut lab = Lab::new(false, "");
        let to_it = json!({ "person": true, "by": "person", "mentions": true });
        let n = lab.says("Is PX-17 dry?", to_it);
        lab.triage(n);
        let conversation = "studio/C1/1.5".to_owned();
        let job = Job::Conversation {
            conversation,
            items: vec![n],
            person: true,
            reports: Vec::new(),
        };
        let run = lab.serve.records.create(&job, Timestamp::now()).unwrap();
        std::fs::create_dir_all(lab.serve.places.run(run)).unwrap();
        let running = lab.serve.records.unsettled().unwrap();
        progress::leave(&lab.serve.places, run, Some("I look it up.")).unwrap();
        lab.serve.show_lines(&running);
        let until = Instant::now() + Duration::from_secs(10);
        // What gathers meanwhile is shown as one, so each is waited for.
        let wait_for = |lab: &Lab, line: &str| {
            let line = format!("shows studio/C1/1.5 {line}");
            while lab.told.all().last() != Some(&line) {
                assert!(Instant::now() < until, "{:?}", lab.told.all());
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait_for(&lab, "I look it up.");
        lab.serve.show_lines(&[]);
        wait_for(&lab, "-");
        // The next one is heard before any run began.
        let to_it = json!({ "person": true, "by": "person", "mentions": true });
        let n = lab.says("And PX-18?", to_it);
        lab.triage(n);
        wait_for(&lab, "is thinking…");
    }

    #[test]
    fn an_entry_without_words_says_nothing() {
        let says = |entry| !says_nothing(&entry);
        let errand = format!("{ERRAND}12");
        assert!(!says(
            json!({ "event": "edit", "note": errand, "before": { "at": null } })
        ));
        assert!(!says(json!({ "event": "hold", "by": "akasha" })));
        assert!(says(
            json!({ "event": "edit", "note": format!("{errand}. Send it") })
        ));
        assert!(says(json!({ "event": "hold", "note": "Send it" })));
        assert!(says(
            json!({ "event": "edit", "before": { "next": "Print" } })
        ));
        assert!(says(json!({ "event": "add" })));
    }
}
