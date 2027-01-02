//! Markdown that others wrote, as HTML for the pages drawn in the browser.
//! They build what they know of it anew, and never put it in the page as it
//! comes.

use arto_markdown::{FileStat, Files, RawHtml, RenderOptions, Renderer};
use std::path::Path;

/// A text leads to no file of this computer.
struct NoFiles;

impl Files for NoFiles {
    fn stat(&self, _: &Path) -> Option<FileStat> {
        None
    }

    fn read(&self, _: &Path, _: u64) -> Option<Vec<u8>> {
        None
    }
}

/// Nothing where it cannot be drawn. The text is shown as it was written then.
pub fn html(text: &str) -> Option<String> {
    // What would turn plain words into something else stays off.
    let options = RenderOptions {
        raw_html: RawHtml::Escape,
        html_embed: false,
        // The pages of today would show the source of a formula in pieces.
        math: cfg!(feature = "new-pages"),
        wiki_links: false,
        superscript: false,
        subscript: false,
        definition_lists: false,
        heading_attributes: false,
        smart_punctuation: false,
        ..RenderOptions::default()
    };
    let drawn = Renderer::new(&NoFiles).render_to_html(text, "/text.md", &options);
    drawn.ok().map(|drawn| drawn.html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_drawn_and_markup_in_it_stays_text() {
        let drawn = html("**Two** boxes\n\n<button>Send</button>").unwrap();
        assert!(drawn.contains("<strong>Two</strong>"), "{drawn}");
        assert!(drawn.contains("&lt;button&gt;"), "{drawn}");
        assert!(!drawn.contains("<button"), "{drawn}");
    }

    #[test]
    fn a_formula_is_marked_only_where_the_page_can_set_it() {
        let drawn = html("It holds that $a^2$.").unwrap();
        let is_marked = drawn.contains("preprocessed-math");
        assert_eq!(is_marked, cfg!(feature = "new-pages"), "{drawn}");
    }

    #[test]
    fn a_picture_on_this_computer_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let picture = dir.path().join("desk.png");
        std::fs::write(&picture, b"\x89PNG\r\n\x1a\nsecret").unwrap();
        let drawn = html(&format!("![a]({})", picture.display())).unwrap();
        assert!(!drawn.contains("data:"), "{drawn}");
    }
}
