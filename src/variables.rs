//! The variables the person keeps in `.env` beside the settings, so that a
//! token need not be set by hand before each start.

use crate::error::{Error, Result};
use crate::places::Places;
use std::collections::HashMap;
use std::io::ErrorKind;

/// What the file sets, or nothing without one.
pub fn read(places: &Places) -> Result<HashMap<String, String>> {
    match std::fs::read_to_string(places.variables()) {
        Ok(text) => parse(&text),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(HashMap::new()),
        Err(error) => Err(error.into()),
    }
}

/// Not a crate for such files, since their errors quote the line, which can be
/// a token. Nothing in a value stands for anything else: a `$` in a token must
/// not change it.
fn parse(text: &str) -> Result<HashMap<String, String>> {
    let mut variables = HashMap::new();
    for (at, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, value) = variable(line).ok_or_else(|| {
            Error::configuration(format!(
                ".env is wrong at line {}; a line is NAME=value",
                at + 1
            ))
        })?;
        variables.insert(name.to_owned(), value.to_owned());
    }
    Ok(variables)
}

fn variable(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line
        .strip_prefix("export ")
        .unwrap_or(line)
        .split_once('=')?;
    let name = name.trim();
    let mut letters = name.chars();
    let fits = letters
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && letters.all(|c| c.is_ascii_alphanumeric() || c == '_');
    fits.then_some((name, unquoted(value)?))
}

fn unquoted(value: &str) -> Option<&str> {
    let value = value.trim_start();
    for quote in ['\'', '"'] {
        if let Some(rest) = value.strip_prefix(quote) {
            let (inner, after) = rest.split_once(quote)?;
            return without_note(after).is_empty().then_some(inner);
        }
    }
    Some(without_note(value))
}

fn without_note(value: &str) -> &str {
    let note = value
        .match_indices('#')
        .find(|(at, _)| value[..*at].ends_with(char::is_whitespace));
    note.map_or(value, |(at, _)| &value[..at]).trim_end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_sets_a_variable_as_a_shell_would_read_it() {
        let text = concat!(
            "# the agent's\n\n",
            "PLAIN=a=b#c\r\n",
            "export EXPORTED=d\n",
            "  NOTED = e f # why\n",
            "SINGLE='g # \"h\" '\n",
            "DOUBLE=\"i 'j'\" # why\n",
            "RAW=$HOME\\n\n",
            "EMPTY=\n",
            "TWICE=1\nTWICE=2",
        );
        let expected = [
            ("PLAIN", "a=b#c"),
            ("EXPORTED", "d"),
            ("NOTED", "e f"),
            ("SINGLE", "g # \"h\" "),
            ("DOUBLE", "i 'j'"),
            ("RAW", "$HOME\\n"),
            ("EMPTY", ""),
            ("TWICE", "2"),
        ];
        let expected = expected.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(parse(text).unwrap(), HashMap::from(expected));
    }

    #[test]
    fn a_line_that_is_wrong_is_named_without_what_it_holds() {
        for wrong in [
            "secret",
            "=secret",
            "1A=secret",
            "A B=secret",
            "A='secret",
            "A='s'ecret",
        ] {
            let error = parse(&format!("FINE=1\n\n{wrong}\n"))
                .unwrap_err()
                .to_string();
            assert!(error.contains("line 3"), "{wrong}: {error}");
            assert!(!error.contains("ecret"), "{wrong}: {error}");
        }
    }

    #[test]
    fn it_is_read_beside_the_settings_and_need_not_be_there() {
        let dir = tempfile::tempdir().unwrap();
        let places = Places::at(dir.path()).unwrap();
        assert!(read(&places).unwrap().is_empty());
        std::fs::write(dir.path().join(".env"), "TOKEN=t").unwrap();
        assert_eq!(read(&places).unwrap()["TOKEN"], "t");
    }
}
