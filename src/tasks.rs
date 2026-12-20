//! Open work that a person and their secretary share.

mod error;
mod list;
mod request;
mod root;
mod schedule;
mod store;
mod task;
mod text;

pub use error::*;
pub use list::*;
pub use request::*;
pub use root::*;
pub use text::*;

use serde_json::Value;
use std::io::Read;

pub const HELP: &str = "\
Keep open work where you and your secretary both find it.

usage: akasha task <operation> [<argument>...] [--<option> <value>...]
       akasha task <operation> - < request.json

Look:
  list                     open tasks, what needs attention first
                           [--state due|asking|held|later|parked|done|dropped|all] [--limit N]
                           [--unread] only those with a report nobody read
  due                      what is due now, and when the next task comes up
  show TASK                one task and its history [--log N]

Write down:
  add TITLE                --why TEXT --next TEXT, or --brief
                           [--waits-for TEXT] [--at TIME] [--every RULE] [--zone ZONE]
  edit TASK                [--title TEXT] [--why TEXT] [--next TEXT] [--waits-for TEXT]
                           [--at TIME] [--every RULE|once] [--zone ZONE] [--hold HOLD]

Work:
  hold TASK --until TIME   take it, or with --hold HOLD keep it longer
  release TASK --hold HOLD give it back [--next TEXT] [--waits-for TEXT] [--at TIME]
  ask TASK QUESTION        let it wait for the person [--hold HOLD] [--next TEXT] [--at TIME]
  answer TASK ANSWER       answer its question
  done TASK                finish it, or this occurrence of it [--hold HOLD]
                           [--report TEXT] what came of it, for the person to read
  read REPORT              the person read a report, such as 12.5
  drop TASK                give it up
  reopen TASK              take back done or drop [--next TEXT] [--at TIME]

TASK is 12 to read and 12@3, as shown, to change.
TIME is 2026-12-21T09:00, 2026-12-21, +30m, +3d, now or never.
RULE is day, 2 weeks, month, year or mon,thu and starts at --at.
Every change also takes --note TEXT, --by NAME and --key KEY.
Answers are JSON. Add --text to read them yourself.";

/// Answers one command line, or the error, and whether a person reads it.
pub fn command(mut args: Vec<String>) -> (Result<String>, bool) {
    let text = take_text(&mut args);
    let answer = answer(&args).map(|answer| match text {
        true => render(&answer, &Moment::current().zone),
        false => answer.to_string(),
    });
    (answer, text)
}

fn answer(args: &[String]) -> Result<Value> {
    let (op, request) = match parse(args)? {
        Call::Run(op, request) => (op, request),
        Call::Stdin(op) => {
            let mut sent = Vec::new();
            std::io::stdin().lock().read_to_end(&mut sent)?;
            match serde_json::from_slice(&sent) {
                Ok(Value::Object(request)) => (op, request),
                _ => return Err(TaskError::malformed("stdin must hold one JSON object")),
            }
        }
    };
    Tasks::open(&directory()?)?.handle(op, request, Moment::current)
}
