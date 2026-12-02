//! The items of a typed prompt stream, read as its answer arrives (typed
//! prompt streams TS-1). A `Stream<T>` prompt is answered with
//! `{"items": [T, ...]}`; this reader is fed the answer's text in pieces of
//! any size, from a hosted provider's stream or a local model's tokens, and
//! hands back each item the moment its last character arrives. Hosted and
//! local answers, and a replay of either, go through this one reader, so
//! they yield the same items at the same points.
//!
//! It finds where each item starts and ends; `serde_json` reads the item.
//! Only JSON's structural characters are ASCII, and no byte of a
//! multi-byte UTF-8 character is one, so it scans bytes.

/// The key an answer lists its items under. `corvid_prompt_format`
/// builds the request with its own copy, since the runtime does not depend
/// on the type crates; a test in `corvid-vm` holds the two the same.
pub const ITEMS_KEY: &str = "items";

/// Reads `{"items": [...]}` as it arrives.
#[derive(Debug, Default)]
pub struct StreamItemReader {
    text: String,
    /// The next byte of `text` to scan.
    at: usize,
    /// How many objects and arrays are open.
    depth: u32,
    in_string: bool,
    escaped: bool,
    /// Where the string being read starts, for a key at the top level.
    string_start: usize,
    /// The last string read at the top level, a key once `:` follows it.
    last_string: Option<String>,
    /// The top-level key whose value is being read.
    key: Option<String>,
    /// Inside the top-level `items` array.
    in_items: bool,
    /// The `items` array has begun: an answer without one lists nothing.
    saw_items: bool,
    /// Where the item being read starts, and whether it is an object or
    /// array (which ends at its closing bracket) or a scalar (which ends
    /// at the `,` or `]` after it).
    item: Option<(usize, bool)>,
    /// How many items have been handed back.
    read: usize,
    /// The top-level object has closed.
    closed: bool,
}

/// Why an answer's items could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamItemError {
    /// The item, counting from 0, that failed, or the count read so far.
    pub item: usize,
    pub problem: String,
}

impl std::fmt::Display for StreamItemError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "item {} of the answer: {}", self.item + 1, self.problem)
    }
}

impl StreamItemReader {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add the next piece of the answer and return the items it completed,
    /// in order.
    pub fn feed(&mut self, piece: &str) -> Result<Vec<serde_json::Value>, StreamItemError> {
        self.text.push_str(piece);
        let mut items = Vec::new();
        while self.at < self.text.len() {
            let at = self.at;
            let byte = self.text.as_bytes()[at];
            self.at += 1;
            if self.closed {
                if !byte.is_ascii_whitespace() {
                    return Err(self.error("text follows the end of the answer"));
                }
                continue;
            }
            if self.in_string {
                if self.escaped {
                    self.escaped = false;
                } else if byte == b'\\' {
                    self.escaped = true;
                } else if byte == b'"' {
                    self.in_string = false;
                    if self.depth == 1 {
                        self.last_string = Some(self.text[self.string_start + 1..at].to_string());
                    }
                }
                continue;
            }
            let item_level = self.in_items && self.depth == 2;
            match byte {
                b'"' => {
                    self.in_string = true;
                    self.string_start = at;
                    if item_level && self.item.is_none() {
                        self.item = Some((at, false));
                    }
                }
                b'{' | b'[' => {
                    if self.depth == 0 && byte == b'[' {
                        return Err(self.error("the answer is a list, not an object holding `items`"));
                    }
                    if item_level && self.item.is_none() {
                        self.item = Some((at, true));
                    }
                    self.depth += 1;
                    if self.depth == 2 && byte == b'[' && self.key.as_deref() == Some(ITEMS_KEY) {
                        self.in_items = true;
                        self.saw_items = true;
                    }
                }
                b'}' | b']' => {
                    if item_level {
                        if let Some((start, false)) = self.item {
                            items.push(self.item_at(start, at)?);
                        }
                    }
                    self.depth = self.depth.checked_sub(1).ok_or_else(|| self.error("a bracket closes nothing"))?;
                    if self.in_items && self.depth == 2 {
                        if let Some((start, true)) = self.item {
                            items.push(self.item_at(start, at + 1)?);
                        }
                    }
                    if self.depth == 1 && byte == b']' {
                        self.in_items = false;
                    }
                    if self.depth == 0 {
                        self.closed = true;
                    }
                }
                b',' => {
                    if item_level {
                        if let Some((start, false)) = self.item {
                            items.push(self.item_at(start, at)?);
                        }
                    }
                }
                b':' if self.depth == 1 => self.key = self.last_string.take(),
                byte if byte.is_ascii_whitespace() => {}
                _ => {
                    if item_level && self.item.is_none() {
                        self.item = Some((at, false));
                    }
                }
            }
        }
        Ok(items)
    }

    /// The answer has ended: whether it held a complete object.
    pub fn finish(&self) -> Result<(), StreamItemError> {
        if self.closed && self.saw_items {
            Ok(())
        } else if self.closed {
            Err(self.error("the answer holds no `items` list"))
        } else if self.text.trim().is_empty() {
            Err(self.error("the answer is empty"))
        } else {
            Err(self.error("the answer ended before its items were complete"))
        }
    }

    /// How many items have been read.
    pub fn read(&self) -> usize {
        self.read
    }

    fn item_at(&mut self, start: usize, end: usize) -> Result<serde_json::Value, StreamItemError> {
        let value = serde_json::from_str(self.text[start..end].trim())
            .map_err(|problem| self.error(&format!("it is not JSON: {problem}")))?;
        self.item = None;
        self.read += 1;
        Ok(value)
    }

    fn error(&self, problem: &str) -> StreamItemError {
        StreamItemError { item: self.read, problem: problem.to_string() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read_whole(text: &str) -> Result<Vec<serde_json::Value>, StreamItemError> {
        let mut reader = StreamItemReader::new();
        let items = reader.feed(text)?;
        reader.finish()?;
        Ok(items)
    }

    /// Every kind of item a Corvid type answers with, including text that
    /// holds brackets, commas, quotes and other scripts.
    const ANSWER: &str = r#" {"items": [
        {"line": 3, "message": "a ] and a , and a \"quote\" in {braces}", "tags": ["x", "y"]},
        42, -1.5e3, true, false, null, "plain, text ] here", "naïve 日本語 🙂",
        [1, [2, {"three": [3]}]], {}, [],
        {"nested": {"deeper": {"deepest": "\\"}}}
    ]} "#;

    fn expected() -> Vec<serde_json::Value> {
        vec![
            json!({"line": 3, "message": "a ] and a , and a \"quote\" in {braces}", "tags": ["x", "y"]}),
            json!(42), json!(-1.5e3), json!(true), json!(false), json!(null),
            json!("plain, text ] here"), json!("naïve 日本語 🙂"),
            json!([1, [2, {"three": [3]}]]), json!({}), json!([]),
            json!({"nested": {"deeper": {"deepest": "\\"}}}),
        ]
    }

    #[test]
    fn every_kind_of_item_is_read() {
        assert_eq!(read_whole(ANSWER).unwrap(), expected());
    }

    /// Split at every character boundary, in two pieces and one character at
    /// a time, the reader yields the same items, each as soon as its last
    /// character arrives.
    #[test]
    fn items_are_the_same_however_the_answer_is_split() {
        let boundaries: Vec<usize> = ANSWER.char_indices().map(|(i, _)| i).chain([ANSWER.len()]).collect();
        for &cut in &boundaries {
            let mut reader = StreamItemReader::new();
            let mut items = reader.feed(&ANSWER[..cut]).unwrap();
            items.extend(reader.feed(&ANSWER[cut..]).unwrap());
            reader.finish().unwrap();
            assert_eq!(items, expected(), "split at {cut}");
        }
        let mut reader = StreamItemReader::new();
        let mut items = Vec::new();
        for (index, ch) in ANSWER.char_indices() {
            let got = reader.feed(&ch.to_string()).unwrap();
            for item in &got {
                // An object or array item is yielded at its closing bracket.
                if item.is_object() || item.is_array() {
                    assert!(matches!(ch, '}' | ']'), "{item} yielded at {ch:?} ({index})");
                }
            }
            items.extend(got);
        }
        reader.finish().unwrap();
        assert_eq!(items, expected());
    }

    #[test]
    fn an_object_item_is_yielded_before_the_rest_arrives() {
        let mut reader = StreamItemReader::new();
        assert_eq!(reader.feed(r#"{"items": [{"line": 1}"#).unwrap(), vec![json!({"line": 1})]);
        assert_eq!(reader.feed(r#", {"line": 2}"#).unwrap(), vec![json!({"line": 2})]);
        assert_eq!(reader.feed("]}").unwrap(), Vec::<serde_json::Value>::new());
        reader.finish().unwrap();
        assert_eq!(reader.read(), 2);
    }

    #[test]
    fn no_items_is_an_empty_stream() {
        assert_eq!(read_whole(r#"{"items": []}"#).unwrap(), Vec::<serde_json::Value>::new());
    }

    #[test]
    fn an_answer_that_is_not_complete_fails_by_name() {
        let mut reader = StreamItemReader::new();
        assert_eq!(reader.feed(r#"{"items": [1, 2"#).unwrap(), vec![json!(1)]);
        let error = reader.finish().unwrap_err();
        assert_eq!(error.item, 1);
        assert!(error.problem.contains("ended before"), "{error}");
        assert!(StreamItemReader::new().finish().unwrap_err().problem.contains("empty"));
    }

    #[test]
    fn a_malformed_item_fails_where_it_is() {
        let error = read_whole(r#"{"items": [1, tru, 3]}"#).unwrap_err();
        assert_eq!(error.item, 1);
        assert!(error.to_string().starts_with("item 2 of the answer: it is not JSON"), "{error}");
        assert!(read_whole(r#"[1, 2]"#).unwrap_err().problem.contains("a list, not an object"));
        assert!(read_whole(r#"{"items": [1]} extra"#).unwrap_err().problem.contains("follows the end"));
    }

    /// Only the `items` array's elements are items; another key's value,
    /// should a model add one, is not.
    #[test]
    fn only_the_items_key_holds_items() {
        assert_eq!(read_whole(r#"{"note": [9, 9], "items": [1], "after": {"x": [8]}}"#).unwrap(), vec![json!(1)]);
    }

    #[test]
    fn an_object_without_an_items_list_is_refused() {
        let error = read_whole(r#"{"line": 3, "message": "unused"}"#).unwrap_err();
        assert!(error.problem.contains("no `items` list"), "{error}");
        assert!(read_whole(r#"{"items": 3}"#).unwrap_err().problem.contains("no `items` list"));
    }
}
