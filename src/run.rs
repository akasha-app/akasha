//! One run: a process of its own that starts the agent confined, gives it
//! one job and answers its permission requests. It outlives a restart of
//! Reflex, and its crash ends one run only.

use crate::components::Components;
use crate::config::{AgentKind, Config};
use crate::confine::{self, COMPONENTS, Policy, prepare};
use crate::error::{Error, Result};
use crate::permission::Rules;
use crate::places::{Places, make_private};
use crate::process::{self, Process};
use crate::program;
use crate::proxy::{Hosts, Proxy};
use crate::records::{CHANGES, Ended, Job, Outcome, Records};
use crate::skills;
use acp_adapter::acp::schema::ProtocolVersion;
use acp_adapter::acp::v1::ConnectionTo;
use acp_adapter::acp::v1::schema::{
    CancelNotification, InitializeRequest, LoadSessionRequest, Meta, NewSessionRequest,
    PromptRequest, RequestPermissionRequest, RequestPermissionResponse, SessionId,
    SessionNotification, StopReason,
};
use acp_adapter::acp::{self, Agent, Client, ConnectTo, ErrorCode};
use acp_adapter::{claude, codex, pi};
use jiff::Timestamp;
use serde_json::json;
use std::collections::HashSet;
use std::convert::Infallible;
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// Whose position in Senses the unattended runs share.
pub const CONSUMER: &str = "akasha";

/// How long an agent may take to end its turn when it is asked to.
const PATIENCE: Duration = Duration::from_secs(10);

/// The part of a run's temporary folder that the agent may use. The way to
/// the proxy and the wrapper lie beside it.
const OPENED: &str = "opened";

/// What a run takes over from the environment of Reflex. Anything else
/// stays outside, since the agent would see the keys in it.
const ENVIRONMENT: &[&str] = &[
    "HOME",
    "PATH",
    "USER",
    "LOGNAME",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TZ",
    "TZDIR",
    "LOCALE_ARCHIVE",
    "AKASHA_ARCHIVE",
    "AKASHA_GATE_DIR",
];

/// The command that starts the run as a process that does not end with this
/// one. The run uses `outer` for what is temporary, and removes it.
pub fn command(places: &Places, config: &Config, id: i64, outer: &Path) -> Result<Command> {
    let dir = places.run(id);
    make_private(&dir)?;
    let log = std::fs::File::create(dir.join("log"))?;
    std::os::unix::fs::symlink(outer, dir.join("tmp"))?;
    make_private(&outer.join(OPENED))?;
    let mut command = Command::new(std::env::current_exe()?);
    let further = config.agent.env.iter().map(String::as_str);
    let names = ENVIRONMENT.iter().copied().chain(further);
    command
        .arg("__run")
        .arg(id.to_string())
        .env_clear()
        .envs(names.filter_map(|name| Some((name, std::env::var_os(name)?))))
        .env("AKASHA_DATA", places.root())
        // acp-adapter hands the agent files from there.
        .env("TMPDIR", outer.join(OPENED))
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    // SAFETY: setsid is safe between fork and exec.
    unsafe {
        command.pre_exec(|| match libc::setsid() {
            -1 => Err(std::io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    Ok(command)
}

/// Becomes the agent with the state unattended runs use. The person signs it
/// in there once, apart from the agent they work with themselves.
pub fn by_hand(places: &Places, config: &Config, args: &[OsString]) -> Result<Infallible> {
    let kind = config.agent.kind;
    let work = places.work().join("by-hand");
    prepare(places, kind, &work)?;
    let name = match kind {
        AgentKind::Claude => "CLAUDE_CONFIG_DIR",
        AgentKind::Codex => "CODEX_HOME",
        AgentKind::Pi => PI_STATE,
    };
    let error = Command::new(program::find(&config.agent.program())?.path)
        .args(args)
        .env(name, places.agent(kind))
        .current_dir(work)
        .exec();
    Err(error.into())
}

/// Names the folder of Pi's state.
const PI_STATE: &str = "PI_CODING_AGENT_DIR";

/// Carries out the run in this process.
pub fn run(places: &Places, id: i64) -> Result<()> {
    let records = Records::open(places)?;
    let me = Process::current().ok_or(Error::Io(std::io::ErrorKind::NotFound))?;
    let Some(job) = records.begin(id, me)? else {
        return Err(Error::Malformed("there is no such run to begin".into()));
    };
    let worked = work(places, &records, &job, &places.run(id));
    clean_up(places, id);
    let ended = worked.unwrap_or_else(|error| {
        // The log is the person's own, beside the limits.
        eprintln!("akasha: {error}");
        Ended {
            error: Some(error.code().into()),
            ..Ended::with(Outcome::Failed)
        }
    });
    records.end(id, &ended, Timestamp::now())
}

/// Where a run notes every process it started.
fn processes(places: &Places, id: i64) -> PathBuf {
    places.run(id).join("processes")
}

/// Ends what the run started and did not end itself, and removes its
/// temporary folder.
pub fn clean_up(places: &Places, id: i64) {
    process::end(&confine::recorded(&processes(places, id)));
    if let Ok(outer) = std::fs::read_link(places.run(id).join("tmp")) {
        if let Ok(tmp) = outer.join(OPENED).canonicalize() {
            process::end(&confine::strays(&tmp));
        }
        let _ = std::fs::remove_dir_all(outer);
    }
}

fn work(places: &Places, records: &Records, job: &Job, dir: &Path) -> Result<Ended> {
    let config = Config::read(&places.config())?;
    let kind = config.agent.kind;
    let hosts = Hosts::new(&config.agent.hosts())
        .ok_or_else(|| Error::configuration("agent.hosts must hold names or name:port"))?;
    let work = places.work().join(job.subject());
    prepare(places, kind, &work)?;

    let outer = std::fs::read_link(dir.join("tmp"))?;
    let tmp = outer.join(OPENED);
    let home = tmp.join("home");
    write_home(&home)?;

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let components = Components::new(places);
    let skills = tmp.join("skills");
    let skills = runtime.block_on(install_skills(&components, &skills, config.runs.limit))?;
    let proxy = Proxy::new(hosts);
    let door = runtime.block_on(confine::open(&proxy, &outer))?;
    let record = dir.join("processes");
    let policy = Policy::of_run(places, &config, &work, &tmp, door, record.clone())?;
    let agent = program::find(&config.agent.program())?.path;
    let wrapper = policy.write_wrapper(&outer, &agent)?;

    let refused = Arc::new(AtomicU32::new(0));
    let talk = Talk {
        records,
        subject: job.subject(),
        kind,
        work: policy.work.clone(),
        instructions: instructions(&skills),
        prompt: prompt(job),
        rules: config.allow.clone(),
        refused: refused.clone(),
        limit: config.runs.limit,
    };
    let env: Vec<(OsString, OsString)> = vec![("HOME".into(), home.into())];
    let state = places.agent(kind);
    let model = config.agent.model.clone();
    let spoken = runtime.block_on(async {
        tokio::spawn(note_processes(record));
        match kind {
            AgentKind::Claude => {
                let helper = vec![std::env::current_exe()?.into(), "__permission".into()];
                let mut claude = claude::ClaudeConfig::new(helper);
                claude.program = wrapper;
                claude.model = model;
                claude.config_dir = Some(state);
                claude.env = env;
                // The account's own connectors would come along otherwise.
                claude.args = vec!["--strict-mcp-config".into()];
                Ok(talk.with(claude::adapter(claude)).await)
            }
            AgentKind::Codex => {
                let mut codex = codex::CodexConfig::new();
                codex.program = wrapper;
                codex.model = model;
                codex.home = Some(state);
                codex.env = env;
                // Its own sandbox cannot be applied inside this one, and its
                // apps are the account's connectors.
                codex.args = [
                    "--disable",
                    "apps",
                    "-c",
                    "sandbox_mode=\"danger-full-access\"",
                    "-c",
                    "approval_policy=\"on-request\"",
                ]
                .map(OsString::from)
                .into();
                Ok(talk.with(codex::adapter(codex)).await)
            }
            AgentKind::Pi => {
                let mut pi = pi::PiConfig::new();
                pi.program = wrapper;
                pi.model = model;
                pi.session_dir = Some(state.join("sessions"));
                pi.env = env;
                pi.env.push((PI_STATE.into(), state.into()));
                Ok(talk.with(pi::adapter(pi)).await)
            }
        }
    });
    let spoken: acp::Result<Outcome> =
        spoken.map_err(|error: std::io::Error| Error::from(error))?;
    // What still runs loses its way out before it is ended.
    drop(runtime);

    let outcome = match spoken {
        Ok(outcome) => outcome,
        Err(error) if error.code == ErrorCode::AUTH_REQUIRED => Outcome::SignedOut,
        Err(error) => {
            eprintln!("akasha: {error}");
            Outcome::Failed
        }
    };
    Ok(Ended {
        error: (outcome == Outcome::Failed).then(|| "agent_failed".into()),
        refused: refused.load(Ordering::Relaxed),
        hosts: proxy.refused(),
        ..Ended::with(outcome)
    })
}

struct Talk<'a> {
    records: &'a Records,
    subject: String,
    kind: AgentKind,
    work: PathBuf,
    instructions: String,
    prompt: String,
    rules: Rules,
    refused: Arc<AtomicU32>,
    limit: Duration,
}

impl Talk<'_> {
    /// Gives the agent its job and waits until it ended its turn.
    async fn with(self, agent: impl ConnectTo<Client> + 'static) -> acp::Result<Outcome> {
        let rules = self.rules.clone();
        let refused = self.refused.clone();
        let asked = Arc::new(Mutex::new(HashSet::new()));
        Client
            .v1()
            .on_receive_request(
                async move |request: RequestPermissionRequest, responder, _cx| {
                    let (answer, allows) = rules.answer(&request);
                    let call = request.tool_call.tool_call_id.0.to_string();
                    if !allows && asked.lock().unwrap().insert(call) {
                        refused.fetch_add(1, Ordering::Relaxed);
                        eprintln!("akasha: refused {}", asked_for(&request));
                    }
                    responder.respond(RequestPermissionResponse::new(answer))
                },
                acp::on_receive_request!(),
            )
            .on_receive_notification(
                async move |_: SessionNotification, _cx| Ok(()),
                acp::on_receive_notification!(),
            )
            .connect_with(agent, async move |cx| {
                let limit = Instant::now() + self.limit;
                let opened = tokio::time::timeout_at(limit, self.open(&cx)).await;
                let Ok(session) = opened else {
                    return Ok(Outcome::TimedOut);
                };
                let session = session?;
                let prompt = PromptRequest::new(session.clone(), vec![self.prompt.into()]);
                let mut turn = std::pin::pin!(cx.send_request(prompt).block_task());
                match tokio::time::timeout_at(limit, &mut turn).await {
                    Ok(answer) => Ok(match answer?.stop_reason {
                        StopReason::EndTurn => Outcome::Finished,
                        _ => Outcome::Stopped,
                    }),
                    Err(_) => {
                        cx.send_notification(CancelNotification::new(session))?;
                        let _ = tokio::time::timeout(PATIENCE, turn).await;
                        Ok(Outcome::TimedOut)
                    }
                }
            })
            .await
    }

    /// Continues the session of the subject, or opens a new one.
    async fn open(&self, cx: &ConnectionTo<Agent>) -> acp::Result<SessionId> {
        cx.send_request(InitializeRequest::new(ProtocolVersion::V1))
            .block_task()
            .await?;
        let mut session = None;
        if let Some(earlier) = self
            .records
            .session(&self.subject, self.kind)
            .ok()
            .flatten()
        {
            let request =
                LoadSessionRequest::new(earlier.clone(), self.work.clone()).meta(self.meta());
            match cx.send_request(request).block_task().await {
                Ok(_) => session = Some(SessionId::new(earlier)),
                Err(error) if error.code == ErrorCode::AUTH_REQUIRED => return Err(error),
                // A lost session loses no work: Task says enough to
                // go on without it.
                Err(_) => {}
            }
        }
        let session = match session {
            Some(session) => session,
            None => {
                let request = NewSessionRequest::new(self.work.clone()).meta(self.meta());
                cx.send_request(request).block_task().await?.session_id
            }
        };
        // Changes have no session to continue: each small event would
        // pay for rereading all before it.
        if self.subject != CHANGES {
            let _ = self
                .records
                .keep_session(&self.subject, self.kind, &session.0);
        }
        Ok(session)
    }

    /// Standing instructions reach the agent through its own channel for
    /// them, again each time the session is opened.
    fn meta(&self) -> Meta {
        let meta = json!({ "acpAdapter": { "instructions": self.instructions } });
        serde_json::from_value(meta).expect("an object")
    }
}

/// What the agent wanted, for the log of the run.
fn asked_for(request: &RequestPermissionRequest) -> String {
    let fields = &request.tool_call.fields;
    let input = fields.raw_input.as_ref();
    let command = input.and_then(|input| input.get("command")?.as_str());
    let title = fields
        .title
        .as_deref()
        .unwrap_or("something without a name");
    command.unwrap_or(title).into()
}

/// What the agent is started with. It names what waits and quotes nothing:
/// in the place where an agent expects its person to speak, a stranger's
/// words would pass for the person's.
fn prompt(job: &Job) -> String {
    match job {
        Job::Changes {
            sources, urgent, ..
        } => format!(
            "Changes{} wait in Akasha Senses for the consumer `{CONSUMER}`, from: {}. Nobody is watching this run. Read them with `akasha-senses changes --no-sync --consumer {CONSUMER}`, handle them and acknowledge what you handled.",
            if *urgent {
                ", some of them urgent,"
            } else {
                ""
            },
            sources.join(", "),
        ),
        Job::Task { task, hold } => format!(
            "Task {task} in Akasha Task is due, and the hold `{hold}` on it is yours. Nobody is watching this run. Read it with `akasha-task show {task}`, work on it and end the hold in one of the ways its skill names.",
        ),
    }
}

fn instructions(skills: &[(String, PathBuf)]) -> String {
    let mut text = format!(
        "{}\n\n## The skills of the components\n\nRead the file of each one you need before you use its command:\n",
        skills::secretary()
    );
    for (about, path) in skills {
        text.push_str(&format!("\n- {}: {about}", path.display()));
    }
    text
}

/// Has each component that is installed write its skills, and returns what
/// each skill is for and where it is.
async fn install_skills(
    components: &Components,
    dir: &Path,
    patience: Duration,
) -> Result<Vec<(String, PathBuf)>> {
    make_private(dir)?;
    for name in COMPONENTS {
        if program::find(Path::new(name)).is_ok() {
            components.install_skills(name, dir, patience).await?;
        }
    }
    let mut skills = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path().join("SKILL.md");
        let text = std::fs::read_to_string(&path)?;
        let about = text
            .lines()
            .find_map(|line| line.strip_prefix("description:"));
        skills.push((about.unwrap_or_default().trim().to_owned(), path));
    }
    skills.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(skills)
}

/// A home folder for the agent with nothing of the person's. A login shell,
/// which Codex uses, forgets `PATH` unless it is told here.
fn write_home(home: &Path) -> Result<()> {
    make_private(home)?;
    let path = std::env::var("PATH").unwrap_or_default();
    let quoted = format!("'{}'", path.replace('\'', r"'\''"));
    for name in [".profile", ".bash_profile", ".zprofile"] {
        std::fs::write(home.join(name), format!("export PATH={quoted}\n"))?;
    }
    let fish = home.join(".config/fish");
    make_private(&fish)?;
    let parts: Vec<String> = path
        .split(':')
        .map(|part| format!("'{}'", part.replace('\\', r"\\").replace('\'', r"\'")))
        .collect();
    std::fs::write(
        fish.join("config.fish"),
        format!("set -gx PATH {}\n", parts.join(" ")),
    )?;
    Ok(())
}

/// Notes what the run started while it runs. A process whose parent ended
/// cannot be found from the run any more.
async fn note_processes(record: PathBuf) {
    let Some(me) = Process::current() else { return };
    let mut known = HashSet::from([me]);
    let mut time = tokio::time::interval(Duration::from_secs(2));
    loop {
        time.tick().await;
        let new: Vec<Process> = process::descendants(&[me])
            .into_iter()
            .filter(|process| known.insert(*process))
            .collect();
        let lines: String = new
            .iter()
            .map(|process| serde_json::to_string(process).expect("plain data") + "\n")
            .collect();
        let file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&record);
        if let Ok(mut file) = file
            && !lines.is_empty()
        {
            let _ = file.write_all(lines.as_bytes());
        }
    }
}

/// Serves Claude Code's permission prompts, started by Claude Code itself.
pub fn serve_permissions(address: &str) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let served = claude::permission::serve(address, tokio::io::stdin(), tokio::io::stdout());
    Ok(runtime.block_on(served)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_names_what_waits() {
        let text = prompt(&Job::Changes {
            sources: vec!["notes".into(), "mail".into()],
            urgent: false,
            acked: 0,
        });
        assert!(text.contains("from: notes, mail.") && !text.contains("urgent"));
        let text = prompt(&Job::Task {
            task: 12,
            hold: "12.2".into(),
        });
        assert!(text.contains("Task 12") && text.contains("`12.2`"));
    }

    #[test]
    fn a_run_takes_over_only_what_it_needs_from_the_environment() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        let text = br#"{"version":1,"agent":{"kind":"claude","env":["CARGO_PKG_NAME"]}}"#;
        let outer = dir.path().join("outer");
        let command = command(&places, &Config::parse(text).unwrap(), 1, &outer).unwrap();
        let names: Vec<&str> = command.get_envs().filter_map(|(n, _)| n.to_str()).collect();
        assert!(names.contains(&"CARGO_PKG_NAME") && names.contains(&"PATH"));
        assert!(!names.contains(&"CARGO_PKG_VERSION"));
        let data = command.get_envs().find(|(name, _)| *name == "AKASHA_DATA");
        assert_eq!(data.unwrap().1.unwrap(), places.root());
        assert!(outer.is_dir());
        clean_up(&places, 1);
        assert!(!outer.exists());
    }

    #[test]
    fn a_login_shell_keeps_the_path() {
        let home = tempfile::tempdir().unwrap();
        write_home(home.path()).unwrap();
        let out = Command::new("/bin/bash")
            .args(["-lc", "printf %s \"$PATH\""])
            .env_clear()
            .env("HOME", home.path())
            .output()
            .unwrap();
        let path = std::env::var("PATH").unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), path);
    }

    #[test]
    fn the_instructions_lead_to_each_skill() {
        let text = instructions(&[("Keep open work".into(), "/s/akasha-task/SKILL.md".into())]);
        assert!(text.contains("/s/akasha-task/SKILL.md: Keep open work"));
        assert!(text.contains("# Work as a secretary"));
    }
}
