//! Reads what a form sends.

pub struct Form(Vec<(String, String)>);

impl Form {
    pub fn read(text: &[u8]) -> Self {
        let fields = text.split(|&b| b == b'&').filter(|field| !field.is_empty());
        let pairs = fields.map(|field| {
            let mut halves = field.splitn(2, |&b| b == b'=');
            let mut half = || decoded(halves.next().unwrap_or_default());
            (half(), half())
        });
        Self(pairs.collect())
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.all(name).first().copied()
    }

    /// The fields whose name begins so, without that beginning.
    pub fn under(&self, beginning: &str) -> Self {
        let fields = self.0.iter();
        let fields = fields.filter_map(|(name, value)| {
            let name = name.strip_prefix(beginning)?;
            Some((name.to_owned(), value.clone()))
        });
        Self(fields.collect())
    }

    pub fn all(&self, name: &str) -> Vec<&str> {
        let named = self.0.iter().filter(|(field, _)| field == name);
        named.map(|(_, value)| value.as_str()).collect()
    }
}

pub(super) fn decoded(text: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let coded = text.get(at + 1..at + 3).and_then(|two| {
            let digits = two.iter().all(u8::is_ascii_hexdigit);
            let two = std::str::from_utf8(two).ok().filter(|_| digits)?;
            u8::from_str_radix(two, 16).ok()
        });
        match (text[at], coded) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                at += 2;
            }
            (b'+', _) => bytes.push(b' '),
            (byte, _) => bytes.push(byte),
        }
        at += 1;
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_is_read_as_browsers_send_it() {
        let form =
            Form::read("ref=12%401&text=a+b%0D%0A%E6%98%A5%26%3D%&ref=13&empty=&bare".as_bytes());
        assert_eq!(form.all("ref"), ["12@1", "13"]);
        assert_eq!(form.get("text"), Some("a b\r\n春&=%"));
        assert_eq!((form.get("empty"), form.get("bare")), (Some(""), Some("")));
        assert_eq!(form.get("none"), None);
        assert!(Form::read(b"").0.is_empty());
    }
}
