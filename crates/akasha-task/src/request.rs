use super::error::{Result, TaskError};
use serde_json::{Map, Value};

/// The fields of one request, whichever way it was written.
pub type Request = Map<String, Value>;

/// What a command line asks for.
#[derive(Debug)]
pub enum Call {
    /// Run the operation with this request.
    Run(&'static str, Request),
    /// Run the operation with the JSON object on stdin.
    Stdin(&'static str),
}

struct Operation {
    name: &'static str,
    arguments: &'static [&'static str],
    options: &'static [&'static str],
    /// Whether it takes `note`, `by` and `key`.
    changes: bool,
}

const COMMON: &[&str] = &["note", "by", "key"];

const OPERATIONS: &[Operation] = &[
    Operation {
        name: "add",
        arguments: &["title"],
        options: &[
            "why",
            "next",
            "waits_for",
            "at",
            "every",
            "until",
            "because",
            "zone",
            "brief",
            "flow",
        ],
        changes: true,
    },
    Operation {
        name: "list",
        arguments: &[],
        options: &["state", "unread", "untold", "unanswered", "limit"],
        changes: false,
    },
    Operation {
        name: "due",
        arguments: &[],
        options: &[],
        changes: false,
    },
    Operation {
        name: "show",
        arguments: &["task"],
        options: &["log"],
        changes: false,
    },
    Operation {
        name: "edit",
        arguments: &["task"],
        options: &[
            "title",
            "why",
            "next",
            "waits_for",
            "at",
            "every",
            "until",
            "because",
            "zone",
            "hold",
            "stage",
        ],
        changes: true,
    },
    Operation {
        name: "comment",
        arguments: &["task", "text"],
        options: &[],
        changes: true,
    },
    Operation {
        name: "hold",
        arguments: &["task"],
        options: &["until", "hold"],
        changes: true,
    },
    Operation {
        name: "release",
        arguments: &["task"],
        options: &[
            "hold",
            "next",
            "waits_for",
            "until",
            "because",
            "at",
            "zone",
            "again",
        ],
        changes: true,
    },
    Operation {
        name: "ask",
        arguments: &["task", "question"],
        options: &[
            "parts",
            "beside",
            "hold",
            "next",
            "waits_for",
            "until",
            "because",
            "at",
            "zone",
        ],
        changes: true,
    },
    Operation {
        name: "answer",
        arguments: &["task", "answer"],
        options: &["part", "answers"],
        changes: true,
    },
    Operation {
        name: "done",
        arguments: &["task"],
        options: &["hold", "report", "until", "because", "zone"],
        changes: true,
    },
    Operation {
        name: "read",
        arguments: &["report"],
        options: &[],
        changes: true,
    },
    Operation {
        name: "told",
        arguments: &["task"],
        options: &["unreached"],
        changes: true,
    },
    Operation {
        name: "drop",
        arguments: &["task"],
        options: &[],
        changes: true,
    },
    Operation {
        name: "reopen",
        arguments: &["task"],
        options: &["next", "until", "because", "at", "zone"],
        changes: true,
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Flag,
    Number,
    Text,
    /// Objects, which only a request in JSON can hold.
    List,
}

fn kind(field: &str) -> Kind {
    match field {
        "brief" | "unread" | "untold" | "unanswered" | "unreached" | "again" => Kind::Flag,
        "limit" | "log" => Kind::Number,
        "parts" | "answers" => Kind::List,
        _ => Kind::Text,
    }
}

impl Operation {
    fn find(name: &str) -> Result<&'static Self> {
        OPERATIONS
            .iter()
            .find(|operation| operation.name == name)
            .ok_or_else(|| TaskError::malformed("unknown operation; see --help"))
    }

    fn field(&self, name: &str) -> Option<&'static str> {
        let common = if self.changes { COMMON } else { &[] };
        self.arguments
            .iter()
            .chain(self.options)
            .chain(common)
            .find(|field| **field == name)
            .copied()
    }

    /// The field an option such as `--waits-for` stands for.
    fn option(&self, option: &str) -> Option<&'static str> {
        option
            .strip_prefix("--")
            .filter(|option| !option.contains('_'))
            .and_then(|option| self.field(&option.replace('-', "_")))
            .filter(|field| !self.arguments.contains(field))
    }
}

/// Takes `--text` out of a command line and tells whether it was there. One
/// that is the value of another option or follows `--` is text to keep.
pub fn take_text(args: &mut Vec<String>) -> bool {
    let operation = args
        .iter()
        .find(|arg| *arg != "--text")
        .and_then(|name| Operation::find(name).ok());
    let mut found = false;
    let mut at = 0;
    while at < args.len() && args[at] != "--" {
        if args[at] == "--text" {
            args.remove(at);
            found = true;
            continue;
        }
        let takes_value = operation
            .and_then(|operation| operation.option(&args[at]))
            .is_some_and(|field| kind(field) != Kind::Flag);
        at += if takes_value { 2 } else { 1 };
    }
    found
}

/// Reads a command line, without `--text`, which concerns only the answer.
pub fn parse(args: &[String]) -> Result<Call> {
    let Some((name, mut rest)) = args.split_first() else {
        return Err(TaskError::malformed("name an operation; see --help"));
    };
    let operation = Operation::find(name)?;
    if rest == ["-"] {
        return Ok(Call::Stdin(operation.name));
    }
    let mut request = Request::new();
    let mut arguments = operation.arguments.iter();
    let mut only_arguments = false;
    while let Some((arg, after)) = rest.split_first() {
        rest = after;
        if only_arguments || !arg.starts_with('-') {
            let field = arguments.next().ok_or_else(|| {
                TaskError::malformed("too many arguments; quote text that has spaces")
            })?;
            request.insert((*field).into(), arg.as_str().into());
            continue;
        }
        if arg == "--" {
            only_arguments = true;
            continue;
        }
        if arg == "-" {
            return Err(TaskError::malformed(
                "a request on stdin takes no other arguments",
            ));
        }
        let (option, attached) = match arg.split_once('=') {
            Some((option, value)) => (option, Some(value)),
            None => (arg.as_str(), None),
        };
        let field = operation
            .option(option)
            .ok_or_else(|| TaskError::malformed("unknown option; see --help"))?;
        let mut value = || -> Result<&str> {
            if let Some(value) = attached {
                return Ok(value);
            }
            let (value, after) = rest
                .split_first()
                .ok_or_else(|| TaskError::malformed(format!("{field} needs a value")))?;
            rest = after;
            Ok(value)
        };
        let value: Value = match kind(field) {
            Kind::Flag if attached.is_some() => {
                return Err(TaskError::malformed(format!("{field} takes no value")));
            }
            Kind::Flag => true.into(),
            Kind::Number => value()?
                .parse::<u64>()
                .map_err(|_| TaskError::malformed(format!("{field} must be a number")))?
                .into(),
            Kind::Text => value()?.into(),
            Kind::List => {
                return Err(TaskError::malformed(format!(
                    "{field} takes a request as JSON on stdin"
                )));
            }
        };
        if request.insert(field.into(), value).is_some() {
            return Err(TaskError::malformed(format!("{field} is given twice")));
        }
    }
    Ok(Call::Run(operation.name, request))
}

/// Refuses a request whose fields the operation does not know, lacks or has
/// with a value of another kind.
pub(crate) fn check(name: &str, request: &Request) -> Result<&'static str> {
    let operation = Operation::find(name)?;
    for (name, value) in request {
        let field = operation.field(name).ok_or_else(|| {
            TaskError::malformed("a field is not one this operation knows; see --help")
        })?;
        match kind(field) {
            Kind::Flag if !value.is_boolean() => {
                return Err(TaskError::malformed(format!("{field} must be a boolean")));
            }
            Kind::Number if value.as_u64().is_none_or(|number| number == 0) => {
                return Err(TaskError::malformed(format!(
                    "{field} must be a number above zero"
                )));
            }
            Kind::List if value.as_array().is_none_or(Vec::is_empty) => {
                return Err(TaskError::malformed(format!(
                    "{field} must be a list that is not empty"
                )));
            }
            Kind::Text => {
                let text = value
                    .as_str()
                    .ok_or_else(|| TaskError::malformed(format!("{field} must be a string")))?;
                // An empty `waits_for` says that the waiting is over.
                if text.trim().is_empty() && field != "waits_for" {
                    return Err(TaskError::malformed(format!("{field} must not be empty")));
                }
            }
            _ => {}
        }
    }
    for field in operation.arguments {
        let is_told = *field == "answer" && request.contains_key("answers");
        if !request.contains_key(*field) && !is_told {
            return Err(TaskError::malformed(format!("{field} is missing")));
        }
    }
    Ok(operation.name)
}
