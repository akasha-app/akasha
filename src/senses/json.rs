//! Reads JSON as leniently, and writes it with the same escapes, as the
//! encoder that first wrote the store. Session logs hold text cut in the
//! middle of a character, which `serde_json` rejects as a string, and the
//! store compares fingerprints of written JSON.

use crate::error::{Error, Result};
use serde::de::{self, DeserializeOwned, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use std::borrow::Cow;
use std::fmt;

/// Replaces every byte that is not part of a valid character.
pub fn lossy(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().map(|_| char::REPLACEMENT_CHARACTER));
    }
    Cow::Owned(text)
}

pub fn to_string(value: &impl Serialize) -> Result<String> {
    let json = serde_json::to_string(value)?;
    let mut escaped = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => {
                escaped.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            _ => escaped.push(c),
        }
    }
    Ok(escaped)
}

/// The members of an object in order, or none for `null`.
pub fn members(json: &str) -> Result<Vec<(String, &RawValue)>> {
    struct Members;

    impl<'de> Visitor<'de> for Members {
        type Value = Vec<(String, &'de RawValue)>;

        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("an object")
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut members = Vec::new();
            while let Some(Text(key)) = map.next_key()? {
                members.push((key, map.next_value()?));
            }
            Ok(members)
        }
    }

    let mut deserializer = serde_json::Deserializer::from_str(json);
    let members = deserializer.deserialize_any(Members)?;
    deserializer.end()?;
    Ok(members)
}

/// Finds which of `names` a session log's key spells. Letter case does not
/// matter, so a log is read as it was when its changes were recorded.
pub fn name<'n>(key: &str, names: &[&'n str]) -> Option<&'n str> {
    names
        .iter()
        .find(|name| key == **name)
        .or_else(|| names.iter().find(|name| key.eq_ignore_ascii_case(name)))
        .copied()
}

/// Assigns a value of the expected type and leaves `target` alone on `null`.
pub fn assign<T: DeserializeOwned>(value: &RawValue, target: &mut T) -> Result<()> {
    if let Some(value) = serde_json::from_str(value.get())? {
        *target = value;
    }
    Ok(())
}

pub fn assign_text(value: &RawValue, target: &mut String) -> Result<()> {
    if value.get() != "null" {
        *target = text(value.get())?;
    }
    Ok(())
}

pub fn text(json: &str) -> Result<String> {
    if json == "null" {
        return Ok(String::new());
    }
    Ok(serde_json::from_str::<Text>(json)?.0)
}

/// The elements of an array, or `None` for `null`.
pub fn elements(value: &str) -> Result<Option<Vec<&RawValue>>> {
    serde_json::from_str(value).map_err(Error::from)
}

/// A string in which half of a surrogate pair becomes a replacement character.
struct Text(String);

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bytes;

        impl Visitor<'_> for Bytes {
            type Value = Text;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a string")
            }

            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Text, E> {
                // serde_json hands over an unpaired surrogate as three bytes.
                const SURROGATE: usize = 3;
                let (mut text, mut rest) = (String::new(), bytes);
                while let Err(error) = std::str::from_utf8(rest) {
                    let (valid, invalid) = rest.split_at(error.valid_up_to());
                    text.push_str(&lossy(valid));
                    text.push(char::REPLACEMENT_CHARACTER);
                    rest = invalid.get(SURROGATE..).unwrap_or_default();
                }
                text.push_str(&lossy(rest));
                Ok(Text(text))
            }
        }

        deserializer.deserialize_bytes(Bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_invalid_byte_is_replaced() {
        assert_eq!(lossy(b"a\xe3\x81b\xff"), "a\u{fffd}\u{fffd}b\u{fffd}");
    }

    #[test]
    fn text_is_written_safe_for_markup() {
        assert_eq!(
            to_string(&"<a> & \u{2028}\u{8}\u{c}\u{1}\u{7f}あ\"\\/\n").unwrap(),
            r#""\u003ca\u003e \u0026 \u2028\b\f\u0001"#.to_owned() + "\u{7f}あ\\\"\\\\/\\n\""
        );
    }

    #[test]
    fn half_a_surrogate_pair_is_replaced() {
        assert_eq!(text(r#""a\ud83d""#).unwrap(), "a\u{fffd}");
        assert_eq!(
            text(r#""\ud83d\ud83d\ude00\ude00b""#).unwrap(),
            "\u{fffd}😀\u{fffd}b"
        );
        assert_eq!(members(r#"{"\ud83d":1}"#).unwrap()[0].0, "\u{fffd}");
    }

    #[test]
    fn values_keep_their_spelling() {
        let members = members(r#"{"a": { "b" : 1.50, "c":"\ud83d" } ,"a":null}"#).unwrap();
        let values: Vec<_> = members.iter().map(|(k, v)| (k.as_str(), v.get())).collect();
        assert_eq!(
            values,
            [("a", r#"{ "b" : 1.50, "c":"\ud83d" }"#), ("a", "null")]
        );
    }

    #[test]
    fn only_one_well_formed_object_has_members() {
        for json in ["", "[]", "1", "{", "{}}", "{\"a\":\"\t\"}", "{\"a\":01}"] {
            assert!(members(json).is_err(), "{json}");
        }
        assert!(members(" null ").unwrap().is_empty());
    }

    #[test]
    fn an_exact_name_wins_over_another_letter_case() {
        assert_eq!(name("ISMETA", &["type", "isMeta"]), Some("isMeta"));
        assert_eq!(name("ID", &["id", "ID"]), Some("ID"));
        assert_eq!(name("tooluseid", &["tool_use_id"]), None);
    }
}
