use super::{Choice, Crew, Question};
use crate::agent::{Launch, Talk};
use crate::config::{AgentKind, Config};
use crate::error::{Error, Result};
use crate::journal::{Kind, Writer};
use crate::places::Places;
use crate::program;
use crate::records::{Ended, Outcome, Records, Whose, errand_subject};
use crate::run::{asked_for, note_processes, spoken_outcome, standing, take_turn, usage};
use acp_adapter::acp::schema::ProtocolVersion;
use acp_adapter::acp::v1::ConnectionTo;
use acp_adapter::acp::v1::schema::{
    ContentBlock, InitializeRequest, LoadSessionRequest, NewSessionRequest, PermissionOptionKind,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionId, SessionNotification, ToolCallContent,
};
use acp_adapter::acp::{self, Agent, Client, ConnectTo};
use acp_adapter::adapter::ext::UsageLimitsChangedNotification;
use jiff::Timestamp;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How often an answer or the wish to stop is looked for.
const GLANCE: Duration = Duration::from_millis(500);

/// What every errand comes with.
const STANDING: &str = "\
You carry out one errand for a person. Their secretary, another AI, wrote it \
down, and nobody watches you work. The secretary reads your last message and \
nothing else, so end with what you did, what came of it, with links, and what \
is left. Say plainly what you did not do or could not check. Write that \
message in English, what you ask the person in the language they read, and \
what you make in the language of the place it is for.

Change a repository only in a workspace or worktree of your own, made the way \
the person's instructions say if they do, and leave their checkout as it was: \
they may be working there.

Merge or release something only when the errand asks for it. When a change or \
its description would tell of a vulnerability in a public repository, ask \
before you publish it. Ask with the means you have for a question: it reaches \
the person, who may take hours to answer. They can only choose one of the \
answers you offer. When you need words of theirs, end with the question, and \
you may be asked to go on once there is an answer.";

fn instructions(reads: Option<&str>) -> String {
    match reads {
        Some(reads) => format!("{STANDING}\n\n{reads}"),
        None => STANDING.into(),
    }
}

/// Carries out the errand in this process, with the agent as the person
/// would start it.
pub(crate) fn carry_out(
    places: &Places,
    records: &Records,
    id: i64,
    dir: &Path,
    journal: &Arc<Mutex<Writer>>,
) -> Result<Ended> {
    let config = Config::read(&places.config())?;
    let there_is_none = || Error::configuration("there is no crew");
    let settings = config.models.crew.as_ref().ok_or_else(there_is_none)?;
    let crew = Crew::open(places)?;
    let wish = crew.errand(id)?.ok_or(Error::Unknown("errand"))?.wish;
    let failed = |code: &str| Ended {
        error: Some(code.into()),
        ..Ended::with(Outcome::Failed)
    };
    let Some(folder) = folder(&wish.folder) else {
        return Ok(failed("no_folder"));
    };
    let earlier = match wish.continues {
        None => None,
        Some(before) => match records.session(&errand_subject(before), settings.kind)? {
            // Without what was said before, the errand means something else.
            None => return Ok(failed("no_session")),
            session => session,
        },
    };
    journal
        .lock()
        .unwrap()
        .note(Kind::Prompt, &json!({ "text": wish.text }));
    let launch = Launch {
        kind: settings.kind,
        model: settings.model.clone(),
        program: program::find(&settings.program())?.path,
        own: None,
        gate: None,
    };
    let shift = Shift {
        places: places.clone(),
        records,
        crew: Arc::new(Mutex::new(crew)),
        errand: id,
        kind: settings.kind,
        folder,
        earlier,
        text: wish.text,
        instructions: instructions(config.reads().as_deref()),
        limit: settings.limit,
        journal: journal.clone(),
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let record = dir.join("processes");
    let spoken = runtime.block_on(async {
        tokio::spawn(note_processes(record));
        launch.talk(shift).await
    })?;
    drop(runtime);
    let outcome = spoken_outcome(spoken);
    match outcome {
        Outcome::Failed => Ok(failed("agent_failed")),
        outcome => Ok(Ended::with(outcome)),
    }
}

/// The folder as the person would write it.
fn folder(name: &str) -> Option<PathBuf> {
    let path = match name.strip_prefix('~') {
        Some(rest) => std::env::home_dir()?.join(rest.trim_start_matches('/')),
        None => name.into(),
    };
    path.canonicalize().ok().filter(|path| path.is_dir())
}

struct Shift<'a> {
    places: Places,
    records: &'a Records,
    crew: Arc<Mutex<Crew>>,
    errand: i64,
    kind: AgentKind,
    folder: PathBuf,
    /// The session it goes on with.
    earlier: Option<String>,
    text: String,
    instructions: String,
    limit: Duration,
    journal: Arc<Mutex<Writer>>,
}

impl Talk for Shift<'_> {
    type Answer = Outcome;

    async fn with(self, agent: impl ConnectTo<Client> + 'static) -> acp::Result<Outcome> {
        let begun = Arc::new(AtomicBool::new(false));
        let waiting = Arc::new(AtomicUsize::new(0));
        let (heard, hears) = (self.journal.clone(), begun.clone());
        let desk = Desk {
            crew: self.crew.clone(),
            errand: self.errand,
            journal: self.journal.clone(),
            waiting: waiting.clone(),
        };
        Client
            .v1()
            .on_receive_request(
                async move |request: RequestPermissionRequest,
                            responder,
                            cx: ConnectionTo<Agent>| {
                    let desk = desk.clone();
                    // What else the agent says arrives meanwhile.
                    cx.spawn(async move {
                        let answer = desk.ask(&request).await;
                        let _ = responder.respond(RequestPermissionResponse::new(answer));
                        Ok(())
                    })
                },
                acp::on_receive_request!(),
            )
            .on_receive_notification(
                async move |notification: SessionNotification, _cx| {
                    if hears.load(Ordering::Relaxed) {
                        heard.lock().unwrap().update(notification.update);
                    }
                    Ok(())
                },
                acp::on_receive_notification!(),
            )
            .on_receive_notification(
                {
                    let (places, kind) = (self.places.clone(), self.kind);
                    async move |told: UsageLimitsChangedNotification, _cx| {
                        // Wake holds errands back by it. A reading that cannot
                        // be kept leaves the last one in force.
                        if let Ok(records) = Records::open(&places) {
                            let usage = usage(&told.usage, Timestamp::now());
                            let _ = records.note_usage(Whose::Crew, kind, &usage);
                        }
                        Ok(())
                    }
                },
                acp::on_receive_notification!(),
            )
            .connect_with(agent, async move |cx| {
                let crew = self.crew.clone();
                let mut worked = Duration::ZERO;
                let over = async {
                    loop {
                        tokio::time::sleep(GLANCE).await;
                        if crew
                            .lock()
                            .unwrap()
                            .is_stopped(self.errand)
                            .unwrap_or(false)
                        {
                            return Outcome::Stopped;
                        }
                        if waiting.load(Ordering::Relaxed) == 0 {
                            worked += GLANCE;
                        }
                        if worked > self.limit {
                            return Outcome::TimedOut;
                        }
                    }
                };
                let mut over = std::pin::pin!(over);
                let session = tokio::select! {
                    session = self.open(&cx) => session?,
                    outcome = &mut over => return Ok(outcome),
                };
                begun.store(true, Ordering::Relaxed);
                take_turn(&cx, session, self.text.clone(), over).await
            })
            .await
    }
}

impl Shift<'_> {
    async fn open(&self, cx: &ConnectionTo<Agent>) -> acp::Result<SessionId> {
        cx.send_request(InitializeRequest::new(ProtocolVersion::V1))
            .block_task()
            .await?;
        let (folder, meta) = (self.folder.clone(), standing(&self.instructions));
        let session = match &self.earlier {
            Some(earlier) => {
                let request = LoadSessionRequest::new(earlier.clone(), folder).meta(meta);
                cx.send_request(request).block_task().await?;
                SessionId::new(earlier.clone())
            }
            None => {
                let request = NewSessionRequest::new(folder).meta(meta);
                cx.send_request(request).block_task().await?.session_id
            }
        };
        // Senses leaves out by it what the crew said.
        let subject = errand_subject(self.errand);
        let _ = self.records.keep_session(&subject, self.kind, &session.0);
        Ok(session)
    }
}

/// Puts what the agent asks before the person and waits for the answer.
#[derive(Clone)]
struct Desk {
    crew: Arc<Mutex<Crew>>,
    errand: i64,
    journal: Arc<Mutex<Writer>>,
    waiting: Arc<AtomicUsize>,
}

impl Desk {
    async fn ask(&self, request: &RequestPermissionRequest) -> RequestPermissionOutcome {
        let question = question(request);
        self.waiting.fetch_add(1, Ordering::Relaxed);
        let answer = self.wait(&question).await;
        self.waiting.fetch_sub(1, Ordering::Relaxed);
        let chosen = question
            .options
            .iter()
            .find(|choice| Some(&choice.id) == answer.as_ref());
        let what = json!({
            "what": question.what,
            "allowed": chosen.is_some_and(|choice| choice.allows),
            "answer": chosen.map(|choice| &choice.name),
        });
        self.journal.lock().unwrap().note(Kind::Permission, &what);
        match chosen {
            Some(choice) => {
                let option = choice.id.clone();
                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option))
            }
            None => RequestPermissionOutcome::Cancelled,
        }
    }

    /// Nothing when the errand was stopped.
    async fn wait(&self, question: &Question) -> Option<String> {
        let asked = self
            .crew
            .lock()
            .unwrap()
            .ask(self.errand, question, Timestamp::now());
        let id = asked.ok()?;
        loop {
            tokio::time::sleep(GLANCE).await;
            let crew = self.crew.lock().unwrap();
            if let Ok(Some(answer)) = crew.answer_to(id) {
                return Some(answer);
            }
            if crew.is_stopped(self.errand).unwrap_or(false) {
                return None;
            }
        }
    }
}

fn question(request: &RequestPermissionRequest) -> Question {
    let fields = &request.tool_call.fields;
    let mut detail: Vec<String> = Vec::new();
    for content in fields.content.iter().flatten() {
        match content {
            ToolCallContent::Content(content) => {
                if let ContentBlock::Text(text) = &content.content {
                    detail.push(text.text.clone());
                }
            }
            ToolCallContent::Diff(diff) => {
                detail.push(format!("{}\n{}", diff.path.display(), diff.new_text));
            }
            _ => {}
        }
    }
    if let Some(input) = &fields.raw_input {
        detail.extend(serde_json::to_string_pretty(input));
    }
    let options = request.options.iter().map(|option| Choice {
        id: option.option_id.0.to_string(),
        name: option.name.clone(),
        allows: matches!(
            option.kind,
            PermissionOptionKind::AllowOnce | PermissionOptionKind::AllowAlways
        ),
    });
    Question {
        what: asked_for(request),
        detail: detail.join("\n\n"),
        options: options.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::{Order, Wish};
    use crate::journal::{Entry, Journal};
    use acp_adapter::acp::v1::schema::{
        ContentChunk, InitializeResponse, NewSessionResponse, PermissionOption, PromptRequest,
        PromptResponse, SessionUpdate, StopReason, ToolCallUpdate, ToolCallUpdateFields,
    };

    struct Lab {
        _dir: tempfile::TempDir,
        places: Places,
    }

    impl Lab {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let places = Places::at(dir.path()).unwrap();
            let wish = Wish {
                task: 1,
                folder: "/".into(),
                text: "Print the proofs".into(),
                about: None,
                continues: None,
            };
            let crew = Crew::open(&places).unwrap();
            let now = Timestamp::now();
            crew.take(1, false, &[Order::Add(wish)], now).unwrap();
            crew.begin(1, 2, now).unwrap();
            Self { _dir: dir, places }
        }

        fn crew(&self) -> Crew {
            Crew::open(&self.places).unwrap()
        }

        /// Has an agent carry the errand out that asks before it prints, and
        /// the person do `then` once it asked.
        fn carry_out(
            &self,
            limit: Duration,
            then: impl Fn(&Crew, i64) + Send + 'static,
        ) -> Outcome {
            let records = Records::open(&self.places).unwrap();
            let journal = Writer::new(Journal::open(&self.places).unwrap(), 2);
            let shift = Shift {
                places: self.places.clone(),
                records: &records,
                crew: Arc::new(Mutex::new(self.crew())),
                errand: 1,
                kind: AgentKind::Codex,
                folder: "/".into(),
                earlier: None,
                text: "Print the proofs".into(),
                instructions: instructions(None),
                limit,
                journal: Arc::new(Mutex::new(journal)),
            };
            let crew = self.crew();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                tokio::spawn(async move {
                    loop {
                        if let Some(asked) = crew.questions().unwrap().first() {
                            return then(&crew, asked.id);
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                });
                shift.with(agent()).await.unwrap()
            })
        }

        fn entries(&self) -> Vec<Entry> {
            Journal::open(&self.places).unwrap().of_run(2, 1).unwrap()
        }
    }

    fn agent() -> impl ConnectTo<Client> + 'static {
        Agent
            .v1()
            .on_receive_request(
                async move |_: InitializeRequest, responder, _cx| {
                    responder.respond(InitializeResponse::new(ProtocolVersion::V1))
                },
                acp::on_receive_request!(),
            )
            .on_receive_request(
                async move |_: NewSessionRequest, responder, _cx| {
                    responder.respond(NewSessionResponse::new("s-1"))
                },
                acp::on_receive_request!(),
            )
            .on_receive_request(
                async move |request: PromptRequest, responder, cx: ConnectionTo<Client>| {
                    let link = cx.clone();
                    cx.spawn(async move {
                        let session = request.session_id;
                        let fields = ToolCallUpdateFields::new()
                            .title("Print")
                            .raw_input(json!({ "command": "print proofs" }));
                        let options = vec![
                            PermissionOption::new("y", "Yes", PermissionOptionKind::AllowOnce),
                            PermissionOption::new("n", "No", PermissionOptionKind::RejectOnce),
                        ];
                        let ask = RequestPermissionRequest::new(
                            session.clone(),
                            ToolCallUpdate::new("c", fields),
                            options,
                        );
                        let answer = link.send_request(ask).block_task().await?.outcome;
                        let said = match answer {
                            RequestPermissionOutcome::Selected(chosen) => {
                                format!("It said {}", chosen.option_id.0)
                            }
                            _ => {
                                return responder
                                    .respond(PromptResponse::new(StopReason::Cancelled));
                            }
                        };
                        let usage = json!({
                            "sessionId": "s-1", "agent": "codex",
                            "limits": [{ "label": "5h", "window": { "type": "unknown" },
                                         "percent": 40.0, "severity": "normal" }],
                        });
                        let usage: UsageLimitsChangedNotification =
                            serde_json::from_value(usage).unwrap();
                        link.send_notification(usage)?;
                        let chunk = ContentChunk::new(said.into());
                        link.send_notification(SessionNotification::new(
                            session,
                            SessionUpdate::AgentMessageChunk(chunk),
                        ))?;
                        responder.respond(PromptResponse::new(StopReason::EndTurn))
                    })
                },
                acp::on_receive_request!(),
            )
    }

    #[test]
    fn the_persons_answer_reaches_the_agent() {
        let lab = Lab::new();
        let outcome = lab.carry_out(Duration::from_secs(60), |crew, id| {
            assert_eq!(crew.questions().unwrap()[0].question.what, "print proofs");
            assert!(crew.answer(id, "n").unwrap());
        });
        assert_eq!(outcome, Outcome::Finished);
        let entries = lab.entries();
        let asked = entries.iter().find(|one| one.kind == Kind::Permission);
        assert_eq!(
            asked.unwrap().body,
            json!({ "what": "print proofs", "allowed": false, "answer": "No" })
        );
        let said = entries.iter().find(|one| one.kind == Kind::Message);
        assert_eq!(said.unwrap().body["text"], "It said n");
        let records = Records::open(&lab.places).unwrap();
        assert!(records.is_of_crew("p/s-1.jsonl").unwrap());
    }

    #[test]
    fn what_the_crew_tells_of_its_usage_limits_is_kept_apart_from_the_secretary_s() {
        let lab = Lab::new();
        let outcome = lab.carry_out(Duration::from_secs(60), |crew, id| {
            assert!(crew.answer(id, "y").unwrap());
        });
        assert_eq!(outcome, Outcome::Finished);
        let records = Records::open(&lab.places).unwrap();
        let kept = records.usage(Whose::Crew, AgentKind::Codex).unwrap();
        assert_eq!(kept.unwrap().limits[0].percent, 40.0);
        let secretary = records.usage(Whose::Secretary, AgentKind::Codex).unwrap();
        assert!(secretary.is_none());
    }

    #[test]
    fn an_errand_that_waits_for_an_answer_can_be_stopped() {
        let lab = Lab::new();
        let outcome = lab.carry_out(Duration::from_secs(60), |crew, _| {
            assert!(crew.stop(1, Timestamp::now()).unwrap());
        });
        assert_eq!(outcome, Outcome::Stopped);
    }

    #[test]
    fn the_time_the_person_takes_does_not_count() {
        let lab = Lab::new();
        let outcome = lab.carry_out(GLANCE, |crew, id| {
            let path = crew.0.path().unwrap().to_owned();
            std::thread::spawn(move || {
                std::thread::sleep(GLANCE * 5);
                let crew = Crew(rusqlite::Connection::open(path).unwrap());
                crew.answer(id, "y").unwrap();
            });
        });
        assert_eq!(outcome, Outcome::Finished);
    }

    #[test]
    fn the_crew_is_told_what_the_person_reads() {
        let told = instructions(Some("They read `ja`."));
        assert!(told.starts_with(STANDING) && told.ends_with("They read `ja`."));
        assert_eq!(instructions(None), STANDING);
    }

    #[test]
    fn a_folder_is_found_as_the_person_writes_it() {
        let home = std::env::home_dir().unwrap().canonicalize().unwrap();
        assert_eq!(folder("~"), Some(home.clone()));
        assert_eq!(folder("~/"), Some(home));
        assert_eq!(folder("/nowhere/at/all"), None);
        assert_eq!(folder("/dev/null"), None);
    }
}
