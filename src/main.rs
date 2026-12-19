use akasha::error::{Error, Result};
use serde_json::Value;
use std::io::Write;
use std::process::ExitCode;

const HELP: &str = "\
Turn an AI agent into a secretary of your own.

usage: akasha <command>";

fn main() -> ExitCode {
    let args: Option<Vec<String>> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.into_string().ok())
        .collect();
    let Some(args) = args else {
        return fail(&Error::Malformed("arguments must be UTF-8".into()));
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = match args.as_slice() {
        ["--help" | "-h" | "help"] => return print(HELP),
        ["--version" | "-V"] => return print(concat!("akasha ", env!("CARGO_PKG_VERSION"))),
        _ => answer(&args),
    };
    match answer {
        Ok(answer) => print(&answer.to_string()),
        Err(error) => fail(&error),
    }
}

fn answer(_args: &[&str]) -> Result<Value> {
    Err(Error::Malformed("see akasha --help".into()))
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
