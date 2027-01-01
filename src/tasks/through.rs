use super::{Calls, Result, TaskError, Trouble};
use serde_json::{Map, Value, json};
use std::time::Duration;

/// Names to the programs of a run the address at which its own proxy leads to
/// Gate, as that run.
pub const GATE: &str = "AKASHA_GATE_AT";

/// Gate answers a call after 50 seconds at the latest, if only that it waits.
const PATIENCE: Duration = Duration::from_secs(70);
const LARGEST: u64 = 16 << 20;
/// What the person is told a change is for where they are asked.
const REASON: &str = "Keep the item of a task on the board up to date";

/// The tools of an account, called through Gate as the run this program
/// belongs to. Gate judges each call like any other of the run.
pub(super) struct Through {
    at: String,
    account: String,
    agent: ureq::Agent,
}

impl Through {
    pub fn new(at: String, account: String) -> Self {
        let agent = ureq::Agent::config_builder()
            // The address is that of the proxy itself.
            .proxy(None)
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(PATIENCE))
            .build();
        Self {
            at,
            account,
            agent: ureq::Agent::new_with_config(agent),
        }
    }
}

impl Calls for Through {
    fn call(
        &self,
        tool: &str,
        mut arguments: Map<String, Value>,
        key: Option<&str>,
    ) -> Result<Value> {
        if let Some(key) = key {
            // The work can end before the person decides.
            let told = json!({ "key": key, "reason": REASON, "goes_on": true });
            arguments.insert("gate".into(), told);
        }
        let name = format!("{}__{}", self.account, tool.replace('.', "_"));
        let body = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": name, "arguments": arguments },
        });
        let lost = || {
            TaskError::tracker(match key {
                Some(_) => Trouble::Unknown,
                None => Trouble::Failed,
            })
        };
        let sent = self
            .agent
            .post(&self.at)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-11-25")
            .send(body.to_string());
        let mut answer = match sent {
            Ok(answer) => answer,
            Err(ureq::Error::ConnectionFailed) => {
                return Err(TaskError::tracker(Trouble::Unreachable));
            }
            Err(ureq::Error::Io(error))
                if error.kind() == std::io::ErrorKind::ConnectionRefused =>
            {
                return Err(TaskError::tracker(Trouble::Unreachable));
            }
            Err(_) => return Err(lost()),
        };
        match answer.status().as_u16() {
            200 => {}
            // Nothing went to Gate: none runs, or the run has no way there.
            400..=499 | 502 | 503 => return Err(TaskError::tracker(Trouble::Unreachable)),
            _ => return Err(lost()),
        }
        let body = answer.body_mut().with_config().limit(LARGEST);
        let text = body.read_to_string().map_err(|_| lost())?;
        let told: Value = serde_json::from_str(&text).map_err(|_| lost())?;
        match told["error"]["code"].as_i64() {
            // There is no such tool.
            Some(-32602) => Err(TaskError::tracker(Trouble::Failed)),
            Some(_) => Err(lost()),
            None => came(&told),
        }
    }
}

/// What came of a call, as Gate tells it.
fn came(told: &Value) -> Result<Value> {
    let result = &told["result"];
    let gate = &result["structuredContent"]["gate"];
    let trouble = match gate["state"].as_str() {
        Some("done") if gate["withheld"] == true => Trouble::Refused,
        Some("done") => return answered(&result["structuredContent"]["result"]),
        Some("waiting") => Trouble::Waiting,
        Some("stopped") => Trouble::Refused,
        Some("unknown") => Trouble::Unknown,
        _ if result["structuredContent"]["error"]["code"] == "missing_permission" => {
            Trouble::NotAllowed
        }
        // Gate refused the call itself, such as a tool it does not have.
        _ => Trouble::Failed,
    };
    let error = TaskError::tracker(trouble);
    Err(match gate["call"].as_str() {
        Some(call) => error.of_call(call),
        None => error,
    })
}

/// What the service answered, which its connector wraps.
pub(crate) fn answered(result: &Value) -> Result<Value> {
    match result["is_error"] == true {
        true => Err(TaskError::tracker(Trouble::Failed)),
        false => Ok(result.get("answer").unwrap_or(result).clone()),
    }
}
