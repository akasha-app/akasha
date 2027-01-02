//! What the person keeps in Archive, as the pages show it. It is only ever
//! read, through the command of Archive itself.

use crate::components::{answer, plain};
use crate::error::{Error, Result};
use crate::places::Places;
use crate::{markdown, program};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const PROGRAM: &str = "akasha-archive";

const PATIENCE: Duration = Duration::from_secs(60);

/// The most documents one list holds. Archive takes a while to read each.
const MOST: usize = 500;

/// How many are named that are only alike, or only share a topic.
const ALIKE: usize = 5;
const SHARED: usize = 30;

/// Before it there is no day that Archive takes.
const OLDEST: Date = jiff::civil::date(1, 1, 1);

/// What a list is narrowed to.
#[derive(Default)]
pub struct Asks<'a> {
    pub words: &'a str,
    pub from: Option<Date>,
    pub topic: Option<&'a str>,
    pub kind: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub limit: usize,
}

/// Puts requests to an operation of Archive, and has an answer to each.
type Ask = Box<dyn Fn(&str, &[Value]) -> Result<Vec<Value>> + Send + Sync>;

pub struct Library {
    ask: Ask,
}

/// What a search told of a document, and what is in it.
struct Document {
    found: Value,
    read: Value,
}

impl Library {
    /// Nothing where there is no Archive.
    pub fn of(places: &Places, program: &Path) -> Option<Self> {
        let program = program::find(program).ok()?.path;
        let root = places.root().to_owned();
        Some(Self {
            ask: Box::new(move |operation, requests| run(&program, &root, operation, requests)),
        })
    }

    /// The documents that were asked for: the best match first where there are
    /// words to look for, and otherwise the latest first.
    pub fn list(&self, asks: &Asks, today: Date) -> Result<Value> {
        let limit = asks.limit.clamp(1, MOST);
        let words = asks.words.trim();
        let (mut found, semantic) = match words.is_empty() {
            true => (self.latest(asks, limit + 1, today)?, Value::Null),
            false => {
                let filters = filters(asks, asks.from, None);
                let request = json!({ "query": words, "filters": filters, "limit": limit + 1 });
                let mut answer = self.one_answer("search", request)?;
                let semantic = answer["sources"]["semantic"].take();
                (self.read(list(&mut answer, "results"))?, semantic)
            }
        };
        let (is_all, is_full) = (found.len() <= limit, limit == MOST);
        found.truncate(limit);
        let listed = found.iter().map(|one| listed(&one.found, &one.read));
        let documents: Vec<Value> = listed.collect();
        let kinds: BTreeSet<&str> = documents
            .iter()
            .filter_map(|one| one["kind"].as_str())
            .collect();
        let vocabulary = self.one_answer("vocabulary", json!({}))?;
        Ok(json!({
            "q": words,
            "more": !is_all && !is_full,
            // There are others, and only a narrower question leads to them.
            "cut": !is_all && is_full,
            "topics": names(&vocabulary["topics"], "name"),
            "tags": names(&vocabulary["tags"], "name"),
            "kinds": kinds,
            "semantic": semantic,
            "documents": documents,
        }))
    }

    /// The latest documents, at most so many. Archive tells no day with what
    /// it finds, but finds what is of some days, so the days are narrowed down
    /// to those with hardly more than are wanted before any is read.
    fn latest(&self, asks: &Asks, most: usize, today: Date) -> Result<Vec<Document>> {
        // Another search takes longer than to read a few too many.
        let bearable = most + most / 4;
        let find = |from: Option<Date>, to: Option<Date>, limit: usize| {
            let request = json!({ "filters": filters(asks, from, to), "limit": limit });
            let mut answer = self.one_answer("search", request)?;
            Ok::<_, Error>(list(&mut answer, "results"))
        };
        let all = find(asks.from, None, bearable + 1)?;
        if all.len() <= bearable {
            return self.in_order(all, most);
        }
        let day = |back: i32| Some(today.saturating_sub(back.days()));
        let oldest = asks.from.unwrap_or(OLDEST).max(OLDEST);
        let furthest = (today - oldest).get_days().max(0);
        let beyond = (Date::MAX - today).get_days() + 1;
        // From `few` days ago on there are fewer than are wanted, and from
        // `enough` days ago on there are as many.
        let (mut few, mut enough, mut latest) = (-beyond, 0, Vec::new());
        loop {
            let found = find(day(enough), None, bearable + 1)?;
            if (most..=bearable).contains(&found.len()) {
                return self.in_order(found, most);
            }
            if found.len() > bearable {
                break;
            }
            (few, latest) = (enough, found);
            if enough == furthest {
                // The others have no day, and no day finds them.
                let known: BTreeSet<String> = latest.iter().map(reference).collect();
                let all = find(asks.from, None, most + known.len())?.into_iter();
                let undated = all.filter(|one| !known.contains(&reference(one)));
                latest.extend(undated.take(most - known.len()));
                return self.in_order(latest, most);
            }
            enough = (enough * 4).max(7).min(furthest);
        }
        while enough - few > 1 {
            // Hardly anything has a day that is yet to come.
            let between = match few < -1 && enough == 0 {
                true => -1,
                false => few + (enough - few) / 2,
            };
            let found = find(day(between), None, bearable + 1)?;
            if (most..=bearable).contains(&found.len()) {
                return self.in_order(found, most);
            }
            match found.len() > bearable {
                true => enough = between,
                false => (few, latest) = (between, found),
            }
        }
        // More are of one day than are wanted, and any of them will do.
        let wanted = most - latest.len();
        latest.extend(find(day(enough), day(enough), wanted)?);
        self.in_order(latest, most)
    }

    /// Reads them, and gives the latest first and those of one day by name.
    fn in_order(&self, found: Vec<Value>, most: usize) -> Result<Vec<Document>> {
        let mut all = self.read(found)?;
        let day = |one: &Document| one.read["classification"]["date"]["value"].to_string();
        let name = |one: &Document| one.read["title"].as_str().map(str::to_owned);
        // The last is null, which comes after every day in quotes.
        all.sort_by_cached_key(|one| {
            let day = day(one);
            (day == "null", std::cmp::Reverse(day), name(one))
        });
        all.truncate(most);
        Ok(all)
    }

    /// One that went since it was found is left out.
    fn read(&self, found: Vec<Value>) -> Result<Vec<Document>> {
        let requests = found.iter();
        let requests = requests.map(|one| json!({ "reference": one["reference"] }));
        let read = self.each("read", &requests.collect::<Vec<_>>())?;
        let all = found.into_iter().zip(read);
        let all = all.map(|(found, read)| Document { found, read });
        Ok(all.filter(|one| one.read.get("error").is_none()).collect())
    }

    /// One document, with what it is connected to. `gone` says why there is
    /// none under the reference.
    pub fn one(&self, reference: &str) -> Result<Value> {
        let request = [json!({ "reference": reference })];
        let read = self.each("read", &request)?.pop().unwrap_or_default();
        if let Some(code) = read["error"]["code"].as_str() {
            return match code {
                "unknown_reference" | "trashed" | "removed" => Ok(json!({ "gone": code })),
                code => Err(refused("read", code)),
            };
        }
        let alike = json!({ "reference": reference, "limit": ALIKE });
        // What it is connected to is no reason to withhold the document.
        let of = |operation: &str, request: Value| {
            let answer = self.one_answer(operation, request);
            answer.unwrap_or_default()
        };
        let (mut related, mut similar) = std::thread::scope(|scope| {
            let similar = scope.spawn(|| of("similar", alike));
            let [request] = request;
            (of("related", request), similar.join().unwrap_or_default())
        });
        let text = read["text"].as_str().unwrap_or_default();
        let (front, text) = without_front(text);
        let before = read["replaced"].as_str().map(|text| without_front(text).1);
        let changed = read["path"].as_str().and_then(changed_at);
        let mut told = listed(&json!({}), &read);
        told["changed"] = json!(changed);
        told["text"] = text.into();
        told["html"] = json!(markdown::html(text));
        told["before"] = json!(before);
        told["front"] = json!(front);
        told["date_from"] = read["classification"]["date"]["source"].clone();
        told["unresolved"] = list(&mut related, "unresolved").into();
        for name in ["links", "backlinks", "confirmed", "suggested"] {
            told[name] = list(&mut related, name).iter().map(placed).collect();
        }
        let shared = list(&mut related, "shared").into_iter().take(SHARED);
        let shared = shared.map(|one| {
            let by = ["topics", "tags"].map(|name| strings(&one[name]));
            let mut told = placed(&one);
            told["by"] = by.concat().into();
            told
        });
        told["shared"] = shared.collect();
        let similar = list(&mut similar, "results").into_iter();
        let similar = similar.filter(|one| one["rejected"] != true).map(|one| {
            let mut told = placed(&one);
            told["passage"] = one["passages"][0].clone();
            told
        });
        told["similar"] = similar.collect();
        Ok(told)
    }

    fn one_answer(&self, operation: &str, request: Value) -> Result<Value> {
        let answer = self.each(operation, &[request])?.pop().unwrap_or_default();
        match answer["error"]["code"].as_str() {
            Some(code) => Err(refused(operation, code)),
            None => Ok(answer),
        }
    }

    /// An answer to each of the requests, in their order.
    fn each(&self, operation: &str, requests: &[Value]) -> Result<Vec<Value>> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }
        let answers = (self.ask)(operation, requests)?;
        match answers.len() == requests.len() {
            true => Ok(answers),
            false => Err(failed(operation, "no answer")),
        }
    }
}

fn run(program: &Path, root: &Path, operation: &str, requests: &[Value]) -> Result<Vec<Value>> {
    let lines: Vec<String> = requests.iter().map(Value::to_string).collect();
    let child = Command::new(program)
        .arg(operation)
        .env("AKASHA_DIR", root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed(operation, "not installed"))?;
    // A request that failed has its answer among the others.
    let answered = answer(child, &lines.join("\n"), PATIENCE);
    let (_, out) = answered.ok_or_else(|| failed(operation, "no answer"))?;
    let answers = serde_json::Deserializer::from_slice(&out).into_iter();
    let answers: serde_json::Result<Vec<Value>> = answers.collect();
    answers.map_err(|_| failed(operation, "unexpected answer"))
}

/// What is no code could carry what the person wrote.
fn refused(operation: &str, code: &str) -> Error {
    failed(operation, if plain(code) { code } else { "failed" })
}

fn failed(operation: &str, code: &str) -> Error {
    Error::Component {
        command: format!("{PROGRAM} {operation}"),
        code: code.into(),
    }
}

fn filters(asks: &Asks, from: Option<Date>, to: Option<Date>) -> Value {
    let day = |day: Option<Date>| day.map(|day| Value::from(day.to_string()));
    let word = |word: Option<&str>| word.map(Value::from);
    let all = [
        ("date_from", day(from)),
        ("date_to", day(to)),
        ("topic", word(asks.topic)),
        ("kind", word(asks.kind)),
        ("tag", word(asks.tag)),
    ];
    let set = all.into_iter();
    let set = set.filter_map(|(name, value)| Some((name.to_owned(), value?)));
    Value::Object(set.collect::<Map<_, _>>())
}

fn list(answer: &mut Value, name: &str) -> Vec<Value> {
    match answer.get_mut(name).map(Value::take) {
        Some(Value::Array(all)) => all,
        _ => Vec::new(),
    }
}

fn names(all: &Value, field: &str) -> Vec<Value> {
    let all = all.as_array().into_iter().flatten();
    all.map(|one| one[field].clone()).collect()
}

fn strings(all: &Value) -> Vec<Value> {
    all.as_array().cloned().unwrap_or_default()
}

fn reference(one: &Value) -> String {
    one["reference"].as_str().unwrap_or_default().to_owned()
}

fn placed(one: &Value) -> Value {
    json!({
        "reference": one["reference"],
        "title": one["title"],
        "path": one["relative_path"],
    })
}

/// A document in a list: where it was found, and what it was read to be.
fn listed(found: &Value, read: &Value) -> Value {
    let classes = &read["classification"];
    let mut told = placed(read);
    told["date"] = classes["date"]["value"].clone();
    told["kind"] = classes["kind"]["value"].clone();
    told["topics"] = names(&classes["topics"], "value").into();
    told["tags"] = names(&classes["tags"], "value").into();
    told["passages"] = strings(&found["passages"]).into();
    told["match"] = match_of(&found["reasons"]).into();
    told
}

/// What a document was found by. A document that holds all the words says more
/// than one that is only close in meaning.
fn match_of(reasons: &Value) -> Option<&'static str> {
    let reasons = reasons.as_array()?;
    let text = reasons.iter().find(|one| one["source"] == "text");
    let means = reasons.iter().any(|one| one["source"] == "semantic");
    match text.and_then(|one| one["match"].as_str()) {
        Some("phrase" | "words") => Some("words"),
        _ if means => Some("meaning"),
        Some(_) => Some("some_words"),
        None => None,
    }
}

/// What stands before the text for programs, and the text.
fn without_front(text: &str) -> (Option<&str>, &str) {
    let apart = text.strip_prefix("---\n").and_then(|rest| {
        let end = match rest.starts_with("---\n") {
            true => 0,
            false => rest.find("\n---\n")? + 1,
        };
        Some((&rest[..end], &rest[end + "---\n".len()..]))
    });
    match apart {
        Some((front, text)) => (Some(front.trim_end()), text.trim_start_matches('\n')),
        None => (None, text),
    }
}

fn changed_at(path: &str) -> Option<Timestamp> {
    let changed = std::fs::metadata(path).ok()?.modified();
    Timestamp::try_from(changed.ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    const TODAY: Date = jiff::civil::date(2027, 1, 2);

    /// An Archive of documents that only have a name and a day, and what each
    /// operation was asked.
    struct Pretend {
        library: Library,
        asked: Arc<Mutex<Vec<(String, usize)>>>,
    }

    impl Pretend {
        fn of(documents: Vec<(String, Option<Date>)>) -> Self {
            let asked = Arc::<Mutex<Vec<_>>>::default();
            let noted = asked.clone();
            let ask = move |operation: &str, requests: &[Value]| {
                let mut noted = noted.lock().unwrap();
                noted.push((operation.to_owned(), requests.len()));
                let answer = |request: &Value| match operation {
                    "search" => found(&documents, request),
                    "read" => read(&documents, request),
                    _ => json!({ "topics": [{ "name": "pottery" }], "tags": [] }),
                };
                Ok(requests.iter().map(answer).collect())
            };
            let library = Library { ask: Box::new(ask) };
            Self { library, asked }
        }

        fn names(&self, asks: &Asks) -> (Vec<String>, bool) {
            let told = self.library.list(asks, TODAY).unwrap();
            let all = told["documents"].as_array().unwrap().iter();
            let name = |one: &Value| one["title"].as_str().unwrap().to_owned();
            (all.map(name).collect(), told["more"] == true)
        }

        fn were_read(&self) -> usize {
            let asked = self.asked.lock().unwrap();
            let reads = asked.iter().filter(|(operation, _)| operation == "read");
            reads.map(|(_, many)| many).sum()
        }
    }

    fn found(documents: &[(String, Option<Date>)], request: &Value) -> Value {
        let day = |name: &str| {
            let day = request["filters"][name].as_str();
            day.map(|day| day.parse::<Date>().unwrap())
        };
        let (from, to) = (day("date_from"), day("date_to"));
        let fits = |one: &&(String, Option<Date>)| {
            from.is_none_or(|from| one.1.is_some_and(|day| day >= from))
                && to.is_none_or(|to| one.1.is_some_and(|day| day <= to))
        };
        let limit = usize::try_from(request["limit"].as_u64().unwrap()).unwrap();
        let all = documents.iter().filter(fits).take(limit);
        let all = all.map(|(name, _)| json!({ "reference": name, "passages": [], "reasons": [] }));
        json!({ "results": all.collect::<Vec<_>>(), "sources": {} })
    }

    fn read(documents: &[(String, Option<Date>)], request: &Value) -> Value {
        let named = |one: &&(String, Option<Date>)| request["reference"] == one.0;
        match documents.iter().find(named) {
            Some((name, day)) => json!({
                "reference": name,
                "title": name,
                "relative_path": format!("{name}.md"),
                "classification": { "date": { "value": day } },
            }),
            None => json!({ "error": { "code": "unknown_reference" } }),
        }
    }

    /// As many documents, each so many days older than the one before, in an
    /// order that says nothing of it.
    fn every(days: i32, many: i32) -> Vec<(String, Option<Date>)> {
        let of = |n: i32| {
            let day = TODAY.saturating_sub((n * days).days());
            (format!("{n:04}"), Some(day))
        };
        (0..many).map(|n| of((n * 7) % many)).collect()
    }

    fn numbered(range: std::ops::Range<i32>) -> Vec<String> {
        range.map(|n| format!("{n:04}")).collect()
    }

    fn asks(limit: usize) -> Asks<'static> {
        Asks {
            limit,
            ..Asks::default()
        }
    }

    #[test]
    fn the_latest_come_first_and_few_others_are_read() {
        for days in [1, 3, 40] {
            let archive = Pretend::of(every(days, 1_000));
            assert_eq!(archive.names(&asks(20)), (numbered(0..20), true));
            assert!(archive.were_read() < 30, "{}", archive.were_read());
        }
        let few = Pretend::of(every(3, 9));
        assert_eq!(few.names(&asks(20)), (numbered(0..9), false));
    }

    #[test]
    fn those_without_a_day_come_last() {
        let mut all: Vec<_> = (0..50).map(|n| (format!("undated {n:02}"), None)).collect();
        all.extend(every(3, 5));
        let archive = Pretend::of(all);
        let (names, more) = archive.names(&asks(8));
        assert_eq!(names[..5], numbered(0..5));
        assert!(names[5..].iter().all(|name| name.starts_with("undated")));
        assert_eq!((names.len(), more), (8, true));
        let (names, more) = archive.names(&asks(100));
        assert_eq!(names[..5], numbered(0..5));
        assert_eq!((names.len(), more), (55, false));
    }

    #[test]
    fn a_day_with_more_than_fit_does_not_hide_later_ones() {
        let mut all: Vec<_> = (0..300)
            .map(|n| {
                (
                    format!("moved {n:03}"),
                    Some(TODAY.saturating_sub(30.days())),
                )
            })
            .collect();
        all.extend(every(3, 5));
        let archive = Pretend::of(all);
        let (names, more) = archive.names(&asks(20));
        assert_eq!(names[..5], numbered(0..5));
        assert_eq!((names.len(), more), (20, true));
        assert!(archive.were_read() < 30, "{}", archive.were_read());
        // Nor does one that is yet to come.
        let coming = TODAY.saturating_add(40.days());
        let archive = Pretend::of(
            (0..300)
                .map(|n| (format!("{n:03}"), Some(coming)))
                .collect(),
        );
        assert_eq!(archive.names(&asks(20)).0.len(), 20);
    }

    #[test]
    fn what_is_yet_to_come_is_not_hidden_by_the_many_of_today() {
        let mut all: Vec<_> = (0..64).map(|n| (format!("{n:02}"), Some(TODAY))).collect();
        all.push(("tomorrow".into(), Some(TODAY.saturating_add(1.day()))));
        all.push(("in a year".into(), Some(TODAY.saturating_add(365.days()))));
        let archive = Pretend::of(all);
        let (names, more) = archive.names(&asks(20));
        assert_eq!(names[..2], ["in a year", "tomorrow"]);
        assert_eq!((names.len(), more), (20, true));
    }

    #[test]
    fn a_day_that_was_mistyped_as_far_off_hides_nothing() {
        let far = jiff::civil::date(9999, 12, 31);
        for day in [jiff::civil::date(3000, 1, 1), far] {
            let all = (0..70).map(|n| (format!("{n:02}"), Some(day)));
            let archive = Pretend::of(all.collect());
            let (names, more) = archive.names(&asks(50));
            assert_eq!((names.len(), more), (50, true), "{day}");
        }
    }

    #[test]
    fn a_document_of_long_ago_comes_before_those_without_a_day() {
        let mut all: Vec<_> = (0..40).map(|n| (format!("undated {n}"), None)).collect();
        all.push(("chronicle".into(), Some(jiff::civil::date(1, 1, 1))));
        let (names, _) = Pretend::of(all).names(&asks(20));
        assert_eq!((names.len(), names[0].as_str()), (20, "chronicle"));
    }

    #[test]
    fn those_of_one_day_stand_in_the_order_of_their_titles() {
        let titles = ["b", "aAb", "a\"b"].map(|title| (title.to_owned(), Some(TODAY)));
        let (names, _) = Pretend::of(titles.into()).names(&asks(20));
        assert_eq!(names, ["a\"b", "aAb", "b"]);
    }

    #[test]
    fn a_list_that_can_grow_no_longer_says_so() {
        let archive = Pretend::of(every(1, 600));
        let told = |limit| archive.library.list(&asks(limit), TODAY).unwrap();
        let (short, full) = (told(450), told(550));
        assert_eq!(
            (&short["more"], &short["cut"]),
            (&json!(true), &json!(false))
        );
        assert_eq!((&full["more"], &full["cut"]), (&json!(false), &json!(true)));
        assert_eq!(full["documents"].as_array().unwrap().len(), 500);
    }

    #[test]
    fn a_list_goes_back_no_further_than_asked() {
        let archive = Pretend::of(every(3, 1_000));
        let asks = Asks {
            from: Some(TODAY.saturating_sub(30.days())),
            ..asks(20)
        };
        assert_eq!(archive.names(&asks), (numbered(0..11), false));
    }

    #[test]
    fn a_document_that_holds_the_words_is_told_from_one_that_is_close() {
        let text = |how: &str| json!({ "source": "text", "match": how });
        let means = json!({ "source": "semantic" });
        assert_eq!(match_of(&json!([text("phrase")])), Some("words"));
        assert_eq!(match_of(&json!([means, text("words")])), Some("words"));
        assert_eq!(
            match_of(&json!([text("some_words"), means])),
            Some("meaning")
        );
        assert_eq!(match_of(&json!([text("some_words")])), Some("some_words"));
        assert_eq!(match_of(&json!([])), None);
    }

    #[test]
    fn what_stands_before_the_text_is_told_apart() {
        let text = "---\nkind: report\n---\n# Kiln\n\n---\n\nEnd\n";
        let expected = (Some("kind: report"), "# Kiln\n\n---\n\nEnd\n");
        assert_eq!(without_front(text), expected);
        for text in ["# Kiln\n", "---\nnever closed\n", ""] {
            assert_eq!(without_front(text), (None, text));
        }
        assert_eq!(without_front("---\n---\nKiln"), (Some(""), "Kiln"));
    }
}
