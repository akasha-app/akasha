//! What the tools of Linear's MCP server take, as the server listed them on
//! 2027-01-01. A stand-in that lets anything else pass hides a call that the
//! server would refuse.

use serde_json::{Map, Value};

/// The tools a tracker and the watch of Gate call, each with its `name`, whether it only `reads`, and
/// the schema of what it `takes`.
pub fn tools() -> Vec<Value> {
    serde_json::from_str(include_str!("linear-tools.json")).unwrap()
}

/// Says what the server would not take of a call.
pub fn refused(tool: &str, given: &Map<String, Value>) -> Option<String> {
    let Some(tool) = tools().into_iter().find(|one| one["name"] == tool) else {
        return Some(format!("there is no tool {tool}"));
    };
    let all = &tool["takes"];
    misfit(all, all, &Value::Object(given.clone())).map(|at| format!("{}{at}", tool["name"]))
}

fn misfit(all: &Value, schema: &Value, given: &Value) -> Option<String> {
    let rules = schema.as_object().unwrap();
    rules.iter().find_map(|(rule, set)| {
        let fits = match rule.as_str() {
            "type" => match set {
                Value::Array(kinds) => kinds.iter().any(|kind| is_a(kind, given)),
                kind => is_a(kind, given),
            },
            "const" => set == given,
            "enum" => set.as_array().unwrap().contains(given),
            "format" => match set.as_str().unwrap() {
                "uuid" => given.as_str().is_some_and(is_uuid),
                other => panic!("nothing here knows the format {other}"),
            },
            "minimum" => given.as_f64() >= set.as_f64(),
            "exclusiveMinimum" => given.as_f64() > set.as_f64(),
            "maximum" => given.as_f64() <= set.as_f64(),
            "minLength" => length(given) >= set.as_u64(),
            "maxLength" => length(given) <= set.as_u64(),
            "minItems" => given.as_array().map(|all| all.len() as u64) >= set.as_u64(),
            "maxItems" => given.as_array().map(|all| all.len() as u64) <= set.as_u64(),
            "anyOf" | "oneOf" => {
                let ways = set.as_array().unwrap().iter();
                ways.into_iter()
                    .any(|one| misfit(all, one, given).is_none())
            }
            "$ref" => {
                let named = all.pointer(set.as_str().unwrap().strip_prefix('#').unwrap());
                return misfit(all, named.unwrap(), given);
            }
            "required" => {
                let names = set.as_array().unwrap().iter();
                let mut names = names.map(|name| name.as_str().unwrap());
                return names
                    .find(|name| given.get(name).is_none())
                    .map(|name| format!(" lacks {name}"));
            }
            "items" => {
                let mut items = given.as_array()?.iter();
                return items.find_map(|one| misfit(all, set, one));
            }
            "properties" => {
                let mut given = given.as_object()?.iter();
                return given.find_map(|(name, one)| {
                    misfit(all, set.get(name)?, one).map(|at| format!(".{name}{at}"))
                });
            }
            "additionalProperties" => {
                let known = |name: &String| rules.get("properties")?.get(name);
                let mut given = given.as_object()?.iter();
                return given.find_map(|(name, one)| match set {
                    _ if known(name).is_some() => None,
                    Value::Bool(may) => (!may).then(|| format!(" takes no {name}")),
                    set => misfit(all, set, one).map(|at| format!(".{name}{at}")),
                });
            }
            "propertyNames" => {
                let mut names = given.as_object()?.keys();
                return names.find_map(|name| misfit(all, set, &name.as_str().into()));
            }
            "$defs" => true,
            other => panic!("nothing here knows the rule {other}"),
        };
        (!fits).then(|| format!(" is no {rule} {set}"))
    })
}

fn is_a(kind: &Value, given: &Value) -> bool {
    match kind.as_str().unwrap() {
        "object" => given.is_object(),
        "array" => given.is_array(),
        "string" => given.is_string(),
        "boolean" => given.is_boolean(),
        "integer" => given.is_u64() || given.is_i64(),
        "number" => given.is_number(),
        "null" => given.is_null(),
        other => panic!("nothing here knows the type {other}"),
    }
}

fn length(given: &Value) -> Option<u64> {
    given.as_str().map(|text| text.chars().count() as u64)
}

fn is_uuid(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let lengths: Vec<usize> = parts.iter().map(|part| part.len()).collect();
    lengths == [8, 4, 4, 4, 12] && parts.concat().chars().all(|c| c.is_ascii_hexdigit())
}

/// The order the server was seen to tell fields in. Others come before the last.
const FIRST: [&str; 15] = [
    "generatedFilter",
    "totalCount",
    "page",
    "offset",
    "count",
    "id",
    "type",
    "url",
    "createdAt",
    "author",
    "name",
    "title",
    "body",
    "description",
    "statusType",
];
const LAST: &str = "entityName";

/// An answer in the words the server was seen to use: a value as it is, without
/// quotes, also where there is none, and several lines set in behind `|`.
pub fn said(answer: &Value) -> Value {
    let mut told = String::new();
    say(answer, 0, &mut told);
    told.into()
}

fn say(all: &Value, depth: usize, told: &mut String) {
    let set_in = " ".repeat(depth);
    let all = all.as_object().expect("only fields are told of");
    let mut all: Vec<_> = all.iter().collect();
    all.sort_by_key(|(name, _)| {
        let first = FIRST.iter().position(|one| one == name);
        (*name == LAST, first.unwrap_or(FIRST.len()))
    });
    for (name, value) in all {
        match value {
            Value::Array(all) if all.is_empty() => *told += &format!("{set_in}{name}: []\n"),
            Value::Array(all) => {
                *told += &format!("{set_in}{name}:\n");
                for one in all {
                    *told += &format!("{set_in} -\n");
                    say(one, depth + 2, told);
                }
            }
            Value::Object(_) => {
                *told += &format!("{set_in}{name}:\n");
                say(value, depth + 1, told);
            }
            Value::String(text) if text.contains('\n') => {
                *told += &format!("{set_in}{name}: |\n");
                for line in text.split('\n') {
                    *told += &format!("{set_in} {line}\n");
                }
            }
            Value::String(text) => *told += &format!("{set_in}{name}: {text}\n"),
            other => *told += &format!("{set_in}{name}: {other}\n"),
        }
    }
}
