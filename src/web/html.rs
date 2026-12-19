//! Markup that keeps what others wrote apart from its own. Only a template
//! in this program is taken as it is.

pub struct Html(String);

/// What can stand at a `{}` of a template.
pub trait Show {
    fn show(&self, out: &mut String);
}

impl Show for Html {
    fn show(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

impl Show for &str {
    fn show(&self, out: &mut String) {
        for c in self.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                '\'' => out.push_str("&#39;"),
                c => out.push(c),
            }
        }
    }
}

impl Show for String {
    fn show(&self, out: &mut String) {
        self.as_str().show(out);
    }
}

impl Show for i64 {
    fn show(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
}

impl Html {
    pub fn none() -> Self {
        Self(String::new())
    }

    /// Use `html!`, which takes nothing but a literal.
    pub fn fill(template: &'static str, values: &[&dyn Show]) -> Self {
        let mut out = String::new();
        let mut parts = template.split("{}");
        out.push_str(parts.next().unwrap_or(""));
        let mut values = values.iter();
        for part in parts {
            values
                .next()
                .expect("a value for each place")
                .show(&mut out);
            out.push_str(part);
        }
        assert!(values.next().is_none(), "a place for each value");
        Self(out)
    }

    /// Markup that was made here, after it was looked at as text.
    pub fn made(markup: String) -> Self {
        Self(markup)
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl FromIterator<Html> for Html {
    fn from_iter<T: IntoIterator<Item = Html>>(parts: T) -> Self {
        Self(parts.into_iter().map(|part| part.0).collect())
    }
}

macro_rules! html {
    ($template:literal $(, $value:expr)* $(,)?) => {
        $crate::web::html::Html::fill($template, &[$(&$value as &dyn $crate::web::html::Show),*])
    };
}
pub(crate) use html;

#[cfg(test)]
mod tests {
    #[test]
    fn what_others_wrote_stays_text() {
        let text = "\"'><script>{}</script>&amp;";
        let inner = html!("<b title=\"{}\">{}</b>", text, 3i64);
        assert_eq!(
            html!("<p>{}</p>", inner).into_string(),
            "<p><b title=\"&quot;&#39;&gt;&lt;script&gt;{}&lt;/script&gt;&amp;amp;\">3</b></p>"
        );
    }
}
