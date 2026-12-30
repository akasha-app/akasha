//! The reason and the next step in the one text an item has.

use sha2::{Digest, Sha256};

const HEADING: &str = "## Next step";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Content {
    pub why: Option<String>,
    pub next: Option<String>,
}

impl Content {
    /// Text that somebody wrote without the heading is the reason.
    pub fn parse(body: &str) -> Self {
        let body = plain(body);
        let some = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
        let mut starts = body
            .rmatch_indices(HEADING)
            .filter(|(at, _)| {
                let (before, after) = (&body[..*at], &body[at + HEADING.len()..]);
                let line = after.split('\n').next().unwrap_or_default();
                (before.is_empty() || before.ends_with('\n')) && line.trim().is_empty()
            })
            .map(|(at, _)| at);
        // The last one: a reason can quote such a text.
        match starts.next() {
            Some(at) => Self {
                why: some(&body[..at]),
                next: some(&body[at + HEADING.len()..]),
            },
            None => Self {
                why: some(&body),
                next: None,
            },
        }
    }

    pub fn write(&self) -> String {
        let next = self.next.as_deref().map(str::trim);
        let next = next.map(|next| format!("{HEADING}\n\n{next}"));
        let why = self.why.as_deref().map(|why| why.trim().to_owned());
        let parts: Vec<String> = [why, next].into_iter().flatten().collect();
        parts.join("\n\n")
    }
}

/// Names what an item says without saying it.
pub(crate) fn digest(title: &str, body: &str) -> String {
    hash(&serde_json::json!([title.trim(), plain(body).trim()]).to_string())
}

pub(crate) fn hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn plain(text: &str) -> String {
    text.replace("\r\n", "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn content(why: Option<&str>, next: Option<&str>) -> Content {
        Content {
            why: why.map(str::to_owned),
            next: next.map(str::to_owned),
        }
    }

    #[test]
    fn what_is_written_is_read_the_same() {
        for content in [
            content(None, None),
            content(Some("Because"), None),
            content(None, Some("Call")),
            content(Some("Because\n\n- of this"), Some("Call\n\nthen write")),
            content(Some("As it said:\n\n## Next step\n\nWait"), Some("Call")),
        ] {
            assert_eq!(Content::parse(&content.write()), content);
        }
    }

    #[test]
    fn a_heading_is_one_only_on_a_line_of_its_own() {
        for body in ["See ## Next step", "## Next steps\n\nCall", "### Next step"] {
            assert_eq!(Content::parse(body), content(Some(body), None));
        }
        let found = Content::parse("Because\r\n## Next step  \r\nCall\r\n");
        assert_eq!(found, content(Some("Because"), Some("Call")));
    }

    #[test]
    fn a_digest_differs_only_with_the_words() {
        let one = digest("Frames", "Oak\r\n");
        assert_eq!(one, digest("Frames", "Oak"));
        assert_ne!(one, digest("Frames", "Ash"));
        assert_ne!(one, digest("Frame", "Oak"));
    }
}
