use akasha::config::Config;
use akasha::error::{Error, Result};
use akasha::places::Places;
use akasha::{check, confine, reflex, run, skills, status, tasks};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

const HELP: &str = "\
Turn an AI agent into a secretary of your own.

usage: akasha <command>

  reflex                   stay up and start the agent when something waits
  status [--text]          what runs, what waits and why nothing happens
  task <operation>         read and change the list of open work; see akasha task --help
  agent [<argument>...]    start the agent by hand with the state the unattended
                           runs use, to sign it in; this start is not confined
  install skills <dir>     install the skills of a secretary below the directory
  check                    try the ways out of the agent's confinement on this
                           machine; do so after each update of the system or agent";

fn main() -> ExitCode {
    if let Some(code) = internal() {
        return code;
    }
    let args: Option<Vec<String>> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().ok())
        .collect();
    let Some(args) = args else {
        return fail(&Error::Malformed("arguments must be UTF-8".into()));
    };
    if args.first().is_some_and(|arg| arg == "task") {
        return task(args[1..].to_vec());
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = match args.as_slice() {
        ["--help" | "-h" | "help"] => return print(HELP),
        ["--version" | "-V"] => return print(concat!("akasha ", env!("CARGO_PKG_VERSION"))),
        ["status", "--text"] => {
            match Places::from_env().and_then(|places| status::status(&places)) {
                Ok(status) => return print(&status.text()),
                Err(error) => {
                    eprintln!("akasha: {error}");
                    return ExitCode::FAILURE;
                }
            }
        }
        _ => answer(&args),
    };
    match answer {
        // A check that found a way out says so beside what it found.
        Ok(answer) if answer.get("error").is_some() => {
            let _ = print(&answer.to_string());
            ExitCode::FAILURE
        }
        Ok(answer) => print(&answer.to_string()),
        Err(error) => fail(&error),
    }
}

fn task(args: Vec<String>) -> ExitCode {
    if matches!(
        args.first().map(String::as_str),
        Some("--help" | "-h" | "help")
    ) {
        return print(tasks::HELP);
    }
    match tasks::command(args) {
        (Ok(answer), _) => print(&answer),
        (Err(error), true) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
        (Err(error), false) => {
            let _ = print(&error.to_response().to_string());
            ExitCode::FAILURE
        }
    }
}

fn answer(args: &[&str]) -> Result<Value> {
    match args {
        ["reflex"] => {
            reflex::reflex(&Places::from_env()?)?;
            Ok(json!({}))
        }
        ["status"] => {
            let status = status::status(&Places::from_env()?)?;
            Ok(serde_json::to_value(status).expect("plain data"))
        }
        ["install", "skills", dir] => skills::install(Path::new(dir)),
        ["check"] => {
            let places = Places::from_env()?;
            check::check(&places, &Config::read(&places.config())?)
        }
        _ => Err(Error::Malformed("see akasha --help".into())),
    }
}

/// What becomes the agent or is started by this program itself. The agent's
/// arguments pass through here and need not be UTF-8.
fn internal() -> Option<ExitCode> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (name, rest) = args.split_first()?;
    let error = match (name.to_str()?, rest) {
        ("__confine", [policy, command @ ..]) => {
            confine::become_confined(Path::new(policy), command)
        }
        #[cfg(target_os = "linux")]
        ("__inside", [door, command @ ..]) => confine::inside(Path::new(door), command),
        ("__run", [id]) => {
            let id = id.to_str().and_then(|id| id.parse().ok());
            let done = Places::from_env().and_then(|places| {
                run::run(
                    &places,
                    id.ok_or(Error::Malformed("a run has a number".into()))?,
                )
            });
            match done {
                Ok(()) => return Some(ExitCode::SUCCESS),
                Err(error) => error,
            }
        }
        ("__permission", [address]) => match run::serve_permissions(address.to_str()?) {
            Ok(()) => return Some(ExitCode::SUCCESS),
            Err(error) => error,
        },
        ("agent", args) => {
            let started = Places::from_env()
                .and_then(|places| run::by_hand(&places, &Config::read(&places.config())?, args));
            match started {
                Ok(never) => match never {},
                Err(error) => error,
            }
        }
        ("__probe", [plan]) => match check::probe(Path::new(plan)) {
            Ok(tried) => return Some(print(&tried.to_string())),
            Err(error) => error,
        },
        ("__victim", []) => {
            check::victim();
            return Some(ExitCode::SUCCESS);
        }
        _ => return None,
    };
    // stdout belongs to the agent's protocol here.
    eprintln!("akasha: {error}");
    Some(ExitCode::FAILURE)
}

fn print(text: &str) -> ExitCode {
    let mut out = std::io::stdout().lock();
    match writeln!(out, "{text}").and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

fn fail(error: &Error) -> ExitCode {
    let _ = print(&error.to_response().to_string());
    ExitCode::FAILURE
}
