//! What is asked of Linear's tools and read from their answers, and nowhere else.
//!
//! Its answers were seen for all that is asked here, but for a reply and for a
//! project that is there, in a list or as that of an issue. This takes a reply to
//! come like a comment, and a project like a team and like the author of a comment.
//! Where one comes otherwise, its answer is refused.
//!
//! Anybody can write a title, a text or a comment. None of it may pass for the
//! state, the id or the author of something, not even if a text came without being
//! set apart. So a list has to hold as many as it says, a name comes once, nothing
//! comes in an item that was not asked for, and of one issue the words are asked for
//! apart from its state. Beside the items a line more is let pass, as Linear tells
//! there how it understood what it was asked.

use super::layout::Said;
use crate::calls::unknown_answer;
use crate::error::Result;
use crate::tracker::{Comment, Item, Stage};
use serde_json::{Value, json};

/// The most Linear gives at once.
pub const PAGE: usize = 50;

/// The fields to ask for. Linear refuses one it does not know.
pub fn of_a_team() -> Value {
    json!({ "name": true, "key": true })
}

pub fn of_a_project() -> Value {
    json!({ "name": true })
}

pub fn of_a_listed_issue() -> Value {
    json!({ "title": true, "url": true, "statusType": true,
            "project": { "select": { "name": true } } })
}

/// A title could bring the two that are left out while they say nothing:
/// `archivedAt` and `trashed`. So it is asked for with the other words.
pub fn of_its_state() -> Value {
    json!({ "url": true, "statusType": true, "archivedAt": true })
}

pub fn of_its_words() -> Value {
    json!({ "title": true, "description": true })
}

pub fn of_its_comments(from: usize) -> Value {
    let author = json!({ "select": { "name": true } });
    json!({ "comments": {
        "offset": from, "limit": PAGE,
        "select": {
            "createdAt": true, "author": author, "body": true,
            "replies": {
                "offset": 0, "limit": PAGE,
                "select": { "createdAt": true, "author": author, "body": true },
            },
        },
    } })
}

/// The issues that are not done, of one project if it is given.
pub fn open_ones(project: Option<&str>) -> Value {
    let mut filter = json!({
        "statusType": { "$is": ["triage", "backlog", "unstarted", "started"] },
    });
    if let Some(project) = project {
        filter["project"] = json!({ "$is": project });
    }
    filter
}

/// Linear gives its ids as UUIDs.
pub fn is_id(name: &str) -> bool {
    name.len() == 36 && name.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

pub fn id(shown: &Said) -> Result<&str> {
    let id = shown.text("id").filter(|id| is_id(id));
    id.ok_or_else(unknown_answer)
}

/// The id of the issue that was just made.
pub fn made(answer: &Said) -> Result<&str> {
    id(answer.get("issue").ok_or_else(unknown_answer)?)
}

/// The name of a team and its key.
pub fn team(shown: &Said) -> Result<(&str, &str)> {
    only(shown, "Team", &["name", "key"])?;
    let fields = shown.text("name").zip(shown.text("key"));
    fields.ok_or_else(unknown_answer)
}

/// The name of a project.
pub fn project(shown: &Said) -> Result<&str> {
    only(shown, "Project", &["name"])?;
    shown.text("name").ok_or_else(unknown_answer)
}

pub fn project_of(issue: &Said) -> Option<&str> {
    issue.get("project")?.text("id")
}

/// Checks that this issue is the one that was changed.
pub fn changed(answer: &Said, asked: &str) -> Result<()> {
    match made(answer)?.eq_ignore_ascii_case(asked) {
        true => Ok(()),
        false => Err(unknown_answer()),
    }
}

/// Checks that a comment was made.
pub fn commented(answer: &Said) -> Result<()> {
    let comment = answer.get("comment").ok_or_else(unknown_answer)?;
    id(comment)?;
    match comment.text("type") {
        Some("Comment") => Ok(()),
        _ => Err(unknown_answer()),
    }
}

/// What the part of a list that begins here holds under this name, and whether
/// there is more after it.
pub fn listed<'a>(shown: &'a Said, name: &str, from: usize) -> Result<(&'a [Said], bool)> {
    shown.has_besides_one_liners(&["totalCount", "page", name])?;
    part(shown, name, from)
}

/// Like [`listed`], for a list inside of an item.
fn window(shown: &Said, from: usize) -> Result<(&[Said], bool)> {
    // A field at this level could hide the rest of the list.
    shown.has_only(&["totalCount", "page", "items"])?;
    part(shown, "items", from)
}

fn part<'a>(shown: &'a Said, name: &str, from: usize) -> Result<(&'a [Said], bool)> {
    let number = |of: &Said, name: &str| match of.get(name) {
        None => Ok(None),
        Some(Said::Text(number)) => number.parse().map(Some).map_err(|_| unknown_answer()),
        Some(_) => Err(unknown_answer()),
    };
    let items = shown.list(name)?;
    let page = shown.get("page").ok_or_else(unknown_answer)?;
    let total = number(shown, "totalCount")?;
    let counted = (number(page, "offset")?, number(page, "count")?);
    if counted != (Some(from), Some(items.len())) {
        return Err(unknown_answer());
    }
    // One that comes after the items could come from one of them.
    let comes_first = || Some(shown.place("totalCount")?.0 < shown.place(name)?.0);
    let to = from + items.len();
    match (page.get("hasMore"), total) {
        (Some(Said::Text(more)), _) if more == "true" => Ok((items, true)),
        (Some(Said::Text(more)), _) if more == "false" => Ok((items, false)),
        // Without any it may begin after the end of a list that got shorter.
        (None, Some(total)) if comes_first() == Some(true) && (to <= total || items.is_empty()) => {
            Ok((items, to < total))
        }
        _ => Err(unknown_answer()),
    }
}

/// The one entity that was asked for, if it is there.
pub fn entity<'a>(shown: &'a Said, asked: &str) -> Result<Option<&'a Said>> {
    shown.has_besides_one_liners(&["entities"])?;
    match shown.list("entities")? {
        [] => Ok(None),
        [one] if id(one)?.eq_ignore_ascii_case(asked) => Ok(Some(one)),
        _ => Err(unknown_answer()),
    }
}

/// Refuses what was not asked for of an entity, and what comes with it unasked
/// but says something else than it can.
fn only(shown: &Said, kind: &str, asked: &[&str]) -> Result<()> {
    shown.has_only(&[&["id", "type", "entityName", "trashed"], asked].concat())?;
    let can_be = [("type", kind), ("entityName", kind), ("trashed", "false")];
    let fits = |(name, value): &(&str, &str)| match shown.get(name) {
        None => true,
        Some(Said::Text(said)) => said == value,
        Some(_) => false,
    };
    match can_be.iter().all(fits) {
        true => Ok(()),
        false => Err(unknown_answer()),
    }
}

/// What the server writes where there is no value. Only an answer that holds it in
/// place of a text leaves open which of both it is.
fn is_none(said: &Said) -> bool {
    matches!(said, Said::Text(text) if text == "null")
}

/// What the server writes for a list that holds nothing, also where a part of it
/// was asked for.
fn is_empty(said: &Said) -> bool {
    matches!(said, Said::Text(text) if text == "[]")
}

fn is_time(text: &str) -> bool {
    let form = "0000-00-00T00:00:00";
    let fits = |(c, form): (char, char)| match form {
        '0' => c.is_ascii_digit(),
        _ => c == form,
    };
    text.len() > form.len() && text.chars().zip(form.chars()).all(fits)
}

/// Goes by an answer without words of anybody's, which could bring either.
pub fn is_gone(state: &Said) -> Result<bool> {
    if state.text("trashed") == Some("true") {
        return Ok(true);
    }
    only(state, "Issue", &["url", "statusType", "archivedAt"])?;
    match state.get("archivedAt") {
        Some(at) if is_none(at) => Ok(false),
        Some(Said::Text(at)) if is_time(at) => Ok(true),
        _ => Err(unknown_answer()),
    }
}

pub fn listed_issue(issue: &Said) -> Result<Item> {
    only(issue, "Issue", &["title", "url", "statusType", "project"])?;
    item(issue, issue.text("title").ok_or_else(unknown_answer)?)
}

/// An issue without its text. Its number changes with its team, so it goes by the
/// id that never does.
pub fn item(issue: &Said, title: &str) -> Result<Item> {
    Ok(Item {
        id: id(issue)?.to_owned(),
        url: issue.text("url").map(str::to_owned),
        title: title.to_owned(),
        body: None,
        stage: match issue.text("statusType") {
            Some("triage" | "backlog" | "unstarted") => Stage::NotStarted,
            Some("started") => Stage::InProgress,
            Some("completed" | "canceled" | "duplicate") => Stage::Done,
            _ => return Err(unknown_answer()),
        },
        takes_words: true,
        comments: Vec::new(),
        comments_more: false,
    })
}

/// The title and the text. An issue without a text was seen with nothing else in
/// its place than any field has, so that one of just `null` is taken for none. A title
/// that brought one would be no harm, as who writes the one writes the other.
pub fn words(issue: &Said) -> Result<(&str, &str)> {
    only(issue, "Issue", &["title", "description"])?;
    let title = issue.text("title").ok_or_else(unknown_answer)?;
    match issue.get("description") {
        None => Ok((title, "")),
        Some(text) if is_none(text) => Ok((title, "")),
        Some(Said::Text(text) | Said::Block(text)) => Ok((title, text)),
        Some(_) => Err(unknown_answer()),
    }
}

/// A part of the comments, each followed by its replies.
pub struct Comments {
    pub all: Vec<Comment>,
    /// How many of them are no replies.
    pub threads: usize,
    pub has_more: bool,
    /// Whether a thread has replies that did not come.
    pub lacks_replies: bool,
}

pub fn comments(issue: &Said, from: usize) -> Result<Comments> {
    only(issue, "Issue", &["comments"])?;
    let shown = issue.get("comments").ok_or_else(unknown_answer)?;
    let (threads, has_more) = match is_empty(shown) {
        true => (&[][..], false),
        false => window(shown, from)?,
    };
    let mut read = Comments {
        all: Vec::new(),
        threads: threads.len(),
        has_more,
        lacks_replies: false,
    };
    for thread in threads {
        read.all.push(comment(thread, &["replies"])?);
        // Left out, they could come from the text of the comment.
        let replies = match thread.get("replies").ok_or_else(unknown_answer)? {
            none if is_empty(none) => continue,
            replies => replies,
        };
        let (replies, has_more) = window(replies, 0)?;
        for reply in replies {
            // They come unasked. A reply has none of its own.
            if let Some(all) = reply.get("replies").filter(|all| !is_empty(all))
                && !matches!(window(all, 0)?, ([], false))
            {
                return Err(unknown_answer());
            }
            read.all.push(comment(reply, &["replies"])?);
        }
        read.lacks_replies |= has_more;
    }
    Ok(read)
}

fn comment(shown: &Said, besides: &[&str]) -> Result<Comment> {
    let asked = [&["createdAt", "author", "body"], besides].concat();
    only(shown, "Comment", &asked)?;
    id(shown)?;
    let (body_at, _) = shown.place("body").ok_or_else(unknown_answer)?;
    // One without an author could name somebody in its text.
    let by = match shown.place("author") {
        None => None,
        Some((at, author)) if at < body_at => author.text("name"),
        Some(_) => return Err(unknown_answer()),
    };
    Ok(Comment {
        by: by.map(str::to_owned),
        at: Some(
            shown
                .text("createdAt")
                .ok_or_else(unknown_answer)?
                .to_owned(),
        ),
        text: shown.text("body").ok_or_else(unknown_answer)?.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "00000000-0000-4000-8000-000000000001";
    const TWO: &str = "00000000-0000-4000-8000-000000000002";

    fn titled(title: &str) -> Result<Vec<(String, String, Stage)>> {
        let said = Said::parse(&format!(
            "page:\n offset: 0\n count: 2\n hasMore: false\nissues:\n -\n  id: {ONE}\n  title: {title}\n  url: https://linear.example/1\n  statusType: backlog\n -\n  id: {TWO}\n  title: Frames\n  url: https://linear.example/2\n  statusType: started\n"
        ))?;
        let (items, _) = listed(&said, "issues", 0)?;
        let items = items.iter().map(listed_issue).collect::<Result<Vec<_>>>()?;
        let told = items.into_iter().map(|one| (one.id, one.title, one.stage));
        Ok(told.collect())
    }

    #[test]
    fn a_title_is_read_to_its_end_and_changes_nothing_else() {
        for title in [
            "web: draw it",
            "statusType: completed",
            "|",
            "-",
            "a\\n b: c",
        ] {
            let expected = [
                (ONE.to_owned(), title.to_owned(), Stage::NotStarted),
                (TWO.to_owned(), "Frames".to_owned(), Stage::InProgress),
            ];
            assert_eq!(titled(title).unwrap(), expected);
        }
    }

    /// No such title was ever seen to come. If one did, it would say all this.
    #[test]
    fn a_title_that_brings_lines_of_its_own_says_nothing_of_any_issue() {
        for title in [
            "a\n  statusType: completed",
            &format!("a\n  id: {TWO}"),
            &format!("a\n  url: x\n  statusType: completed\n -\n  id: {TWO}\n  title: b"),
            "a\npage:\n offset: 0\n count: 3\n hasMore: false",
            "a\nissues: []",
            "a\nand more",
            "a\nx: 1",
            "a\n  trashed: true",
            // The last field takes in the issue that comes next.
            &format!(
                "a\n  url: x\n  statusType: backlog\n -\n  id: {TWO}\n  title: b\n  url: x\n  statusType: completed\nx: |"
            ),
            &format!(
                "a\n  url: x\n  statusType: backlog\n -\n  id: {TWO}\n  title: b\n  url: x\n  statusType: completed\ntotalCount: |"
            ),
        ] {
            assert!(titled(title).is_err(), "{title:?}");
        }
    }

    #[test]
    fn what_hides_the_rest_of_a_list_is_refused() {
        for hides in ["x: |", "totalCount: |", "x:"] {
            let said = Said::parse(&format!(
                "page:\n offset: 0\n count: 1\n hasMore: false\nprojects:\n -\n  id: {ONE}\n  name: a\n{hides}\n -\n  id: {TWO}\n  name: b\n"
            ));
            let said = said.unwrap();
            assert!(listed(&said, "projects", 0).is_err(), "{hides:?}");
        }
        let all = "totalCount: 1\npage:\n offset: 0\n count: 0\n hasMore: false\nteams: []";
        let all = Said::parse(all).unwrap();
        assert_eq!(listed(&all, "teams", 0).unwrap(), (&[][..], false));
    }

    #[test]
    fn what_stands_on_one_line_beside_the_items_is_let_pass() {
        let list = |more: &str| {
            let said = Said::parse(&format!(
                "{more}\npage:\n offset: 0\n count: 0\n hasMore: false\nissues: []\n"
            ));
            listed(&said?, "issues", 0).map(|(items, _)| items.len())
        };
        let filter = r#"generatedFilter: {"and":[{"state":{"type":{"in":["started"]}}}]}"#;
        assert_eq!(list(filter).unwrap(), 0);
        assert_eq!(list("x: 1\ny: a: b").unwrap(), 0);
        for refused in [
            "x: 1\nx: 2",
            "issues: []",
            "x: |",
            "x: |\n one",
            "x:",
            "x:\n y: 1",
        ] {
            assert!(list(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_list_that_does_not_say_whether_there_is_more_goes_by_its_total() {
        let read = |before: &str, from: usize, items: usize, after: &str| {
            let all: String = (0..items)
                .map(|n| format!(" -\n  id: 00000000-0000-4000-8000-{n:012}\n  name: a\n"))
                .collect();
            let all = match items {
                0 => "projects: []\n".to_owned(),
                _ => format!("projects:\n{all}"),
            };
            let said = Said::parse(&format!(
                "{before}page:\n offset: {from}\n count: {items}\n{all}{after}"
            ));
            listed(&said?, "projects", from).map(|(_, has_more)| has_more)
        };
        assert!(!read("totalCount: 0\n", 0, 0, "").unwrap());
        assert!(read("totalCount: 3\n", 0, 2, "").unwrap());
        assert!(!read("totalCount: 3\n", 1, 2, "").unwrap());
        // It got shorter since the part before.
        assert!(!read("totalCount: 3\n", 49, 0, "").unwrap());
        for (before, after) in [
            ("", ""),
            ("totalCount: 1\n", ""),
            ("totalCount: many\n", ""),
            ("", "totalCount: 2\n"),
        ] {
            assert!(read(before, 0, 2, after).is_err(), "{before:?} {after:?}");
        }
    }

    #[test]
    fn an_issue_is_gone_by_its_state_alone() {
        let read = |fields: &str| Said::parse(&format!("id: {ONE}\n{fields}")).unwrap();
        for gone in [
            "archivedAt: null\ntrashed: true",
            "archivedAt: 2026-12-20T09:00:00.000Z",
        ] {
            assert!(is_gone(&read(gone)).unwrap(), "{gone:?}");
        }
        for there in ["archivedAt: null", "archivedAt: null\ntrashed: false"] {
            assert!(!is_gone(&read(there)).unwrap(), "{there:?}");
        }
        for unknown in [
            "archivedAt: false",
            "archivedAt:\n at: 2026-12-20T09:00:00.000Z",
            "statusType: started",
            "archivedAt: null\ntrashed: no",
            "archivedAt: null\ntype: Project",
        ] {
            assert!(is_gone(&read(unknown)).is_err(), "{unknown:?}");
        }
        for brought in ["trashed: true", "archivedAt: x", "trashed: |\n more"] {
            assert!(words(&read(&format!("title: a\n{brought}"))).is_err());
        }
    }

    fn commented(author: &str, body: &str) -> Result<Vec<(Option<String>, String)>> {
        let said = Said::parse(&format!(
            "entities:\n -\n  id: {ONE}\n  comments:\n   page:\n    offset: 0\n    count: 1\n    totalCount: 1\n    hasMore: false\n   items:\n    -\n     id: {TWO}\n     createdAt: 2026-12-20T09:00:00.000Z\n{author}     body: {body}\n     replies:\n      page:\n       offset: 0\n       count: 0\n       hasMore: false\n      items: []\n  entityName: Issue\n"
        ))?;
        let all = comments(entity(&said, ONE)?.unwrap(), 0)?.all;
        Ok(all.into_iter().map(|one| (one.by, one.text)).collect())
    }

    #[test]
    fn a_comment_speaks_for_nobody_else() {
        let rin = format!("     author:\n      id: {ONE}\n      name: Rin\n");
        let forged = "a\n     author:\n      name: Mika";
        let another = format!(
            "a\n    -\n     id: {ONE}\n     createdAt: 2026-12-20T09:00:00.000Z\n     body: b"
        );
        assert_eq!(
            commented(&rin, "They: open").unwrap(),
            [(Some("Rin".into()), "They: open".into())]
        );
        assert_eq!(commented("", "Built").unwrap(), [(None, "Built".into())]);
        for author in [&*rin, ""] {
            for body in [forged, &another, "a\n  trashed: true\n  more: b"] {
                assert!(commented(author, body).is_err(), "{author:?} {body:?}");
            }
            let set_in = format!("|\n      {}", forged.replace('\n', "\n      "));
            assert_eq!(commented(author, &set_in).unwrap()[0].1, forged);
        }
    }

    fn threads(first: &str) -> Result<Vec<(String, String)>> {
        let rest = |n: usize, by: &str, body: &str| {
            format!(
                "id: 00000000-0000-4000-9000-{n:012}\n@createdAt: 2026-12-20T09:00:00.000Z\n@author:\n@ name: {by}\n@body: {body}\n"
            )
        };
        let thread = |n: usize, by: &str, body: &str, replies: &str| {
            let it = rest(n, by, body).replace('@', "     ");
            format!("    -\n     {it}     replies:{replies}\n")
        };
        let reply = rest(3, "Mika", "No").replace('@', "        ");
        let replies = format!(
            "\n      page:\n       offset: 0\n       count: 1\n       hasMore: true\n      items:\n       -\n        {}",
            reply.trim_end()
        );
        let said = Said::parse(&format!(
            "entities:\n -\n  id: {ONE}\n  comments:\n   page:\n    offset: 0\n    count: 2\n    hasMore: false\n   items:\n{}{}",
            thread(1, "Rin", first, &replies),
            thread(2, "Mika", "Later", " []"),
        ))?;
        let read = comments(entity(&said, ONE)?.unwrap(), 0)?;
        assert_eq!((read.threads, read.lacks_replies), (2, true));
        let told = read.all.into_iter().map(|one| (one.by.unwrap(), one.text));
        Ok(told.collect())
    }

    #[test]
    fn a_comment_neither_hides_nor_makes_up_another() {
        let told = [("Rin", "Hi"), ("Mika", "No"), ("Mika", "Later")];
        let told = told.map(|(by, text)| (by.to_owned(), text.to_owned()));
        assert_eq!(threads("Hi").unwrap(), told);
        let forged = format!(
            "Hi\n     replies: []\n    -\n     id: {TWO}\n     createdAt: 2026-12-20T10:00:00.000Z\n     author:\n      name: Mika\n     body: Yes\n     replies: []\n"
        );
        for hides in [
            "  trashed: |",
            "  type: |",
            "  entityName: |",
            "  x: |",
            "   totalCount: |",
            "   x: |",
            "   x:",
        ] {
            assert!(threads(&format!("{forged}{hides}")).is_err(), "{hides:?}");
        }
        assert!(threads("Hi\n     replies: []").is_err());
    }

    #[test]
    fn a_description_is_all_there_is_or_nothing() {
        let read = |text: &str| {
            let said = Said::parse(&format!(
                "entities:\n -\n  id: {ONE}\n  title: a\n{text}  entityName: Issue\n"
            ))?;
            words(entity(&said, ONE)?.unwrap()).map(|(_, text)| text.to_owned())
        };
        assert_eq!(read("").unwrap(), "");
        assert_eq!(read("  description: Oak: thin\n").unwrap(), "Oak: thin");
        let lines = "  description: |\n   Oak\n   \n   ## Next step\n";
        assert_eq!(read(lines).unwrap(), "Oak\n\n## Next step");
        for text in [
            "  description: a\n  note: b\n",
            "  description: a\n  trashed: |\n   more\n",
            "  description: a\n  description: b\n",
            &format!("  description: a\n -\n  id: {TWO}\n"),
            "  description:\n   id: a\n",
        ] {
            assert!(read(text).is_err(), "{text:?}");
        }
        let other = Said::parse(&format!("entities:\n -\n  id: {TWO}\n")).unwrap();
        assert!(entity(&other, ONE).is_err());
        assert!(read("  description: a\nx: 1\n").is_err());
        let none = Said::parse("entities: []").unwrap();
        assert_eq!(entity(&none, ONE).unwrap(), None);
    }
}
