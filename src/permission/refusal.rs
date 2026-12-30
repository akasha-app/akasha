//! Tells the agent why a rule refused what it wanted. The adapter words every
//! refusal as the user's, and an agent takes that for the person's will.

use super::{OWN, READERS, commands, erases};
use acp_adapter::claude::permission;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

/// How the adapter begins when nobody answered it, which is no refusal.
const UNANSWERED: &str = "acp-adapter could not ask";

const PLAIN: &str = "Akasha's rule refused this by itself. The person was not asked, so this \
says nothing about what they want.";

/// What to tell an agent whose call with this input a rule refused.
fn reason(input: &Value) -> String {
    if input.get("questions").is_some() {
        return "Nobody watches this run, so nobody saw the question. Ask the person in the task."
            .into();
    }
    let Some(command) = input.get("command").and_then(Value::as_str) else {
        return "Akasha's rule refused this tool by itself, without asking the person. It is a \
                limit they can lift in the settings. Do without it, or say in the task what you \
                need it for."
            .into();
    };
    let commands = commands(command);
    if commands.iter().flatten().any(|command| erases(command)) {
        return "Akasha's rule refused this by itself: only the person erases for good. Ask them \
                in the task to do it."
            .into();
    }
    let why = match commands {
        None => {
            "The rule cannot tell from the text what this would run or write: it holds a \
             substitution, a group, a redirection to or from a file, or something like it."
        }
        Some(_) => {
            "Something in it is not a command the rule knows. A loop, a condition, an \
             interpreter such as `python3` or `sh`, and a variable set before a command count \
             as that too, whatever they would run."
        }
    };
    format!(
        "{PLAIN} {why} Make one plain command per call, such as `akasha task show 12`, and \
         repeat the call instead of looping. What passes begins with {}, with one of {}, or with \
         what the person added in the settings. Give a command its input by a heredoc with a \
         quoted end, `<<'EOF'`. If the plain command is refused too, say in the task what you \
         need it for.",
        named(&OWN),
        named(&READERS),
    )
}

fn named(commands: &[&str]) -> String {
    let commands: Vec<String> = commands.iter().map(|one| format!("`{one}`")).collect();
    commands.join(", ")
}

/// Answers Claude Code's permission prompts as the adapter does, except that a
/// refusal says why.
pub(crate) async fn serve(
    address: &str,
    input: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> std::io::Result<()> {
    let mut lines = BufReader::new(input).lines();
    while let Some(line) = lines.next_line().await? {
        let mut answer = Vec::new();
        permission::serve(address, format!("{line}\n").as_bytes(), &mut answer).await?;
        let answer = explained(&line, &answer).unwrap_or(answer);
        output.write_all(&answer).await?;
        output.flush().await?;
    }
    Ok(())
}

/// The answer with the reason in it. Nothing for one that refuses nothing.
fn explained(request: &str, answer: &[u8]) -> Option<Vec<u8>> {
    let request: Value = serde_json::from_str(request).ok()?;
    let mut answer: Value = serde_json::from_slice(answer).ok()?;
    let text = answer.pointer_mut("/result/content/0/text")?;
    let mut decision: Value = serde_json::from_str(text.as_str()?).ok()?;
    let is_unanswered = decision["message"]
        .as_str()
        .is_some_and(|message| message.starts_with(UNANSWERED));
    if decision["behavior"] != "deny" || is_unanswered {
        return None;
    }
    decision["message"] = reason(&request["params"]["arguments"]["input"]).into();
    *text = decision.to_string().into();
    Some(format!("{answer}\n").into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use acp_adapter::claude::permission::Listener;
    use serde_json::json;

    fn call(input: Value) -> String {
        let arguments = json!({ "tool_name": "Bash", "input": input });
        let params = json!({ "name": "approve", "arguments": arguments });
        json!({ "id": 7, "method": "tools/call", "params": params }).to_string()
    }

    /// What the agent is told for the request when the adapter decides so.
    fn told(request: &str, decision: Option<Value>) -> Value {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut out = Vec::new();
        runtime.block_on(async {
            let listener = decision
                .as_ref()
                .map(|_| Listener::bind(dir.path()).unwrap());
            let address = listener
                .as_ref()
                .map_or("/nowhere".into(), |listener| listener.address().to_owned());
            let adapter = async {
                let Some(listener) = &listener else { return };
                let (read, mut write) = listener.accept().await.unwrap();
                BufReader::new(read).lines().next_line().await.unwrap();
                let line = format!("{}\n", decision.unwrap());
                write.write_all(line.as_bytes()).await.unwrap();
            };
            let input = format!("{request}\n");
            let (served, ()) = tokio::join!(serve(&address, input.as_bytes(), &mut out), adapter);
            served.unwrap();
        });
        let answer: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(answer["id"], 7);
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }

    fn refused(input: Value) -> String {
        let denied = json!({ "behavior": "deny", "message": "The user rejected this tool call." });
        let told = told(&call(input), Some(denied));
        assert_eq!(told["behavior"], "deny", "nothing more is allowed");
        told["message"].as_str().unwrap().into()
    }

    #[test]
    fn a_command_refused_for_its_form_is_not_told_as_the_persons_will() {
        for (command, cause) in [
            (
                "python3 -I - <<'EOF'\nsubprocess.run(['akasha','task','done','1@2'])\nEOF",
                "interpreter",
            ),
            ("for n in 1 2; do akasha task show $n; done", "loop"),
            ("ID=1 akasha task show $ID", "variable set before"),
            ("akasha task show $(cat id)", "substitution"),
            ("akasha task list > tasks.json", "redirection"),
        ] {
            let told = refused(json!({ "command": command }));
            assert!(told.contains("Akasha's rule refused"), "{told}");
            assert!(told.contains("The person was not asked"), "{told}");
            assert!(told.contains(cause), "{command}: {told}");
            assert!(told.contains("one plain command per call"), "{told}");
            assert!(!told.contains("user rejected"), "{told}");
        }
    }

    #[test]
    fn what_only_the_person_may_do_is_told_as_that() {
        let told = refused(json!({ "command": "akasha-cortex erase --ids a" }));
        assert!(told.contains("only the person erases"), "{told}");
        assert!(
            !told.contains("plain command"),
            "no form makes it pass: {told}"
        );
        let told = refused(json!({ "questions": [] }));
        assert!(told.contains("Ask the person in the task"), "{told}");
        let told = refused(json!({ "url": "https://example.com" }));
        assert!(told.contains("a limit they can lift"), "{told}");
    }

    #[test]
    fn what_is_no_refusal_is_passed_on_as_it_is() {
        let input = json!({ "command": "akasha task due" });
        let allowed = json!({ "behavior": "allow", "updatedInput": input });
        assert_eq!(told(&call(input.clone()), Some(allowed.clone())), allowed);
        let failed = told(&call(input), None);
        let message = failed["message"].as_str().unwrap();
        assert!(message.starts_with(UNANSWERED), "{message}");
    }
}
