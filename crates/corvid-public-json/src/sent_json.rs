//! JSON that was sent, read keeping what a [`serde_json::Value`] cannot
//! hold: the text of each number as it was written.
//!
//! A `Value` holds a number as a 64-bit integer or float, so
//! `1.00000000000000001` reads as `1.0`, `1e-500` as `0.0` and
//! `18446744073709551617` as `1.8446744073709552e19`. A refusal that
//! named the number it read would name a number nobody sent. Every reader
//! of what a person or a program sends reads it here ([`SentJson::read`]),
//! and the decoder asks for a refused value's text as sent while it reads
//! ([`SentJson::reading`]), so a refusal says the number that was sent,
//! on `corvid serve` and on a built server alike.
//!
//! Only numbers a `Value` would write differently are kept, and only when
//! a refusal asks: a body that is accepted costs nothing more than
//! reading it into a `Value`. serde_json's `arbitrary_precision` would
//! keep every number's text, but cargo turns a feature on for every crate
//! in the build, and that one changes how every `Value` compares and is
//! written, and what derived readers of tagged enums accept.

use std::cell::Cell;
use std::sync::OnceLock;
use std::collections::HashMap;

use serde::ser::{SerializeMap, SerializeSeq};
use serde::{Serialize, Serializer};
use serde_json::value::RawValue;
use serde_json::Value as J;

/// JSON that was sent, and its text.
pub struct SentJson {
    /// Boxed so a value's place stays the same when this moves: the texts
    /// are found by the place of the value they were sent for.
    json: Box<J>,
    text: String,
    /// The text of each number a `Value` writes differently, by the place
    /// of the number in `json`; found on the first refusal that asks.
    numbers: OnceLock<HashMap<usize, Box<str>>>,
}

impl SentJson {
    /// Read `bytes` as JSON, or the reason they are not JSON.
    pub fn read(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        let json = serde_json::from_slice(bytes)?;
        // JSON that reads is UTF-8 throughout.
        let text = String::from_utf8(bytes.to_vec()).unwrap_or_default();
        Ok(Self { json: Box::new(json), text, numbers: OnceLock::new() })
    }

    /// JSON that was not sent as text, such as the `{}` an action with no
    /// input reads when nothing was sent: its numbers are as it holds them.
    pub fn from_value(json: J) -> Self {
        Self { json: Box::new(json), text: String::new(), numbers: OnceLock::new() }
    }

    /// The JSON as a `Value`.
    pub fn json(&self) -> &J {
        &self.json
    }

    /// Run `read` on this JSON, with the text of each of its numbers in
    /// reach of the decoder: a refusal of a value read in `read` says the
    /// value as it was sent ([`number_as_sent`], [`json_as_sent`]).
    pub fn reading<R>(&self, read: impl FnOnce(&J) -> R) -> R {
        struct Restore(*const SentJson);
        impl Drop for Restore {
            fn drop(&mut self) {
                READING.with(|reading| reading.set(self.0));
            }
        }
        let _restore = Restore(READING.with(|reading| reading.replace(self as *const SentJson)));
        read(&self.json)
    }

    fn numbers(&self) -> &HashMap<usize, Box<str>> {
        self.numbers.get_or_init(|| {
            let mut numbers = HashMap::new();
            if let Ok(raw) = serde_json::from_str::<&RawValue>(&self.text) {
                find_numbers(&self.json, raw.get(), &mut numbers);
            }
            numbers
        })
    }
}

thread_local! {
    /// The JSON being read on this thread ([`SentJson::reading`]), or null.
    static READING: Cell<*const SentJson> = const { Cell::new(std::ptr::null()) };
}

/// The text of each number under `json` that a `Value` writes differently
/// from `raw`, the text `json` was read from. Each object and list is read
/// again as text, one level at a time; it is done only for a refusal.
fn find_numbers(json: &J, raw: &str, numbers: &mut HashMap<usize, Box<str>>) {
    match json {
        J::Number(number) => {
            if number.to_string() != raw {
                numbers.insert(place(json), raw.into());
            }
        }
        J::Array(items) => {
            if let Ok(raws) = serde_json::from_str::<Vec<&RawValue>>(raw) {
                for (item, raw) in items.iter().zip(raws) {
                    find_numbers(item, raw.get(), numbers);
                }
            }
        }
        // A key sent twice is the last one sent, as `Value` reads it.
        J::Object(fields) => {
            if let Ok(raws) = serde_json::from_str::<HashMap<String, &RawValue>>(raw) {
                for (key, value) in fields {
                    if let Some(raw) = raws.get(key) {
                        find_numbers(value, raw.get(), numbers);
                    }
                }
            }
        }
        J::Null | J::Bool(_) | J::String(_) => {}
    }
}

fn place(json: &J) -> usize {
    json as *const J as usize
}

/// The numbers of the JSON being read on this thread, when `json` is part
/// of it and some number in it was written differently.
fn with_numbers<R>(read: impl FnOnce(&HashMap<usize, Box<str>>) -> Option<R>) -> Option<R> {
    let reading = READING.with(Cell::get);
    if reading.is_null() {
        return None;
    }
    // SAFETY: `reading` is set only for the length of
    // `SentJson::reading`, which borrows the `SentJson` for that long.
    let sent = unsafe { &*reading };
    let numbers = sent.numbers();
    if numbers.is_empty() {
        return None;
    }
    read(numbers)
}

/// The text `json`, a number, was sent as, when a `Value` writes it
/// differently: `1e-500` for what reads as `0.0`. `None` when it writes
/// it the same, or `json` is not part of JSON being read.
pub fn number_as_sent(json: &J) -> Option<String> {
    with_numbers(|numbers| numbers.get(&place(json)).map(|text| text.to_string()))
}

/// The JSON text of `json` with each number as it was sent, when one of
/// its numbers was sent written differently from how a `Value` writes it.
/// `None` when a `Value` writes `json` as it was sent.
pub fn json_as_sent(json: &J) -> Option<String> {
    with_numbers(|numbers| {
        holds_a_number_written_differently(json, numbers).then(|| serde_json::to_string(&AsSent { json, numbers }).expect("JSON writes"))
    })
}

fn holds_a_number_written_differently(json: &J, numbers: &HashMap<usize, Box<str>>) -> bool {
    match json {
        J::Number(_) => numbers.contains_key(&place(json)),
        J::Array(items) => items.iter().any(|item| holds_a_number_written_differently(item, numbers)),
        J::Object(fields) => fields.values().any(|value| holds_a_number_written_differently(value, numbers)),
        J::Null | J::Bool(_) | J::String(_) => false,
    }
}

/// `json` written as a `Value` writes it, but each number as it was sent.
struct AsSent<'a> {
    json: &'a J,
    numbers: &'a HashMap<usize, Box<str>>,
}

impl Serialize for AsSent<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let numbers = self.numbers;
        match self.json {
            J::Number(_) => match numbers.get(&place(self.json)) {
                Some(text) => raw_json(text).serialize(serializer),
                None => self.json.serialize(serializer),
            },
            J::Array(items) => {
                let mut seq = serializer.serialize_seq(Some(items.len()))?;
                for json in items {
                    seq.serialize_element(&AsSent { json, numbers })?;
                }
                seq.end()
            }
            J::Object(fields) => {
                let mut map = serializer.serialize_map(Some(fields.len()))?;
                for (key, json) in fields {
                    map.serialize_entry(key, &AsSent { json, numbers })?;
                }
                map.end()
            }
            J::Null | J::Bool(_) | J::String(_) => self.json.serialize(serializer),
        }
    }
}

/// `text`, JSON that was read, to be written as it is.
pub(crate) fn raw_json(text: &str) -> Box<RawValue> {
    RawValue::from_string(text.to_string()).expect("text that was read as JSON is JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(text: &str) -> SentJson {
        SentJson::read(text.as_bytes()).expect("JSON")
    }

    #[test]
    fn a_number_a_value_writes_differently_is_kept_as_sent() {
        let body = sent(r#"{"a": 1e-500, "b": 1.00000000000000001, "c": 18446744073709551617, "d": 2, "e": 2.0, "f": 1e2, "g": -0.0, "h": 1.5}"#);
        body.reading(|json| {
            assert_eq!(number_as_sent(&json["a"]).as_deref(), Some("1e-500"));
            assert_eq!(number_as_sent(&json["b"]).as_deref(), Some("1.00000000000000001"));
            assert_eq!(number_as_sent(&json["c"]).as_deref(), Some("18446744073709551617"));
            assert_eq!(number_as_sent(&json["f"]).as_deref(), Some("1e2"));
            // A `Value` writes these as they were sent.
            for same in ["d", "e", "g", "h"] {
                assert_eq!(number_as_sent(&json[same]), None, "`{same}`");
            }
        });
    }

    #[test]
    fn json_holding_a_number_written_differently_is_written_as_sent() {
        let body = sent(r#"{"lines": [{"quantity": 1e-500, "note": "x"}, {"quantity": 3}], "kept": 2.5}"#);
        body.reading(|json| {
            assert_eq!(json_as_sent(&json["lines"]).as_deref(), Some(r#"[{"note":"x","quantity":1e-500},{"quantity":3}]"#));
            assert_eq!(json_as_sent(&json["lines"][1]), None);
            assert_eq!(json_as_sent(&json["kept"]), None);
        });
    }

    #[test]
    fn a_key_sent_twice_is_the_last_one_sent() {
        let body = sent(r#"{"a": 1e-500, "a": 1.00000000000000001}"#);
        body.reading(|json| assert_eq!(number_as_sent(&json["a"]).as_deref(), Some("1.00000000000000001")));
    }

    #[test]
    fn json_not_being_read_is_written_as_it_is_held() {
        let body = sent(r#"{"a": 1e-500}"#);
        assert_eq!(number_as_sent(&body.json()["a"]), None);
        let held: J = serde_json::from_str(r#"{"a": 1e-500}"#).unwrap();
        body.reading(|_| assert_eq!(number_as_sent(&held["a"]), None));
    }

    #[test]
    fn a_body_moved_after_reading_keeps_its_numbers() {
        let body = sent("1e-500");
        body.reading(|json| assert_eq!(number_as_sent(json).as_deref(), Some("1e-500")));
        let moved = vec![body];
        moved[0].reading(|json| assert_eq!(number_as_sent(json).as_deref(), Some("1e-500")));
    }
}
