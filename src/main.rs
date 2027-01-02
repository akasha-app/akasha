use akasha::config::{Config, Role};
use akasha::error::{Error, Result};
use akasha::inbox::Inbox;
use akasha::journal::{Journal, shown};
use akasha::outside::Key;
use akasha::permission::BY_RULE;
use akasha::places::Places;
use akasha::records::Records;
use akasha::{
    ask, by_hand as hand, check, confine, crew, diary, dream, erase, install, run, serve, service,
    skills, status, tasks, web,
};
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

const HELP: &str = "\
Turn an AI agent into a secretary of your own.

usage: akasha <command>

  serve                    stay up: notice what arrives, judge it, start the
                           secretary, and show the page
  status [--text]          what runs, what waits and why nothing happens
  task <operation>         read and change the list of open work; see akasha task --help
  errand <operation>       what the crew, your own agents, does for the secretary;
                           see akasha errand --help
  inbox [--text]           in a run, the items it was started for; otherwise the
                           latest that arrived
  log [<run>] [--follow]   what a run thought, did and was refused; in the run
                           that dreams, the runs of the day or one of them
  diary [<day>]            what the secretary wrote for itself of a day, or of
                           which days it did
  web login [--forget-passkeys]
                           a code that opens the page once; with the option,
                           where every passkey is lost, it first removes them
                           all and ends every login
  erase                    remove for good what must not be kept, with
                           {\"find\":\"…\"} or {\"ids\":[\"…\"]} on stdin
  agent [<role> [<place>]] [-- <argument>...]
                           start the agent of a role by hand, to sign it in for
                           the unattended runs; where the role has several
                           models, 2 is the second; this start is not confined,
                           so it begins with a state of its own, of which only
                           the login is kept
  install service          have `akasha serve` start when you log in, and start it
                           now; again after an update, to start it anew
  uninstall service        end that one, and have it start no more
  install skills <dir>     install the skills of a secretary below the directory
  install llama-server     fetch the build of llama-server the prefilter was
                           measured with
  install model [--accept-license]
                           fetch d1-2B, the model of the prefilter, once its
                           license is accepted
  check                    try the ways out of the agent's confinement on this
                           machine, and whether the components work in it; do so
                           after each update of the system, agent or a component";

/// How often a run that is followed is looked at.
const PACE: Duration = Duration::from_millis(300);

/// How many items are shown outside a run.
const LATEST: u32 = 50;

fn main() -> ExitCode {
    // SAFETY: nothing started a thread yet.
    let key = unsafe { Key::take() };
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
        ["errand", "--help" | "-h" | "help"] => return print(crew::HELP),
        ["diary", "--help" | "-h" | "help"] => return print(diary::HELP),
        ["--version" | "-V"] => return print(concat!("akasha ", env!("CARGO_PKG_VERSION"))),
        ["status", "--text"] => {
            let status = Places::from_env().and_then(|places| status::status(&places));
            return tell(status.map(|status| status.text()));
        }
        ["inbox", "--text"] => {
            let items = Places::from_env().and_then(|places| inbox(&places));
            return tell(items.map(|items| listed(&items)));
        }
        ["log", rest @ ..] => {
            return match Places::from_env().and_then(|places| log(&places, rest)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => tell(Err(error)),
            };
        }
        _ => answer(&args, key),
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

/// Prints for a person, who reads errors as words.
fn tell(text: Result<String>) -> ExitCode {
    match text {
        Ok(text) => print(&text),
        Err(error) => {
            eprintln!("akasha: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The Inbox is closed to a run, which finds a copy of its items instead.
fn inbox(places: &Places) -> Result<Value> {
    match std::env::var_os(run::ITEMS) {
        Some(copy) => Ok(serde_json::from_slice(&std::fs::read(copy)?)?),
        None => {
            let items = Inbox::open(&places.inbox())?.latest(&[], LATEST)?;
            Ok(json!({ "items": items }))
        }
    }
}

fn listed(items: &Value) -> String {
    let word = |item: &Value, name: &str| item[name].as_str().unwrap_or("").to_owned();
    let items = items["items"].as_array().into_iter().flatten();
    let lines = items.map(|item| {
        let named = ["state", "source", "entity", "why"].map(|name| word(item, name));
        // A name in the list must not control the terminal.
        let line = format!("{}  {}", item["n"], named.join("  "));
        line.chars().filter(|c| !c.is_control()).collect::<String>()
    });
    let lines: Vec<String> = lines.collect();
    match lines.is_empty() {
        true => "Nothing arrived.".into(),
        false => lines.join("\n"),
    }
}

fn log(places: &Places, args: &[&str]) -> Result<()> {
    let wrong = || Error::Malformed("see akasha --help".into());
    let (mut id, mut follow) = (None, false);
    for &arg in args {
        match (arg, arg.parse::<i64>()) {
            ("--follow", _) => follow = true,
            (_, Ok(named)) if id.is_none() => id = Some(named),
            _ => return Err(wrong()),
        }
    }
    if let Some(copy) = std::env::var_os(dream::JOURNAL) {
        let _ = print(&dream::read(Path::new(&copy), id)?);
        return Ok(());
    }
    if std::env::var_os(run::ITEMS).is_some() {
        return Err(Error::Malformed(
            "only the run that dreams can read the Journal".into(),
        ));
    }
    let records = Records::open(places)?;
    let run = match id {
        Some(id) => records.run(id)?,
        None => records.newest()?,
    };
    let id = run.ok_or(Error::Unknown("run"))?.id;
    let journal = Journal::open(places)?;
    let mut printed = std::collections::HashSet::new();
    loop {
        // Asked first: what the run wrote before its end is then printed.
        let over = !follow || records.run(id)?.is_none_or(|run| run.ended.is_some());
        let entries = journal.of_run(id, 1)?;
        let last = entries.last().map(|entry| entry.n);
        for entry in entries {
            // A text that still grows is printed once it is whole.
            if (over || Some(entry.n) != last) && printed.insert(entry.n) {
                let words = shown(&entry);
                if print(&words) != ExitCode::SUCCESS {
                    return Ok(());
                }
            }
        }
        if over {
            return Ok(());
        }
        std::thread::sleep(PACE);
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

fn answer(args: &[&str], key: Key) -> Result<Value> {
    match args {
        ["serve"] => {
            serve::serve(&Places::from_env()?, key, akasha_gate::connectors())?;
            Ok(json!({}))
        }
        ["diary", rest @ ..] => diary::command(&Places::from_env()?, rest),
        ["errand", rest @ ..] => crew::command(&Places::from_env()?, rest),
        ["inbox"] => inbox(&Places::from_env()?),
        ["web", "login"] => web::login(&Places::from_env()?),
        ["web", "login", "--forget-passkeys"] => web::forget_passkeys(&Places::from_env()?),
        ["erase"] => {
            let request = serde_json::from_reader(std::io::stdin().lock());
            let request: Value =
                request.map_err(|_| Error::Malformed("stdin must hold one JSON object".into()))?;
            erase::erase(&Places::from_env()?, &request)
        }
        ["status"] => {
            let status = status::status(&Places::from_env()?)?;
            Ok(serde_json::to_value(status).expect("plain data"))
        }
        ["install", "service"] => service::install(&Places::from_env()?),
        ["uninstall", "service"] => service::uninstall(&Places::from_env()?),
        ["install", "skills", dir] => skills::install(Path::new(dir)),
        ["install", "llama-server"] => install::llama_server(&Places::from_env()?),
        ["install", "model", rest @ ..] => {
            let accepted = match rest {
                [] => false,
                ["--accept-license"] => true,
                _ => return Err(Error::Malformed("see akasha --help".into())),
            };
            install::model(&Places::from_env()?, accepted)
        }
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
        ("__run", [id, stamp @ ..]) => {
            let id = id.to_str().and_then(|id| id.parse().ok());
            let done = Places::from_env().and_then(|places| {
                run::run(
                    &places,
                    id.ok_or(Error::Malformed("a run has a number".into()))?,
                    stamp
                        .first()
                        .and_then(|stamp| stamp.to_str())
                        .map(str::to_owned),
                )
            });
            match done {
                Ok(()) => return Some(ExitCode::SUCCESS),
                Err(error) => error,
            }
        }
        ("__permission", [by_rule @ .., address]) => {
            let by_rule = match by_rule {
                [] => false,
                [rule] if rule == BY_RULE => true,
                _ => return None,
            };
            match run::serve_permissions(address.to_str()?, by_rule) {
                Ok(()) => return Some(ExitCode::SUCCESS),
                Err(error) => error,
            }
        }
        ("__ask", [role, model, outer, limit]) => {
            let limit = Duration::from_millis(limit.to_str()?.parse().ok()?);
            let (role, model) = (role.to_str()?, model.to_str()?);
            let answered = ask::answer_here(role, model, Path::new(outer), limit);
            return Some(match answered {
                true => ExitCode::SUCCESS,
                false => ExitCode::FAILURE,
            });
        }
        ("agent", args) => match by_hand(args) {
            Ok(code) => return Some(ExitCode::from(code)),
            Err(error) => error,
        },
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

/// Starts the agent of a role, by its place where the role has several. `--`
/// keeps the agent's own arguments apart from the role.
fn by_hand(args: &[OsString]) -> Result<u8> {
    let (role, args) = match args {
        [first, rest @ ..] if first != "--" => {
            let role = first.to_str().and_then(Role::parse);
            (role.ok_or(Error::Unknown("role"))?, rest)
        }
        args => (Role::Secretary, args),
    };
    let place = args.first().and_then(|first| first.to_str()?.parse().ok());
    let args = &args[usize::from(place.is_some())..];
    let place: usize = place.unwrap_or(1);
    let args = match args {
        [first, rest @ ..] if first == "--" => rest,
        [] => &[],
        _ => return Err(Error::Malformed("see akasha --help".into())),
    };
    let places = Places::from_env()?;
    let config = Config::read(&places.config())?;
    let of_role = config.models.of(role);
    if of_role.is_empty() {
        return Err(Error::Unknown("role"));
    }
    let agent = place.checked_sub(1).and_then(|at| of_role.get(at));
    hand::start(&places, role, agent.ok_or(Error::Unknown("model"))?, args)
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
