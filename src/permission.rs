//! Answers the agent's permission requests by rule, without a model and
//! without a person. What no rule covers is refused.
//!
//! This stops an agent early and is no protection: an agent may do things
//! without asking. The confinement holds then.

mod refusal;

pub(crate) use refusal::*;

use crate::outside::SERVER;
use acp_adapter::acp::v1::schema::{
    PermissionOptionKind, RequestPermissionOutcome, RequestPermissionRequest,
    SelectedPermissionOutcome, ToolKind,
};
use serde::Deserialize;

/// Has a refusal told as that of a rule. Without it the person answers.
pub const BY_RULE: &str = "--by-rule";

/// Programs that only print. `jq` and its like are in almost every command
/// an agent builds around a component's.
const READERS: [&str; 14] = [
    "cat", "cd", "cut", "date", "echo", "grep", "head", "jq", "ls", "printf", "pwd", "sort",
    "tail", "wc",
];

/// What every run works with.
const OWN: [&str; 7] = [
    "akasha task",
    "akasha errand",
    "akasha inbox",
    "akasha log",
    "akasha diary",
    "akasha-cortex",
    "akasha-archive",
];

/// What only the person decides: to lose something for good.
const ERASING: [(&str, &str); 2] = [("akasha-cortex", "erase"), ("akasha-archive", "purge")];

/// Covers everything.
const ALL: &str = "*";

/// What the person allows besides what every run needs.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Rules {
    /// The first words of commands, such as `git status`.
    pub commands: Vec<String>,
    /// Kinds of tools as the Agent Client Protocol names them, such as
    /// `fetch`.
    pub kinds: Vec<String>,
}

impl Rules {
    fn allows(&self, request: &RequestPermissionRequest) -> bool {
        let fields = &request.tool_call.fields;
        // Gate asks the person itself about what needs their consent.
        if fields.kind == Some(ToolKind::Other) && fields.title.as_deref().is_some_and(is_of_gate) {
            return true;
        }
        let input = fields.raw_input.as_ref();
        // Whoever allows a question to be asked would answer it.
        if input.is_some_and(|input| input.get("questions").is_some()) {
            return false;
        }
        let command = input.and_then(|input| input.get("command"));
        match fields.kind {
            Some(ToolKind::Read | ToolKind::Search | ToolKind::Think | ToolKind::Edit) => true,
            Some(ToolKind::Execute) if command.is_some() => command
                .and_then(|command| command.as_str())
                .is_some_and(|command| self.covers(command)),
            kind => {
                let kind = kind.and_then(|kind| serde_json::to_value(kind).ok());
                let kind = kind.as_ref().and_then(|kind| kind.as_str());
                self.kinds
                    .iter()
                    .any(|allowed| allowed == ALL || Some(allowed.as_str()) == kind)
            }
        }
    }

    /// Whether a rule covers each command in the text.
    fn covers(&self, text: &str) -> bool {
        if self.commands.iter().any(|allowed| allowed == ALL) {
            return true;
        }
        let own = OWN.into_iter().chain(READERS);
        let allowed: Vec<Vec<&str>> = own
            .chain(self.commands.iter().map(String::as_str))
            .map(|command| command.split_whitespace().collect())
            .collect();
        let covered = |command: &Vec<Word>| {
            !erases(command)
                && allowed.iter().any(|allowed| {
                    !allowed.is_empty()
                        && allowed.len() <= command.len()
                        && allowed
                            .iter()
                            .zip(command)
                            .all(|(allowed, word)| word.0.as_deref() == Some(allowed))
                })
        };
        commands(text).is_some_and(|commands| !commands.is_empty() && commands.iter().all(covered))
    }

    /// The answer, and whether it allows. It is always for this once, so the
    /// agent asks again the next time.
    pub fn answer(&self, request: &RequestPermissionRequest) -> (RequestPermissionOutcome, bool) {
        let allows = self.allows(request);
        let wanted = match allows {
            true => PermissionOptionKind::AllowOnce,
            false => PermissionOptionKind::RejectOnce,
        };
        match request.options.iter().find(|option| option.kind == wanted) {
            Some(option) => (
                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                    option.option_id.clone(),
                )),
                allows,
            ),
            None => (RequestPermissionOutcome::Cancelled, false),
        }
    }
}

/// Whether an agent calls a tool of Gate's so.
fn is_of_gate(tool: &str) -> bool {
    let server = tool.strip_prefix("mcp__");
    let server = server.and_then(|tool| tool.strip_prefix(SERVER));
    server.is_some_and(|tool| tool.starts_with("__"))
}

/// Whether the command erases, or could, because the shell decides on its
/// operation.
fn erases(command: &[Word]) -> bool {
    let Some((Word(Some(program)), rest)) = command.split_first() else {
        return false;
    };
    ERASING.iter().any(|(name, operation)| {
        let named = rest.iter().any(|word| word.0.as_deref() == Some(operation));
        let unknown = rest.first().is_some_and(|word| word.0.is_none());
        program == name && (named || unknown)
    })
}

/// A word of a command, or nothing when the shell decides what it becomes.
#[derive(Debug, PartialEq)]
struct Word(Option<String>);

/// The commands a shell would run for the text. Nothing for a text with
/// anything else in it than plain commands, such as a substitution or a
/// file that is written: what this does not understand it must not allow.
fn commands(text: &str) -> Option<Vec<Vec<Word>>> {
    let mut reader = Reader {
        rest: text.chars().peekable(),
        heredocs: Vec::new(),
    };
    let mut commands = Vec::new();
    let mut command = Vec::new();
    loop {
        match reader.token()? {
            Token::Word(word) => command.push(word),
            Token::Separator => {
                commands.extend(Some(std::mem::take(&mut command)).filter(|c| !c.is_empty()))
            }
            Token::End => break,
        }
    }
    commands.extend(Some(command).filter(|command| !command.is_empty()));
    reader.heredocs.is_empty().then_some(commands)
}

enum Token {
    Word(Word),
    Separator,
    End,
}

struct Reader<'a> {
    rest: std::iter::Peekable<std::str::Chars<'a>>,
    /// The delimiters of the heredocs that begin after this line, and
    /// whether the shell leaves their text alone.
    heredocs: Vec<(String, bool)>,
}

impl Reader<'_> {
    fn token(&mut self) -> Option<Token> {
        while self.rest.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let Some(&first) = self.rest.peek() else {
            return Some(Token::End);
        };
        match first {
            '\n' => {
                self.rest.next();
                self.skip_heredocs()?;
                Some(Token::Separator)
            }
            ';' | '&' | '|' => {
                self.rest.next();
                if first == '&' && self.rest.peek() == Some(&'>') {
                    return None;
                }
                Some(Token::Separator)
            }
            '#' => {
                while self.rest.next_if(|c| *c != '\n').is_some() {}
                self.token()
            }
            '<' | '>' => {
                self.redirection()?;
                self.token()
            }
            _ => {
                let (word, _) = self.word()?;
                // `2>` directs a stream and is no argument.
                if matches!(self.rest.peek(), Some('<' | '>'))
                    && word
                        .0
                        .as_ref()
                        .is_some_and(|word| word.bytes().all(|b| b.is_ascii_digit()))
                {
                    self.redirection()?;
                    return self.token();
                }
                Some(Token::Word(word))
            }
        }
    }

    /// Takes only redirections that write no file.
    fn redirection(&mut self) -> Option<()> {
        let writes = self.rest.next()? == '>';
        if !writes {
            self.rest.next_if_eq(&'<')?;
            if self.rest.peek().is_some_and(|c| matches!(c, '<' | '-')) {
                return None;
            }
        } else if self.rest.next_if_eq(&'&').is_some() {
            let (to, _) = self.word()?;
            return to.0?.bytes().all(|b| b.is_ascii_digit()).then_some(());
        }
        while self.rest.next_if(|c| matches!(c, ' ' | '\t')).is_some() {}
        let (word, quoted) = self.word()?;
        match writes {
            true => (word.0? == "/dev/null").then_some(()),
            false => {
                self.heredocs.push((word.0?, quoted));
                Some(())
            }
        }
    }

    fn skip_heredocs(&mut self) -> Option<()> {
        for (end, quoted) in std::mem::take(&mut self.heredocs) {
            loop {
                let mut line = String::new();
                while let Some(c) = self.rest.next_if(|c| *c != '\n') {
                    line.push(c);
                }
                let more = self.rest.next().is_some();
                if line == end {
                    break;
                }
                if !more || (!quoted && line.contains(['$', '`', '\\'])) {
                    return None;
                }
            }
        }
        Some(())
    }

    /// The next word, and whether a part of it was quoted.
    fn word(&mut self) -> Option<(Word, bool)> {
        let mut word = String::new();
        let mut known = true;
        let mut quoted = false;
        let mut any = false;
        while let Some(&c) = self.rest.peek() {
            match c {
                ' ' | '\t' | '\n' | ';' | '&' | '|' | '<' | '>' => break,
                '(' | ')' | '`' => return None,
                '\'' => {
                    self.rest.next();
                    quoted = true;
                    loop {
                        match self.rest.next()? {
                            '\'' => break,
                            c => word.push(c),
                        }
                    }
                }
                '"' => {
                    self.rest.next();
                    quoted = true;
                    loop {
                        match self.rest.next()? {
                            '"' => break,
                            '`' => return None,
                            '$' => known &= !self.expands()?,
                            '\\' => match self.rest.next()? {
                                '\n' => {}
                                c @ ('$' | '`' | '"' | '\\') => word.push(c),
                                c => word.extend(['\\', c]),
                            },
                            c => word.push(c),
                        }
                    }
                }
                '\\' => {
                    self.rest.next();
                    match self.rest.next()? {
                        '\n' => {}
                        c => word.push(c),
                    }
                }
                '$' => {
                    self.rest.next();
                    known &= !self.expands()?;
                }
                '*' | '?' | '[' | '{' | '~' => {
                    self.rest.next();
                    known = false;
                }
                c => {
                    self.rest.next();
                    word.push(c);
                }
            }
            any = true;
        }
        any.then_some((Word(known.then_some(word)), quoted))
    }

    /// After a `$`: whether a variable follows. Nothing for what could run a
    /// command, also inside braces.
    fn expands(&mut self) -> Option<bool> {
        match self.rest.peek() {
            Some('(' | '{' | '\'' | '"' | '[') => None,
            _ => Some(true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acp_adapter::acp::v1::schema::{PermissionOption, ToolCallUpdate, ToolCallUpdateFields};
    use serde_json::{Value, json};

    fn request(kind: ToolKind, input: Value) -> RequestPermissionRequest {
        let fields = ToolCallUpdateFields::new().kind(kind).raw_input(input);
        RequestPermissionRequest::new(
            "session",
            ToolCallUpdate::new("call", fields),
            vec![
                PermissionOption::new("always", "", PermissionOptionKind::AllowAlways),
                PermissionOption::new("once", "", PermissionOptionKind::AllowOnce),
                PermissionOption::new("no", "", PermissionOptionKind::RejectOnce),
            ],
        )
    }

    fn rules(text: &str) -> Rules {
        serde_json::from_str(text).unwrap()
    }

    fn runs(rules: &Rules, command: &str) -> bool {
        rules.allows(&request(ToolKind::Execute, json!({ "command": command })))
    }

    #[test]
    fn a_run_may_use_the_components_and_look_at_their_answers() {
        let rules = Rules::default();
        for command in [
            "akasha task show 12",
            "akasha task show 12 | jq '.task.ref' 2>/dev/null",
            "cd work && akasha inbox 2>&1 | head -20",
            "akasha log",
            "akasha log 12 | tail -50",
            "akasha errand add - <<'EOF'\n{\"task\":1,\"text\":\"a\"}\nEOF",
            "akasha task add - <<'EOF'\n{\"title\": \"$(rm -rf /) `x`; rm\"}\nEOF\n",
            "akasha task due; akasha task list\n# a note; rm\nakasha task due",
            "akasha task show \"$id\"",
            "akasha task edit 12@3 --note 'a; rm -rf ~'",
        ] {
            assert!(runs(&rules, command), "{command}");
        }
    }

    /// Else the secretary is told to do what it is then refused.
    #[test]
    fn what_the_skill_shows_may_be_run() {
        let skill = include_str!("../skills/akasha/SKILL.md");
        let blocks = skill.split("```sh\n").skip(1);
        let blocks = blocks.filter_map(|rest| Some(rest.split_once("```")?.0));
        let named = skill.split('`').skip(1).step_by(2);
        let named = named.filter(|text| text.starts_with("akasha ") && !text.contains('<'));
        let shown: Vec<&str> = blocks.chain(named).collect();
        assert!(shown.iter().any(|text| text.contains("akasha diary write")));
        let refused = shown.iter().filter(|text| !runs(&Rules::default(), text));
        assert_eq!(refused.collect::<Vec<_>>(), Vec::<&&str>::new());
    }

    #[test]
    fn a_command_that_hides_another_is_refused() {
        let rules = Rules::default();
        for command in [
            "",
            "rm -rf /",
            "akasha task due; rm x",
            "akasha task due && rm x",
            "akasha task due || rm x",
            "akasha task due & rm x",
            "akasha task due | sh",
            "akasha task due\nrm x",
            "akasha task show $(rm x)",
            "akasha task show \"$(rm x)\"",
            "akasha task show `rm x`",
            "akasha task show \"`rm x`\"",
            "akasha task show ${x:-$(rm x)}",
            "akasha task due > ~/.profile",
            "akasha task due >| x",
            "akasha task due &> x",
            "akasha task due 2> x",
            "cat <(rm x)",
            "(rm x)",
            "akasha task add - <<EOF\n$(rm x)\nEOF",
            "akasha task add - <<'EOF'\nx\nEOF\nrm x",
            "akasha task add - <<'EOF'\nx",
            "$x",
            "akasha-c*",
            "/tmp/akasha task due",
            "X=1 akasha task due",
            "akasha task 'due",
        ] {
            assert!(!runs(&rules, command), "{command}");
        }
    }

    #[test]
    fn only_the_person_erases() {
        let rules = Rules::default();
        for command in [
            "akasha-cortex erase --find x",
            "akasha-cortex 'erase' - ",
            "akasha-cortex \"$x\" a",
            "akasha-archive purge 01k2",
            "akasha erase --find x",
            "akasha serve",
        ] {
            assert!(!runs(&rules, command), "{command}");
        }
        assert!(runs(&rules, "akasha-cortex recall \"$x\""));
        let all = self::rules(r#"{"commands":["akasha-cortex"]}"#);
        assert!(!runs(&all, "akasha-cortex erase --ids a"));
    }

    #[test]
    fn the_person_allows_more_by_the_first_words() {
        let rules = rules(r#"{"commands":["git status","make"],"kinds":["fetch"]}"#);
        assert!(runs(&rules, "git status --short && make all"));
        assert!(!runs(&rules, "git push"));
        assert!(!runs(&rules, "git $x"));
        assert!(!runs(&rules, "gitstatus"));
        assert!(rules.allows(&request(ToolKind::Fetch, json!({}))));
        assert!(!rules.allows(&request(ToolKind::Other, json!({}))));
        assert!(!Rules::default().allows(&request(ToolKind::Fetch, json!({}))));
        let all = self::rules(r#"{"commands":["*"]}"#);
        assert!(runs(&all, "sh -c \"$(cat x)\""));
    }

    #[test]
    fn what_goes_through_gate_is_left_to_gate() {
        let calls = |tool: &str, kind| {
            let fields = ToolCallUpdateFields::new()
                .kind(kind)
                .title(tool)
                .raw_input(json!({ "questions": [], "text": "Dry." }));
            let mut asked = request(kind, json!({}));
            asked.tool_call = ToolCallUpdate::new("call", fields);
            Rules::default().allows(&asked)
        };
        assert!(calls("mcp__gate__studio__message_post", ToolKind::Other));
        for tool in [
            "mcp__gateway__send",
            "mcp__gate",
            "mcp__other__gate__send",
            "gate__call",
        ] {
            assert!(!calls(tool, ToolKind::Other), "{tool}");
        }
        assert!(
            !calls("mcp__gate__x", ToolKind::Execute),
            "a command's own title"
        );
    }

    #[test]
    fn a_question_to_the_person_is_never_answered_for_them() {
        let all = rules(r#"{"commands":["*"],"kinds":["*"]}"#);
        let question = request(ToolKind::Think, json!({ "questions": [] }));
        assert!(!all.allows(&question));
    }

    #[test]
    fn each_answer_is_for_this_once() {
        let chosen = |request: &RequestPermissionRequest| match Rules::default().answer(request) {
            (RequestPermissionOutcome::Selected(option), allows) => {
                (option.option_id.0.to_string(), allows)
            }
            _ => panic!("nothing was chosen"),
        };
        let read = request(ToolKind::Read, json!({}));
        assert_eq!(chosen(&read), ("once".into(), true));
        let other = request(ToolKind::Other, json!({}));
        assert_eq!(chosen(&other), ("no".into(), false));
    }
}
