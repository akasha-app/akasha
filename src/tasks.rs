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
                           [--untold] only those with a report nobody told in its flow
  due                      what is due now, and when the next task comes up
  show TASK                one task and its history [--log N]

Write down:
  add TITLE                --why TEXT --next TEXT, or --brief
                           [--waits-for TEXT] [--at TIME] [--every RULE] [--zone ZONE]
                           [--flow FLOW] where its reports are told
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
  told TASK                its reports were told in the flow it came from, or
                           those up to a report, such as 12.5
                           [--unreached] they could not be, and wait to be read
  drop TASK               give it up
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
    let mut request = request;
    if op == "add" && !request.contains_key("flow") {
        let copy = std::env::var_os(crate::run::ITEMS).and_then(|copy| std::fs::read(copy).ok());
        let copy = copy.and_then(|copy| serde_json::from_slice(&copy).ok());
        if let Some(flow) = copy.and_then(|copy| flow_of_turn(&request, &copy)) {
            request.insert("flow".into(), flow.into());
        }
    }
    Tasks::open(&directory()?)?.handle(op, request, Moment::current)
}

/// The flow a task added during a clerk's turn comes from: that of the item
/// its key `akasha:<id>` names, or else the one conversation the turn is
/// about. A clerk keeps no environment of its own per turn, so the copy of
/// the turn's items is what tells. Only a flow with a conversation, where a
/// clerk can tell what came of the task, counts.
fn flow_of_turn(request: &Request, copy: &Value) -> Option<String> {
    let items = copy["items"].as_array()?;
    let flow = |item: &Value| {
        let said = item["conversation"].is_string();
        let flow = item["flow"]
            .as_str()
            .filter(|flow| !flow.starts_with("task:"));
        flow.filter(|_| said).map(str::to_owned)
    };
    let key = request.get("key").and_then(Value::as_str);
    if let Some(id) = key.and_then(|key| key.strip_prefix("akasha:")) {
        let item = items.iter().find(|item| item["id"].as_str() == Some(id));
        if let Some(item) = item {
            return flow(item);
        }
    }
    let mut flows: Vec<String> = items.iter().filter_map(flow).collect();
    flows.sort();
    flows.dedup();
    match flows.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}
