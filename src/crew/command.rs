use super::{Crew, Errand, Order, Wish};
use crate::error::{Error, Result};
use crate::journal::{Journal, Kind};
use crate::places::{Places, write_anew};
use crate::tasks::{Moment, Tasks};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const HELP: &str = "\
Hand work to the crew, which are agents of the person's own.

usage: akasha errand <operation>

  list            the latest errands and where they stand
  show ERRAND     one errand with the last words of who carried it out
  add -           in a run, hand out the work described on stdin as
                  {\"task\":12,\"folder\":\"~/studio\",\"text\":\"…\",
                  \"about\":\"…\"}, where about tells the person what it is
                  for; with \"continues\":ERRAND it goes on with that one's
                  conversation
  stop ERRAND     end it

Whatever a run writes takes effect once the run ended.";

/// Where a run finds the errands and leaves what it wants done.
pub const DESK: &str = "AKASHA_ERRANDS";

/// The copy of the errands a run can read, and what it leaves for Akasha.
const COPY: &str = "errands.json";
const ORDERS: &str = "errands.jsonl";

const LATEST: u32 = 50;
/// How much of an errand a list shows.
const EXCERPT: usize = 200;

pub(crate) fn orders(desk: &Path) -> PathBuf {
    desk.join(ORDERS)
}

/// Puts the copy where the run can read it, since the errands themselves
/// stay closed to it. Those of the run's task are all in it.
pub(crate) fn lay_out(
    places: &Places,
    there_is_one: bool,
    task: Option<i64>,
    desk: &Path,
) -> Result<()> {
    let crew = Crew::open(places)?;
    let mut errands = crew.latest(LATEST)?;
    for errand in task
        .map(|task| crew.of_task(task))
        .transpose()?
        .into_iter()
        .flatten()
    {
        if errands.iter().all(|known| known.id != errand.id) {
            errands.push(errand);
        }
    }
    let mut copy = shown(places, &errands)?;
    copy["crew"] = there_is_one.into();
    write_anew(&desk.join(COPY), &copy.to_string())
}

/// The errands, each with what its crew said last.
fn shown(places: &Places, errands: &[Errand]) -> Result<Value> {
    let journal = Journal::open(places)?;
    let errands = errands.iter().map(|errand| with_result(&journal, errand));
    Ok(json!({ "errands": errands.collect::<Result<Vec<_>>>()? }))
}

fn with_result(journal: &Journal, errand: &Errand) -> Result<Value> {
    let mut shown = serde_json::to_value(errand).expect("plain data");
    if !errand.state.is_open()
        && let Some(run) = errand.run
    {
        let entries = journal.of_run(run, 1)?;
        let said = entries.iter().rfind(|entry| entry.kind == Kind::Message);
        shown["result"] = said.map_or(Value::Null, |entry| entry.body["text"].clone());
    }
    Ok(shown)
}

pub fn command(places: &Places, args: &[&str]) -> Result<Value> {
    let desk = std::env::var_os(DESK).map(PathBuf::from);
    let number = |text: &str| {
        let number = text.parse::<i64>();
        number.map_err(|_| Error::Malformed("an errand has a number".into()))
    };
    match args {
        [] | ["list"] => {
            let mut all = match &desk {
                Some(desk) => copy(desk)?,
                None => shown(places, &Crew::open(places)?.latest(LATEST)?)?,
            };
            for errand in all["errands"].as_array_mut().into_iter().flatten() {
                shorten(errand);
            }
            Ok(all)
        }
        ["show", id] => {
            let id = number(id)?;
            let all = match &desk {
                Some(desk) => copy(desk)?,
                None => shown(places, Crew::open(places)?.errand(id)?.as_slice())?,
            };
            let mut all = all["errands"].as_array().into_iter().flatten();
            let errand = all.find(|errand| errand["errand"] == id);
            Ok(json!({ "errand": errand.ok_or(Error::Unknown("errand"))? }))
        }
        ["stop", id] => {
            let id = number(id)?;
            match desk {
                Some(desk) => leave(&desk, &Order::Stop(id)),
                None => match Crew::open(places)?.stop(id, jiff::Timestamp::now())? {
                    true => Ok(json!({ "stopped": id })),
                    false => Err(Error::Unknown("errand under way")),
                },
            }
        }
        ["add", "-"] => {
            let desk = desk.ok_or_else(|| {
                Error::Malformed("only a run of the secretary hands out errands".into())
            })?;
            let mut text = Vec::new();
            std::io::stdin().lock().read_to_end(&mut text)?;
            add(places, &desk, &text)
        }
        _ => Err(Error::Malformed("see akasha errand --help".into())),
    }
}

fn add(places: &Places, desk: &Path, text: &[u8]) -> Result<Value> {
    let wish: Wish = serde_json::from_slice(text).map_err(|_| {
        Error::Malformed(
            "stdin must hold an object with task and text, and may have folder, about and continues"
                .into(),
        )
    })?;
    wish.check()?;
    let all = copy(desk)?;
    if all["crew"] != true {
        return Err(Error::configuration(
            "there is no crew; the person names one as models.crew in config.toml",
        ));
    }
    let known = |id: i64| {
        let mut all = all["errands"].as_array().into_iter().flatten();
        all.any(|errand| errand["errand"] == id)
    };
    if wish.continues.is_some_and(|id| !known(id)) {
        return Err(Error::Unknown("errand to continue"));
    }
    if is_over(places, wish.task)? {
        return Err(Error::Unknown("open task"));
    }
    leave(desk, &Order::Add(wish))
}

/// Whether nothing is to be done for the task any more.
pub(crate) fn is_over(places: &Places, task: i64) -> Result<bool> {
    let mut tasks = Tasks::open(&places.tasks())?;
    let request = [("task".to_owned(), json!(task.to_string()))];
    match tasks.handle("show", request.into_iter().collect(), Moment::current) {
        Ok(shown) => Ok(matches!(
            shown["task"]["state"].as_str(),
            Some("done" | "dropped")
        )),
        Err(crate::tasks::TaskError::UnknownTask) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn copy(desk: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&std::fs::read(desk.join(COPY))?)?)
}

fn leave(desk: &Path, order: &Order) -> Result<Value> {
    let line = serde_json::to_string(order).expect("plain data") + "\n";
    let mut options = std::fs::OpenOptions::new();
    let mut file = options.append(true).create(true).open(orders(desk))?;
    file.write_all(line.as_bytes())?;
    Ok(json!({ "noted": "It takes effect once this run ended" }))
}

fn shorten(errand: &mut Value) {
    errand.as_object_mut().map(|errand| errand.remove("result"));
    let Some(text) = errand["text"].as_str() else {
        return;
    };
    if let Some((cut, _)) = text.char_indices().nth(EXCERPT) {
        errand["text"] = format!("{}…", &text[..cut]).into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crew::{Stage, read_orders};
    use crate::records::{Ended, Outcome};
    use jiff::Timestamp;

    fn places() -> (tempfile::TempDir, Places) {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path().join("data")).unwrap();
        let mut tasks = Tasks::open(&places.tasks()).unwrap();
        for title in ["Check the proofs", "Order paper"] {
            let add = json!({ "title": title, "why": "x", "next": "y" });
            let Value::Object(add) = add else {
                unreachable!()
            };
            tasks.handle("add", add, Moment::current).unwrap();
        }
        let drop = [("task".to_owned(), json!("2@1"))];
        let drop = drop.into_iter().collect();
        tasks.handle("drop", drop, Moment::current).unwrap();
        (dir, places)
    }

    #[test]
    fn an_errand_is_left_for_an_open_task_alone() {
        let (dir, places) = places();
        let add = |text: &str| add(&places, dir.path(), text.as_bytes());
        lay_out(&places, false, None, dir.path()).unwrap();
        let good = r#"{"task":1,"text":"Look for torn pages"}"#;
        assert!(matches!(add(good), Err(Error::Configuration(_))));
        lay_out(&places, true, None, dir.path()).unwrap();
        for wrong in [
            r#"{"task":2,"text":"a"}"#,
            r#"{"task":9,"text":"a"}"#,
            r#"{"task":1,"text":" "}"#,
            r#"{"task":1}"#,
            r#"{"task":1,"text":"a","folder":"studio"}"#,
            r#"{"task":1,"text":"a","others":false}"#,
            r#"{"task":1,"text":"a","continues":7}"#,
        ] {
            assert!(add(wrong).is_err(), "{wrong}");
        }
        add(good).unwrap();
        let orders = read_orders(&orders(dir.path()));
        let [Order::Add(wish)] = &orders[..] else {
            panic!("{orders:?}");
        };
        assert_eq!((wish.task, wish.folder.as_str()), (1, "~"));
    }

    #[test]
    fn what_the_crew_said_last_is_its_result() {
        let (dir, places) = places();
        let crew = Crew::open(&places).unwrap();
        let order = format!(r#"{{"add":{{"task":1,"text":"{}"}}}}"#, "a".repeat(300));
        let order = serde_json::from_str(&order).unwrap();
        crew.take(3, false, &[order], Timestamp::UNIX_EPOCH)
            .unwrap();
        crew.begin(1, 5, Timestamp::UNIX_EPOCH).unwrap();
        let journal = Journal::open(&places).unwrap();
        for text in ["I look", "Two are torn"] {
            journal
                .add(5, Kind::Message, &json!({ "text": text }))
                .unwrap();
        }
        let show = || {
            lay_out(&places, true, None, dir.path()).unwrap();
            copy(dir.path()).unwrap()["errands"][0].take()
        };
        assert_eq!(show()["result"], Value::Null, "it goes on");
        let ended = Ended::with(Outcome::Finished);
        crew.end(1, 5, &ended, Timestamp::UNIX_EPOCH).unwrap();
        let mut shown = show();
        assert_eq!(shown["result"], "Two are torn");
        assert_eq!(shown["state"], json!(Stage::Ended));
        assert_eq!(shown["outcome"], "finished");
        shorten(&mut shown);
        assert!(shown.get("result").is_none());
        assert_eq!(shown["text"].as_str().unwrap().chars().count(), 201);
    }

    #[test]
    fn an_errand_is_found_however_many_came_after_it() {
        let (dir, places) = places();
        let crew = Crew::open(&places).unwrap();
        let wish = |task: i64, n: u32| {
            let order = json!({ "add": { "task": task, "text": n.to_string() } });
            serde_json::from_value(order).unwrap()
        };
        let orders: Vec<Order> = (0..=LATEST)
            .map(|n| wish(i64::from(n > 0) + 1, n))
            .collect();
        let now = Timestamp::UNIX_EPOCH;
        crew.take(3, false, &orders, now).unwrap();
        let known = |task| {
            lay_out(&places, true, task, dir.path()).unwrap();
            let copy = copy(dir.path()).unwrap();
            let all = copy["errands"].as_array().unwrap().iter();
            all.filter(|errand| errand["errand"] == 1).count()
        };
        assert_eq!((known(None), known(Some(1)), known(Some(2))), (0, 1, 0));
        let shown = command(&places, &["show", "1"]).unwrap();
        assert_eq!(shown["errand"]["text"], "0");
    }
}
