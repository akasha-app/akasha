//! Starts the agent of a role by hand, to sign it in. That start is not
//! confined, so it reads nothing that an unattended run wrote: it has a state
//! made for it alone, and of that only the login is kept.

use crate::agent::PI_STATE;
use crate::config::{Agent, AgentKind, Role};
use crate::confine;
use crate::error::{Error, Result};
use crate::places::{Places, make_private};
use crate::process;
use crate::program;
use serde_json::Value;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::signal::unix::{SignalKind, signal};

/// More than any login takes.
const LENGTH: u64 = 1 << 20;

/// How long nothing may be left running before the state counts as left. What
/// was started last bears the name of what started it for a moment.
const QUIET: Duration = Duration::from_millis(300);

/// How long to go on ending what starts itself anew.
const PATIENCE: Duration = Duration::from_secs(10);

/// Starts the agent, waits for it and keeps the login it made. Gives the code
/// to end with.
pub fn start(places: &Places, role: Role, agent: &Agent, args: &[OsString]) -> Result<u8> {
    let kind = agent.kind;
    if cfg!(target_os = "macos") && kind == AgentKind::Claude {
        return Err(Error::NoLogin(
            "Claude Code on macOS puts it in the keychain, which stays closed to unattended runs; make a token with `claude setup-token` and give it as CLAUDE_CODE_OAUTH_TOKEN",
        ));
    }
    let program = program::find(&agent.program())?.path;
    let fresh = confine::temporary()?;
    let state = fresh.path().canonicalize()?;
    // Agents also read what lies in the folders above the one they work in,
    // and anybody can write in the one above the state.
    make_private(&places.work())?;
    let work = tempfile::Builder::new()
        .prefix("by-hand-")
        .tempdir_in(places.work())?;
    let name = match kind {
        AgentKind::Claude => "CLAUDE_CONFIG_DIR",
        AgentKind::Codex => "CODEX_HOME",
        AgentKind::Pi => PI_STATE,
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .env(name, &state)
        .current_dir(work.path());
    let ended = wait(command);
    end_what_is_left(&state);
    let ended = ended?;
    match login(kind, &state)? {
        Some(login) => keep(&login, kind, &places.agent(role, kind))?,
        // stdout is the agent's.
        None => eprintln!("akasha: no login was made, so the one from before stays"),
    }
    let code = ended
        .code()
        .unwrap_or_else(|| 128 + ended.signal().unwrap_or(0));
    Ok(u8::try_from(code).unwrap_or(1))
}

/// The terminal tells its signals to the agent as well. This process has to
/// outlive them, or the login would stay behind in the temporary folder.
fn wait(mut command: Command) -> Result<ExitStatus> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let _interrupt = signal(SignalKind::interrupt())?;
        let _quit = signal(SignalKind::quit())?;
        let mut hangup = signal(SignalKind::hangup())?;
        let mut terminate = signal(SignalKind::terminate())?;
        let mut child = command.spawn()?;
        loop {
            let told = tokio::select! {
                ended = child.wait() => return Ok(ended?),
                _ = hangup.recv() => libc::SIGHUP,
                _ = terminate.recv() => libc::SIGTERM,
            };
            if let Some(pid) = child.id() {
                // SAFETY: kill only sends a signal, and the child was not
                // collected yet, so that the number is still its own.
                unsafe { libc::kill(pid as i32, told) };
            }
        }
    })
}

/// Codex leaves a program running that would go on using the state, and could
/// renew the login after it was taken.
fn end_what_is_left(state: &Path) {
    let begun = Instant::now();
    let mut seen = begun;
    while seen.elapsed() < QUIET && begun.elapsed() < PATIENCE {
        let left = process::that_name(state);
        if left.is_empty() {
            std::thread::sleep(QUIET / 10);
            continue;
        }
        process::end(&left);
        seen = Instant::now();
    }
}

fn file_of(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Claude => ".credentials.json",
        AgentKind::Codex | AgentKind::Pi => "auth.json",
    }
}

/// The login the agent made in `state`, where it made one.
fn login(kind: AgentKind, state: &Path) -> Result<Option<Value>> {
    let opened = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(state.join(file_of(kind)));
    let file = match opened {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        opened => opened?,
    };
    if !file.metadata()?.is_file() {
        return Err(Error::NoLogin("it is not in a file of its own"));
    }
    let mut text = String::new();
    file.take(LENGTH).read_to_string(&mut text)?;
    let login: Value = serde_json::from_str(&text)
        .map_err(|_| Error::NoLogin("the agent wrote it in a form that is not known"))?;
    // Pi makes an empty one at each start.
    if login.as_object().is_some_and(|all| all.is_empty()) {
        return Ok(None);
    }
    if !is_known(kind, &login) {
        return Err(Error::NoLogin(
            "the agent wrote it in a form that is not known",
        ));
    }
    if !is_plain(&login) {
        return Err(Error::NoLogin(
            "it has to hold the key or token itself, and no command or reference to one",
        ));
    }
    Ok(Some(login))
}

/// Whether it has the form in which this kind of agent keeps a login.
fn is_known(kind: AgentKind, login: &Value) -> bool {
    let has = |value: &Value, at: &str| {
        let held = value.pointer(at).and_then(Value::as_str);
        held.is_some_and(|held| !held.is_empty())
    };
    match kind {
        AgentKind::Claude => has(login, "/claudeAiOauth/accessToken"),
        AgentKind::Codex => [
            "/OPENAI_API_KEY",
            "/tokens/access_token",
            "/personal_access_token",
        ]
        .iter()
        .any(|at| has(login, at)),
        AgentKind::Pi => login.as_object().is_some_and(|all| {
            all.values().all(|one| match one["type"].as_str() {
                Some("api_key") => has(one, "/key") || one["env"].is_object(),
                Some("oauth") => has(one, "/access"),
                _ => false,
            })
        }),
    }
}

/// Whether every text in it stands for itself. Pi runs a key that begins with
/// `!` as a command, and puts variables in where it finds a `$`.
fn is_plain(value: &Value) -> bool {
    let is_literal = |text: &str| {
        !text.starts_with('!')
            && text
                .chars()
                .all(|c| c.is_ascii_graphic() && !"$`\"'\\<>(){}".contains(c))
    };
    match value {
        Value::String(text) => is_literal(text),
        Value::Array(all) => all.iter().all(is_plain),
        Value::Object(all) => all.iter().all(|(name, value)| {
            is_literal(name)
                && match value.as_str() {
                    // What a token is good for is a list of words.
                    Some(words) if name == "scope" => words.split(' ').all(is_literal),
                    _ => is_plain(value),
                }
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => true,
    }
}

/// Puts the login in the place of the one in `state`, which a run can write.
/// A link there is replaced and not followed, and the former login stays until
/// the new one is complete.
fn keep(login: &Value, kind: AgentKind, state: &Path) -> Result<()> {
    if state.is_symlink() {
        return Err(Error::NoLogin("the folder it belongs in is a link"));
    }
    make_private(state)?;
    // Such a file is the person's alone from the start.
    let mut file = tempfile::NamedTempFile::new_in(state)?;
    file.write_all(login.to_string().as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(state.join(file_of(kind)))
        .map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{PermissionsExt, symlink};

    const ALL: [AgentKind; 3] = [AgentKind::Claude, AgentKind::Codex, AgentKind::Pi];

    fn made_up(kind: AgentKind, key: &str) -> Value {
        match kind {
            AgentKind::Claude => json!({ "claudeAiOauth": {
                "accessToken": key, "refreshToken": "made-up_r", "expiresAt": 1_900_000_000_000_i64,
                "scopes": ["user:inference", "user:profile"], "subscriptionType": null,
            } }),
            AgentKind::Codex => json!({
                "auth_mode": "chatgpt", "OPENAI_API_KEY": null,
                "tokens": { "id_token": "a.b-c_d.e", "access_token": key, "refresh_token": "rt_1/2+3=",
                            "account_id": "auth0|12" },
                "last_refresh": "2031-02-03T04:05:06.789Z",
            }),
            AgentKind::Pi => json!({
                "near": { "type": "api_key", "key": key, "env": { "NEAR_ACCOUNT": "ab12" } },
                "far": { "type": "oauth", "access": "tid=1;exp=2;ep=far.example", "refresh": "1//0r", "expires": 5,
                         "scope": "gateway offline_access" },
            }),
        }
    }

    fn read(kind: AgentKind, text: &str) -> Result<Option<Value>> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(file_of(kind)), text).unwrap();
        login(kind, dir.path())
    }

    #[test]
    fn a_login_of_plain_keys_is_taken_from_each_kind_of_agent() {
        for kind in ALL {
            let made = made_up(kind, "sk-made.up_1");
            assert_eq!(read(kind, &made.to_string()).unwrap(), Some(made));
        }
        let key = json!({ "OPENAI_API_KEY": "sk-made-up" });
        assert!(read(AgentKind::Codex, &key.to_string()).unwrap().is_some());
    }

    #[test]
    fn a_login_that_stands_for_something_else_is_refused_without_repeating_it() {
        for kind in ALL {
            for key in [
                "!cat hidden",
                "!hidden",
                "$HIDDEN",
                "a${HIDDEN}b",
                "`hidden`",
                "$(hidden)",
                "two hidden",
                "hidden\nline",
                "",
            ] {
                let text = made_up(kind, key).to_string();
                // Pi's may also hold variables of its own and no key.
                if key.is_empty() && kind == AgentKind::Pi {
                    continue;
                }
                let refused = read(kind, &text).unwrap_err();
                assert_eq!(refused.code(), "no_login", "{kind:?} {key:?}");
                assert!(!refused.to_string().to_lowercase().contains("hidden"));
            }
        }
    }

    #[test]
    fn a_reference_is_refused_wherever_in_the_login_it_stands() {
        let mut pi = made_up(AgentKind::Pi, "sk-made-up");
        pi["near"]["env"]["NEAR_ACCOUNT"] = json!("$OTHER");
        let mut codex = made_up(AgentKind::Codex, "made-up");
        codex["new"] = json!([{ "!x": 1 }]);
        let mut scope = made_up(AgentKind::Pi, "sk-made-up");
        scope["far"]["scope"] = json!("gateway $OTHER");
        let all = [
            (AgentKind::Pi, pi),
            (AgentKind::Codex, codex),
            (AgentKind::Pi, scope),
        ];
        for (kind, login) in all {
            assert!(read(kind, &login.to_string()).is_err());
        }
    }

    #[test]
    fn a_login_in_another_form_is_refused() {
        for kind in ALL {
            for text in [
                "",
                "{",
                "[]",
                "\"sk-made-up\"",
                r#"{"near":"sk-made-up"}"#,
                r#"{"near":{"type":"command","key":"sk-made-up"}}"#,
            ] {
                assert_eq!(read(kind, text).unwrap_err().code(), "no_login", "{text}");
            }
        }
    }

    #[test]
    fn no_login_was_made_where_the_file_is_missing_or_empty() {
        let dir = tempfile::tempdir().unwrap();
        for kind in ALL {
            assert_eq!(login(kind, dir.path()).unwrap(), None);
            assert_eq!(read(kind, "{}").unwrap(), None);
        }
    }

    #[test]
    fn a_link_is_not_followed_to_a_login() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("other");
        let made = made_up(AgentKind::Codex, "made-up").to_string();
        std::fs::write(&other, made).unwrap();
        symlink(&other, dir.path().join("auth.json")).unwrap();
        assert!(login(AgentKind::Codex, dir.path()).is_err());
    }

    #[test]
    fn a_kept_login_replaces_a_link_and_leaves_alone_what_it_led_to() {
        let dir = tempfile::tempdir().unwrap();
        let (state, other) = (dir.path().join("state"), dir.path().join("other"));
        std::fs::create_dir(&state).unwrap();
        std::fs::write(&other, "the person's").unwrap();
        for kind in ALL {
            let file = state.join(file_of(kind));
            let _ = std::fs::remove_file(&file);
            symlink(&other, &file).unwrap();
            let made = made_up(kind, "made-up");
            keep(&made, kind, &state).unwrap();
            let meta = std::fs::symlink_metadata(&file).unwrap();
            assert!(meta.is_file());
            assert_eq!(meta.permissions().mode() & 0o777, 0o600);
            let kept: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
            assert_eq!(kept, made);
            assert_eq!(std::fs::read_to_string(&other).unwrap(), "the person's");
        }
    }

    #[test]
    fn a_login_is_not_kept_behind_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (state, other) = (dir.path().join("state"), dir.path().join("other"));
        std::fs::create_dir(&other).unwrap();
        symlink(&other, &state).unwrap();
        let made = made_up(AgentKind::Pi, "made-up");
        assert!(keep(&made, AgentKind::Pi, &state).is_err());
        assert_eq!(std::fs::read_dir(other).unwrap().count(), 0);
    }

    #[test]
    fn what_cannot_be_replaced_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let taken = dir.path().join("auth.json");
        std::fs::create_dir(&taken).unwrap();
        let made = made_up(AgentKind::Codex, "made-up");
        assert!(keep(&made, AgentKind::Codex, dir.path()).is_err());
        assert!(taken.is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
