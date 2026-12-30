//! JSON that was sent, read keeping what a [`serde_json::Value`] cannot
//! hold: the text of each number as it was written, and which keys an
//! object was given more than once ([`SentJson::repeated_keys`]).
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

use crate::repeated_keys::{read_noting_repeats, RepeatedKey};

/// Why what was sent is not JSON, in words for the person who sent it.
///
/// The one place this is put into words: a request's body on either
/// server (`invalid_json`), the `--json` of `corvid act`, and the text
/// `T.from_json` is given all say where the text stops being JSON from
/// here, so none of them repeats the JSON reader's own words ("expected
/// ident at line 1 column 2", "EOF while parsing a value").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotJson {
    line: usize,
    column: usize,
    how: HowNotJson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HowNotJson {
    /// Nothing but white space was sent.
    Nothing,
    /// The text ends before the JSON does.
    EndsEarly,
    /// The text has something JSON does not allow.
    Stops,
}

impl NotJson {
    /// Why `bytes`, which the JSON reader refused with `error`, are not JSON.
    pub fn of(error: &serde_json::Error, bytes: &[u8]) -> Self {
        let how = if bytes.iter().all(u8::is_ascii_whitespace) {
            HowNotJson::Nothing
        } else if error.classify() == serde_json::error::Category::Eof {
            HowNotJson::EndsEarly
        } else {
            HowNotJson::Stops
        };
        Self { line: error.line(), column: error.column(), how }
    }

    /// The line of the text where it stops being JSON, counted from 1.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The column of that line, counted from 1 (0 before any character).
    pub fn column(&self) -> usize {
        self.column
    }

    /// Whether the text ends before the JSON does, nothing sent included.
    pub fn ends_early(&self) -> bool {
        !matches!(self.how, HowNotJson::Stops)
    }

    /// What is wrong with it, to follow the name of what was sent: "it
    /// stops being JSON at line 1, column 2".
    pub fn what(&self) -> String {
        match self.how {
            HowNotJson::Nothing => "nothing was sent".to_string(),
            HowNotJson::EndsEarly => format!("it ends early, at line {}, column {}", self.line, self.column),
            HowNotJson::Stops => format!("it stops being JSON at line {}, column {}", self.line, self.column),
        }
    }
}

/// The whole sentence for a request's body, which is what both servers
/// answer as the `detail` of `invalid_json`.
impl std::fmt::Display for NotJson {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The body is not JSON: {}.", self.what())
    }
}

impl std::error::Error for NotJson {}

/// JSON that was sent, and its text.
pub struct SentJson {
    /// Boxed so a value's place stays the same when this moves: the texts
    /// are found by the place of the value they were sent for.
    json: Box<J>,
    text: String,
    /// The text of each number a `Value` writes differently, by the place
    /// of the number in `json`; found on the first refusal that asks.
    numbers: OnceLock<HashMap<usize, Box<str>>>,
    /// Whether a number was too large for a `Value` to hold, and is held
    /// as a stand-in until the decoder refuses it ([`SentJson::read`]).
    holds_too_large: bool,
    /// Each key an object in it holds more than once.
    repeated: Vec<RepeatedKey>,
}

impl SentJson {
    /// Read `bytes` as JSON, or the reason they are not JSON.
    ///
    /// A number too large for a `Value` to hold (`1e400`, a 400-digit
    /// integer) does not make the JSON unreadable: it is a value the
    /// decoder refuses at its field, as it refuses it in a query. Such a
    /// number is read as the stand-in `0.0` and its text kept, so the
    /// decoder reads the text ([`number_as_sent`]) and refuses it, and a
    /// value that holds any JSON refuses it too ([`number_too_large_in`]).
    /// A body with no such number is read once, as before.
    pub fn read(bytes: &[u8]) -> Result<Self, NotJson> {
        let ((json, repeated), holds_too_large) = match read_noting_repeats(bytes) {
            Ok(read) => (read, false),
            Err(error) => match holding_numbers_too_large(bytes) {
                // Text that is not JSON for another reason is still not
                // JSON, and is told where, as every place keeps its column.
                Some(held) => (read_noting_repeats(&held).map_err(|error| NotJson::of(&error, bytes))?, true),
                None => return Err(NotJson::of(&error, bytes)),
            },
        };
        // JSON that reads is UTF-8 throughout.
        let text = String::from_utf8(bytes.to_vec()).unwrap_or_default();
        Ok(Self { json: Box::new(json), text, numbers: OnceLock::new(), holds_too_large, repeated })
    }

    /// JSON that was not sent as text, such as the `{}` an action with no
    /// input reads when nothing was sent: its numbers are as it holds them.
    pub fn from_value(json: J) -> Self {
        Self { json: Box::new(json), text: String::new(), numbers: OnceLock::new(), holds_too_large: false, repeated: Vec::new() }
    }

    /// Each key an object in what was sent holds more than once
    /// ([`crate::repeated_keys`]). [`SentJson::json`] holds the last value
    /// such a key was given; whoever answers a caller outside the program
    /// refuses it first
    /// ([`crate::action_input_refusals::keys_given_twice`]).
    pub fn repeated_keys(&self) -> &[RepeatedKey] {
        &self.repeated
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

/// `bytes` with each number too large for a `Value` to hold written as
/// `0.0` and spaces, as long as the number was, so every other place in
/// the text stays where it was; `None` when there is no such number.
///
/// Digits outside a string are a number's in JSON; a string is passed
/// over, escapes and all. Only text that is a JSON number and that the
/// JSON reader refuses is replaced, so text that is not JSON for any
/// other reason is still not JSON after it.
fn holding_numbers_too_large(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut held: Option<Vec<u8>> = None;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
            }
            b'-' | b'0'..=b'9' => {
                let length = bytes[at..].iter().position(|byte| !matches!(byte, b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')).unwrap_or(bytes.len() - at);
                let number = &bytes[at..at + length];
                if too_large_to_hold(number) {
                    let held = held.get_or_insert_with(|| bytes.to_vec());
                    held[at..at + length].fill(b' ');
                    held[at..at + 3].copy_from_slice(b"0.0");
                }
                at += length;
            }
            _ => at += 1,
        }
    }
    held
}

/// Whether `text` is a JSON number the JSON reader cannot hold. Such a
/// number is at least five characters long (`1e309`).
fn too_large_to_hold(text: &[u8]) -> bool {
    is_a_json_number(text) && text.len() >= 3 && serde_json::from_slice::<J>(text).is_err()
}

/// Whether `text` is written as JSON writes a number:
/// `-?(0|[1-9][0-9]*)(.[0-9]+)?([eE][+-]?[0-9]+)?`.
fn is_a_json_number(text: &[u8]) -> bool {
    fn digits(text: &[u8], at: &mut usize) -> bool {
        let start = *at;
        while text.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        *at > start
    }
    let mut at = usize::from(text.first() == Some(&b'-'));
    match text.get(at) {
        Some(b'0') => at += 1,
        Some(b'1'..=b'9') => {
            digits(text, &mut at);
        }
        _ => return false,
    }
    if text.get(at) == Some(&b'.') {
        at += 1;
        if !digits(text, &mut at) {
            return false;
        }
    }
    if matches!(text.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(text.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        if !digits(text, &mut at) {
            return false;
        }
    }
    at == text.len()
}

/// The first number under `json` that was sent too large for a `Value`
/// to hold, and its path under `json` as a refusal names it (`a.b[2]`),
/// when `json` is part of JSON being read. For a place that holds any
/// JSON, which has no field to refuse it at: the stand-in it was read as
/// is never taken for the number.
pub fn number_too_large_in(json: &J) -> Option<(String, &J)> {
    let reading = READING.with(Cell::get);
    // SAFETY: as in `with_numbers`.
    if reading.is_null() || !unsafe { &*reading }.holds_too_large {
        return None;
    }
    fn find<'a>(json: &'a J, path: &mut String) -> Option<&'a J> {
        match json {
            J::Number(_) => number_as_sent(json).filter(|text| too_large_to_hold(text.as_bytes())).map(|_| json),
            J::Array(items) => items.iter().enumerate().find_map(|(index, item)| {
                let mark = path.len();
                path.push_str(&format!("[{index}]"));
                let found = find(item, path);
                if found.is_none() {
                    path.truncate(mark);
                }
                found
            }),
            J::Object(fields) => fields.iter().find_map(|(key, value)| {
                let mark = path.len();
                crate::decode::push_path_key(path, key);
                let found = find(value, path);
                if found.is_none() {
                    path.truncate(mark);
                }
                found
            }),
            J::Null | J::Bool(_) | J::String(_) => None,
        }
    }
    let mut path = String::new();
    find(json, &mut path).map(|found| (path, found))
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

/// The text of `json`, a number, as it was sent when that is known (`-0`,
/// which a `Value` holds as `-0.0`), and otherwise as a `Value` writes it:
/// what a refusal names the number as.
pub(crate) fn number_as_written(json: &J) -> String {
    number_as_sent(json).unwrap_or_else(|| json.to_string())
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
    fn a_number_too_large_to_hold_is_read_and_kept_as_sent() {
        let long = format!("1{}", "0".repeat(399));
        let text = format!(r#"{{"a": 1e400, "b": [-1e400, 2], "c": 1e999999, "d": {long}, "e": "1e400 \" 1e400", "f": 1.5, "g": 1.7976931348623157e308}}"#);
        let body = sent(&text);
        body.reading(|json| {
            assert_eq!(number_as_sent(&json["a"]).as_deref(), Some("1e400"));
            assert_eq!(number_as_sent(&json["b"][0]).as_deref(), Some("-1e400"));
            assert_eq!(number_as_sent(&json["c"]).as_deref(), Some("1e999999"));
            assert_eq!(number_as_sent(&json["d"]).as_deref(), Some(long.as_str()));
            // A string's text is its own, and numbers a `Value` holds are
            // read as before.
            assert_eq!(json["e"], "1e400 \" 1e400");
            assert_eq!((json["b"][1].as_i64(), json["f"].as_f64(), json["g"].as_f64()), (Some(2), Some(1.5), Some(f64::MAX)));
            assert_eq!(json_as_sent(&json["b"]).as_deref(), Some("[-1e400,2]"));
            // A place that takes JSON as it is finds the first one, by path.
            assert_eq!(number_too_large_in(json).map(|(path, _)| path), Some("a".to_string()));
            assert_eq!(number_too_large_in(&json["b"]).map(|(path, _)| path), Some("[0]".to_string()));
            assert_eq!(number_too_large_in(&json["f"]), None);
        });
        let bare = sent("-1e400");
        bare.reading(|json| assert_eq!(number_as_sent(json).as_deref(), Some("-1e400")));
    }

    #[test]
    fn a_body_with_no_number_too_large_finds_none() {
        let body = sent(r#"{"a": 1e-500, "b": [1, 2.5]}"#);
        body.reading(|json| assert_eq!(number_too_large_in(json), None));
    }

    #[test]
    fn text_that_is_not_json_for_another_reason_is_still_not_json() {
        for text in [r#"{"a": 1e400,"#, r#"{"a": 1e400 "b": 1}"#, r#"{"a": 01e400}"#, r#"{"a": 1e400, "b": tru}"#, r#"[1e400.5]"#, r#"[--1e400]"#, r#"{"a": "1e400}"#, "1e400 1e400"] {
            assert!(SentJson::read(text.as_bytes()).is_err(), "`{text}`");
        }
        // The fault is told where it is in the text as sent.
        let error = SentJson::read(br#"{"a": 1e400 "b": 1}"#).err().expect("not JSON");
        assert_eq!((error.line(), error.column()), (1, 13), "{error}");
        // Text with no number too large is refused where the JSON reader
        // refuses it.
        let error = SentJson::read(b"{\"a\": }").err().expect("not JSON");
        let readers = serde_json::from_slice::<J>(b"{\"a\": }").unwrap_err();
        assert_eq!((error.line(), error.column()), (readers.line(), readers.column()));
    }

    /// Text that is not JSON is told in one plain sentence, never in the
    /// JSON reader's words ("expected ident at line 1 column 2", "EOF
    /// while parsing a value at line 1 column 14").
    #[test]
    fn text_that_is_not_json_is_told_so_in_one_plain_sentence() {
        let told = |text: &str| SentJson::read(text.as_bytes()).err().unwrap_or_else(|| panic!("`{text}` is not JSON")).to_string();
        assert_eq!(told("{name:\"Ada\"}"), "The body is not JSON: it stops being JSON at line 1, column 2.");
        assert_eq!(told("{\"name\":\"Ada\","), "The body is not JSON: it ends early, at line 1, column 14.");
        assert_eq!(told("hello"), "The body is not JSON: it stops being JSON at line 1, column 1.");
        assert_eq!(told("nope"), "The body is not JSON: it stops being JSON at line 1, column 2.");
        assert_eq!(told("{\"a\": 1e400,\n\"b\": tru}"), "The body is not JSON: it stops being JSON at line 2, column 9.");
        for nothing in ["", "  ", "\n\t"] {
            assert_eq!(told(nothing), "The body is not JSON: nothing was sent.", "`{nothing:?}`");
        }
        // What is wrong, without the name of what was sent, for a reader
        // that names it another way (`--json` of `corvid act`).
        let why = SentJson::read(b"[1, 2").err().expect("not JSON");
        assert_eq!(why.what(), "it ends early, at line 1, column 5");
        assert!(why.ends_early());
        // No sentence carries the JSON reader's own words.
        for text in ["{name:1}", "{\"a\":", "tru", "[1,]", "\"open"] {
            let said = told(text);
            for readers in ["expected", "EOF", "while parsing", "ident", "trailing"] {
                assert!(!said.contains(readers), "`{text}`: {said}");
            }
        }
    }

    #[test]
    fn a_json_number_is_known_by_how_json_writes_one() {
        for number in ["0", "-0", "1e400", "-1.5E+3", "10", "0.5e-2"] {
            assert!(is_a_json_number(number.as_bytes()), "`{number}`");
        }
        for not in ["", "-", "01", "1.", ".5", "1e", "1e+", "+1", "1.2.3", "--1", "1e4e4"] {
            assert!(!is_a_json_number(not.as_bytes()), "`{not}`");
        }
    }

    #[test]
    fn a_body_moved_after_reading_keeps_its_numbers() {
        let body = sent("1e-500");
        body.reading(|json| assert_eq!(number_as_sent(json).as_deref(), Some("1e-500")));
        let moved = vec![body];
        moved[0].reading(|json| assert_eq!(number_as_sent(json).as_deref(), Some("1e-500")));
    }
}
