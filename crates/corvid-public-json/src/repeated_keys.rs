//! A key an object holds more than once in JSON that was sent
//! (docs/proposals/one-input-says-one-thing.md).
//!
//! `{"title": "", "title": "Dup2"}` is JSON, and says two things. A
//! [`serde_json::Value`] holds one value under a key, so reading into one
//! keeps the last and forgets there was another, and what read the first
//! (a proxy, a log, a reviewer) saw a value the program never does.
//!
//! [`read_noting_repeats`] is the one reading of JSON text into a `Value`
//! that says so. It is the JSON reader's own walk of the text
//! (`serde_json`'s deserializer), so there is no second parser: the value
//! it gives is the one `serde_json::from_slice` gives, and each repeated
//! key is noted as the object that repeats it is read.
//!
//! It refuses nothing. Whoever reads text a caller outside the program
//! sent asks what was repeated and answers with
//! [`crate::action_input_refusals::keys_given_twice`].

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value as J};

/// One step down into JSON: into an object's key, or a list's item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Key(String),
    Item(usize),
}

/// A key one object holds more than once: where the key sits in the JSON,
/// from its top, and how many values it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepeatedKey {
    place: Vec<Step>,
    times: usize,
}

impl RepeatedKey {
    /// How many values the key was given, two or more.
    pub fn times(&self) -> usize {
        self.times
    }

    /// Where the key sits, as a refusal names a place: `lines[0].quantity`.
    pub fn path(&self) -> String {
        path_of(&self.place)
    }

    /// The key at the top of the JSON it sits under (or is), and the path
    /// from there; `None` when the top of the JSON is a list.
    pub fn under_the_top(&self) -> Option<(&str, String)> {
        match self.place.split_first() {
            Some((Step::Key(top), below)) => Some((top, path_of(below))),
            _ => None,
        }
    }

    /// This key as one of the JSON that sits at `keys`, one key inside
    /// another; `None` when it is not inside that JSON.
    pub fn inside(&self, keys: &[&str]) -> Option<Self> {
        let within = self.place.len() > keys.len() && self.place.iter().zip(keys).all(|(step, key)| matches!(step, Step::Key(at) if at == key));
        within.then(|| Self { place: self.place[keys.len()..].to_vec(), times: self.times })
    }
}

fn path_of(steps: &[Step]) -> String {
    let mut path = String::new();
    for step in steps {
        match step {
            Step::Key(key) => crate::decode::push_path_key(&mut path, key),
            Step::Item(index) => path.push_str(&format!("[{index}]")),
        }
    }
    path
}

/// Read `bytes` as JSON, and each key an object in it holds more than
/// once, the object read first first and its keys by name, up to
/// [`crate::MOST_REFUSED`]. The value under such a key is the last one
/// sent, as a `Value` reads it.
pub fn read_noting_repeats(bytes: &[u8]) -> serde_json::Result<(J, Vec<RepeatedKey>)> {
    let repeated = RefCell::new(Vec::new());
    let mut text = serde_json::Deserializer::from_slice(bytes);
    let json = Reading { place: Place::Top, repeated: &repeated }.deserialize(&mut text)?;
    text.end()?;
    let mut found = repeated.into_inner();
    // An object given twice may repeat the same key each time.
    let mut at = 0;
    while at < found.len() {
        if let Some(earlier) = found[..at].iter().position(|one: &RepeatedKey| one.place == found[at].place) {
            let times = found.remove(at).times;
            found[earlier].times = found[earlier].times.max(times);
        } else {
            at += 1;
        }
    }
    Ok((json, found))
}

/// Where the reader is, as links up its own stack: nothing is written out
/// unless a key there is repeated, so JSON that repeats none costs what
/// reading it into a `Value` costs.
#[derive(Clone, Copy)]
enum Place<'a> {
    Top,
    Key(&'a Place<'a>, &'a str),
    Item(&'a Place<'a>, usize),
}

impl Place<'_> {
    fn steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        let mut at = self;
        loop {
            at = match at {
                Place::Top => break,
                Place::Key(above, key) => {
                    steps.push(Step::Key(key.to_string()));
                    above
                }
                Place::Item(above, index) => {
                    steps.push(Step::Item(*index));
                    above
                }
            };
        }
        steps.reverse();
        steps
    }
}

/// Reads the value at `place`.
struct Reading<'a> {
    place: Place<'a>,
    repeated: &'a RefCell<Vec<RepeatedKey>>,
}

impl<'de> DeserializeSeed<'de> for Reading<'_> {
    type Value = J;

    fn deserialize<D: Deserializer<'de>>(self, text: D) -> Result<J, D::Error> {
        text.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Reading<'_> {
    type Value = J;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("any JSON")
    }

    fn visit_unit<E: Error>(self) -> Result<J, E> {
        Ok(J::Null)
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<J, E> {
        Ok(J::Bool(value))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<J, E> {
        Ok(J::from(value))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<J, E> {
        Ok(J::from(value))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<J, E> {
        Ok(Number::from_f64(value).map_or(J::Null, J::Number))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<J, E> {
        Ok(J::String(value.to_string()))
    }

    fn visit_string<E: Error>(self, value: String) -> Result<J, E> {
        Ok(J::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<J, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element_seed(Reading { place: Place::Item(&self.place, list.len()), repeated: self.repeated })? {
            list.push(item);
        }
        Ok(J::Array(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut fields: A) -> Result<J, A::Error> {
        let mut object = Map::new();
        // How many values each repeated key was given beyond its first.
        // Written out once the object ends, once for each key, so text that
        // repeats one key many times is no more work than it is long.
        let mut again: BTreeMap<String, usize> = BTreeMap::new();
        while let Some(key) = fields.next_key::<String>()? {
            let value = fields.next_value_seed(Reading { place: Place::Key(&self.place, &key), repeated: self.repeated })?;
            match object.entry(key) {
                serde_json::map::Entry::Vacant(free) => {
                    free.insert(value);
                }
                serde_json::map::Entry::Occupied(mut held) => {
                    held.insert(value);
                    match again.get_mut(held.key()) {
                        Some(more) => *more += 1,
                        None => {
                            again.insert(held.key().clone(), 1);
                        }
                    }
                }
            }
        }
        let mut repeated = self.repeated.borrow_mut();
        for (key, more) in again {
            if repeated.len() >= crate::MOST_REFUSED {
                break;
            }
            repeated.push(RepeatedKey { place: Place::Key(&self.place, &key).steps(), times: more + 1 });
        }
        Ok(J::Object(object))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repeated(text: &str) -> Vec<(String, usize)> {
        let (_, found) = read_noting_repeats(text.as_bytes()).unwrap_or_else(|error| panic!("`{text}`: {error}"));
        found.iter().map(|key| (key.path(), key.times())).collect()
    }

    #[test]
    fn a_repeated_key_is_named_where_it_sits_at_any_depth() {
        assert_eq!(repeated(r#"{"title": "", "title": "Dup2"}"#), [("title".to_string(), 2)]);
        assert_eq!(repeated(r#"{"a": 1, "a": 2, "b": 3, "a": 4}"#), [("a".to_string(), 3)]);
        assert_eq!(repeated(r#"{"lines": [{"quantity": 1}, {"quantity": 1, "quantity": 2}]}"#), [("lines[1].quantity".to_string(), 2)]);
        assert_eq!(repeated(r#"[{"x": {"y y": 1, "y y": 2}}]"#), [(r#"[0].x["y y"]"#.to_string(), 2)]);
        // One key written two ways is one key.
        assert_eq!(repeated(r#"{"title": 1, "\u0074itle": 2}"#), [("title".to_string(), 2)]);
        // An object given twice that repeats a key each time names it once.
        assert_eq!(repeated(r#"{"a": {"b": 1, "b": 2}, "a": {"b": 1, "b": 2, "b": 3}}"#), [("a.b".to_string(), 3), ("a".to_string(), 2)]);
    }

    #[test]
    fn a_key_in_two_objects_or_in_text_is_not_repeated() {
        for once in [
            r#"{"a": 1, "b": {"a": 1}}"#,
            r#"[{"a": 1}, {"a": 2}]"#,
            r#"{"a": "{\"b\": 1, \"b\": 2}"}"#,
            r#"{"a": 1, "A": 2, "a ": 3}"#,
            "[]",
            "{}",
            "7",
            "null",
        ] {
            assert_eq!(repeated(once), [], "`{once}`");
        }
    }

    /// The value read is the one the JSON reader gives, and text that is
    /// not JSON is refused where it refuses it.
    #[test]
    fn json_is_read_as_the_json_reader_reads_it() {
        for text in [
            r#"{"a": [1, -2, 18446744073709551615, 1.5, -0.0, 1e-500, 18446744073709551617, true, false, null, "\ud83d\ude00\n"], "b": {}, "c": [], "a": 3}"#,
            " 7 ",
            "\"x\"",
            "",
            "{",
            "{\"a\": 1,}",
            "[1 2]",
            "1e400",
            "{} {}",
            "\"\\ud800\"",
            "nul",
        ] {
            let ours = read_noting_repeats(text.as_bytes()).map(|(json, _)| json);
            let theirs = serde_json::from_slice::<J>(text.as_bytes());
            match (ours, theirs) {
                (Ok(ours), Ok(theirs)) => assert_eq!(ours, theirs, "`{text}`"),
                (Err(ours), Err(theirs)) => assert_eq!((ours.line(), ours.column(), ours.classify()), (theirs.line(), theirs.column(), theirs.classify()), "`{text}`"),
                (ours, theirs) => panic!("`{text}`: {ours:?} and {theirs:?}"),
            }
        }
        let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
        assert!(read_noting_repeats(deep.as_bytes()).is_err(), "nesting has the reader's own limit");
    }

    #[test]
    fn text_that_repeats_many_keys_names_only_so_many() {
        let many: Vec<String> = (0..crate::MOST_REFUSED * 3).map(|n| format!(r#""k{n}": 1, "k{n}": 2"#)).collect();
        assert_eq!(repeated(&format!("{{{}}}", many.join(", "))).len(), crate::MOST_REFUSED);
    }

    #[test]
    fn a_repeated_key_is_placed_inside_part_of_what_was_sent() {
        let text = r#"{"params": {"name": "a", "name": "b", "arguments": {"card": {"id": 1, "id": 2}}}, "id": 1, "id": 2}"#;
        let (_, found) = read_noting_repeats(text.as_bytes()).unwrap();
        let inside: Vec<Option<String>> = found.iter().map(|key| key.inside(&["params", "arguments"]).map(|key| key.path())).collect();
        assert_eq!(inside, [Some("card.id".to_string()), None, None]);
        assert_eq!(found[0].under_the_top(), Some(("params", "arguments.card.id".to_string())));
        assert_eq!(found[2].under_the_top(), Some(("id", String::new())));
    }
}
