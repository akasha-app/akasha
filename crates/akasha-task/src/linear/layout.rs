//! The words Linear's tools answer in. They look like YAML and are none: a value
//! stands there as it is, without quotes, whatever it holds. A reader of YAML
//! would take a title with `: ` in it for something else, or fail.
//!
//! A text of several lines was seen with `|` and its lines set in deeper, where no
//! line of it can be taken for a field. Should one ever come without that, its
//! lines look like those of the answer. So whatever does not fit exactly is an
//! error, and who reads an answer has to check what was counted in it.

use crate::calls::unknown_answer;
use crate::error::Result;

/// Nothing that is asked for lies deeper.
const DEEPEST: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Text(String),
    /// A text that was set in on lines of its own, of which there can be one.
    Block(String),
    /// In the order they came, each name once.
    Fields(Vec<(String, Said)>),
    List(Vec<Said>),
}

impl Said {
    pub fn parse(answer: &str) -> Result<Self> {
        let answer = answer.strip_suffix('\n').unwrap_or(answer);
        let mut lines = Lines {
            left: answer.split('\n').collect(),
            at: 0,
        };
        let fields = lines.fields(0)?;
        match lines.next() {
            None => Ok(Self::Fields(fields)),
            Some(_) => Err(unknown_answer()),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Self> {
        self.place(name).map(|(_, said)| said)
    }

    /// The field, and how many came before it.
    pub fn place(&self, name: &str) -> Option<(usize, &Self)> {
        let Self::Fields(fields) = self else {
            return None;
        };
        let mut fields = fields.iter().enumerate();
        fields.find_map(|(at, (one, said))| (one == name).then_some((at, said)))
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            Self::Text(text) | Self::Block(text) => Some(text),
            _ => None,
        }
    }

    pub fn list(&self, name: &str) -> Result<&[Self]> {
        match self.get(name) {
            Some(Self::List(all)) => Ok(all),
            Some(Self::Text(text)) if text == "[]" => Ok(&[]),
            _ => Err(unknown_answer()),
        }
    }

    /// Refuses a field that nobody asked for, which a text could have brought.
    pub fn has_only(&self, names: &[&str]) -> Result<()> {
        match self {
            Self::Fields(fields) if fields.iter().all(|(one, _)| names.contains(&&**one)) => Ok(()),
            _ => Err(unknown_answer()),
        }
    }

    /// Like [`Self::has_only`], but lets pass what stands on one line. Only for the
    /// fields of the whole answer: a line that a text brings there is followed by what
    /// Linear says after that text, which then no longer fits. What takes in the
    /// lines after it could hide them.
    pub fn has_besides_one_liners(&self, names: &[&str]) -> Result<()> {
        let is_one_line =
            |said: &Self| matches!(said, Self::Text(text) if !text.is_empty() && text != "|");
        match self {
            Self::Fields(fields)
                if fields
                    .iter()
                    .all(|(one, said)| names.contains(&&**one) || is_one_line(said)) =>
            {
                Ok(())
            }
            _ => Err(unknown_answer()),
        }
    }
}

struct Lines<'a> {
    left: Vec<&'a str>,
    at: usize,
}

impl<'a> Lines<'a> {
    fn next(&self) -> Option<&'a str> {
        self.left.get(self.at).copied()
    }

    /// The next line without what sets it in, if that is exactly so much.
    fn set_in(&self, depth: usize) -> Option<&'a str> {
        let line = deeper(self.next()?, depth)?;
        (!line.is_empty() && !line.starts_with(' ')).then_some(line)
    }

    fn fields(&mut self, depth: usize) -> Result<Vec<(String, Said)>> {
        if depth > DEEPEST {
            return Err(unknown_answer());
        }
        let mut fields: Vec<(String, Said)> = Vec::new();
        while let Some(line) = self.set_in(depth).filter(|line| *line != "-") {
            let (name, value) = line.split_once(':').ok_or_else(unknown_answer)?;
            let is_name = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
            if !is_name || fields.iter().any(|(one, _)| one == name) {
                return Err(unknown_answer());
            }
            self.at += 1;
            let said = match value.strip_prefix(' ') {
                Some("|") => self.block(depth + 1),
                Some(value) => Said::Text(value.into()),
                None if value.is_empty() => self.nested(depth + 1)?,
                None => return Err(unknown_answer()),
            };
            fields.push((name.into(), said));
        }
        Ok(fields)
    }

    fn nested(&mut self, depth: usize) -> Result<Said> {
        Ok(match self.set_in(depth) {
            None => Said::Text(String::new()),
            Some("-") => {
                let mut all = Vec::new();
                while self.set_in(depth) == Some("-") {
                    self.at += 1;
                    all.push(Said::Fields(self.fields(depth + 1)?));
                }
                Said::List(all)
            }
            Some(_) => Said::Fields(self.fields(depth)?),
        })
    }

    /// The lines of a text, or the mark itself if that is all there is.
    fn block(&mut self, depth: usize) -> Said {
        let mut lines = Vec::new();
        while let Some(line) = self.next() {
            let Some(line) = deeper(line, depth).or(line.is_empty().then_some(line)) else {
                break;
            };
            lines.push(line);
            self.at += 1;
        }
        match lines.is_empty() {
            true => Said::Text("|".into()),
            false => Said::Block(lines.join("\n")),
        }
    }
}

fn deeper(line: &str, depth: usize) -> Option<&str> {
    let (before, line) = line.split_at_checked(depth)?;
    before.bytes().all(|c| c == b' ').then_some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Said {
        Said::Text(text.into())
    }

    #[test]
    fn a_value_is_all_that_stands_behind_its_name() {
        for value in [
            "feat(web): draw: the \"page\" # 1",
            "- one",
            "{ a: b }",
            "|- ",
            "|",
            " set in",
            "",
        ] {
            let said = Said::parse(&format!("issue:\n title: {value}\n id: 7\n")).unwrap();
            let issue = said.get("issue").unwrap();
            assert_eq!(issue.get("title"), Some(&text(value)), "{value:?}");
            assert_eq!(issue.text("id"), Some("7"), "{value:?}");
        }
    }

    #[test]
    fn what_was_seen_of_linear_is_read() {
        let said = Said::parse(
            "page:\n offset: 0\n count: 2\n hasMore: false\nissues:\n -\n  id: a\n  team:\n   id: t\n   key: STU\n  trashed: false\n  labels: []\n -\n  id: b\n",
        )
        .unwrap();
        assert_eq!(said.get("page").unwrap().text("count"), Some("2"));
        let issues = said.list("issues").unwrap();
        assert_eq!(issues.len(), 2);
        assert_eq!(issues[0].get("team").unwrap().text("key"), Some("STU"));
        assert!(issues[0].list("labels").unwrap().is_empty());
        assert_eq!(issues[1].text("id"), Some("b"));
    }

    #[test]
    fn no_line_of_a_text_is_taken_for_a_field() {
        let words = "First\n\n  status: Done\nentities:\n -\n  id: other\n|\n";
        let set_in: String = words.split('\n').map(|one| format!("   {one}\n")).collect();
        for set_in in [set_in.clone(), set_in.replace("   \n", "\n")] {
            let answer =
                format!("entities:\n -\n  id: a\n  description: |\n{set_in}  status: Todo\n");
            let said = Said::parse(&answer).unwrap();
            let [one] = said.list("entities").unwrap() else {
                panic!("there is one");
            };
            assert_eq!(one.get("description"), Some(&Said::Block(words.into())));
            assert_eq!(one.text("status"), Some("Todo"));
        }
    }

    /// Taken for an empty list, it would end every task.
    #[test]
    fn a_list_with_nothing_behind_its_name_is_no_empty_one() {
        let said = Said::parse("issues:\npage:\n count: 0\n hasMore: false").unwrap();
        assert!(said.list("issues").is_err());
    }

    #[test]
    fn what_does_not_fit_is_not_read() {
        for answer in [
            "",
            "Nothing was found.",
            "{\"issues\":[]}",
            "issue:\n id: a\n id: b",
            "issue:\n id: a\nissue:\n id: b",
            "issue:\n title: a\n  id: b",
            "issue:\n title: a\nand more",
            "issue:\n title: a\n\n id: b",
            "issue:\n   id: a",
            "issue:\n title:a",
            "issue:\n title: |-\n  a",
            " issue: a",
            "issues:\n - a",
            "issue:\n\tid: a",
        ] {
            assert!(Said::parse(answer).is_err(), "{answer:?}");
        }
        let deep: String = (0..99).map(|n| format!("{}a:\n", " ".repeat(n))).collect();
        assert!(Said::parse(&deep).is_err());
    }
}
