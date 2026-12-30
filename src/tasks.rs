//! The tasks as `akasha task` answers for them on this computer.

pub use akasha_task::*;

use serde_json::Value;
use std::io::Read;
use std::path::PathBuf;

/// The directory the tasks are kept in, as the environment names it.
fn directory() -> Result<PathBuf> {
    let root = crate::places::directory()
        .map_err(|_| TaskError::Configuration("AKASHA_DIR must be an absolute directory"))?;
    Ok(crate::places::tasks(&root))
}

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
