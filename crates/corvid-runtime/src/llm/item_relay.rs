//! A hosted provider's streamed answer to a typed stream, passed on as the
//! items Corvid asked for (typed prompt streams TS-3).
//!
//! A `Stream<T>` prompt asks for `{"items": [T, ...]}`. A provider streams
//! that JSON in pieces, sometimes in its own dialect: OpenAI's strict mode
//! asks for a tuple as an object of `item_0`, `item_1`, ..., which its
//! whole-answer path turns back before anything reads the answer. The relay
//! reads the provider's text with the one reader every tier shares
//! ([`StreamItemReader`]), turns each item back the way the whole-answer
//! path does, and passes on `{"items": [` and each item as plain JSON, then
//! `]}` when the answer ends. So a trace, a replay and the interpreter see
//! the same items, in the same form, as a whole answer gives them.

use super::stream_items::{StreamItemReader, ITEMS_KEY};
use super::{LlmChunkStream, LlmStreamChunk};
use crate::errors::RuntimeError;
use serde_json::Value;

/// The item schema of a typed stream's request (`{"items": [T, ...]}`),
/// when the request is one.
pub(crate) fn item_schema(schema: &Value) -> Option<&Value> {
    let required = schema.get("required")?.as_array()?;
    if required.len() != 1 || required[0].as_str() != Some(ITEMS_KEY) {
        return None;
    }
    schema.get("properties")?.get(ITEMS_KEY)?.get("items")
}

/// How a provider's form of one item becomes Corvid's.
pub(crate) type ItemForm = Box<dyn Fn(Value) -> Result<Value, String> + Send>;

/// Reads a provider's streamed items and passes them on in Corvid's form.
pub(crate) struct ItemRelay {
    reader: StreamItemReader,
    form: ItemForm,
    opened: bool,
    passed: usize,
}

impl ItemRelay {
    pub(crate) fn new(form: ItemForm) -> Self {
        ItemRelay { reader: StreamItemReader::new(), form, opened: false, passed: 0 }
    }

    /// The text to pass on for the provider's next piece.
    pub(crate) fn feed(&mut self, piece: &str) -> Result<String, String> {
        let mut out = self.open();
        for item in self.reader.feed(piece).map_err(|error| error.to_string())? {
            let item = (self.form)(item)?;
            if self.passed > 0 {
                out.push_str(", ");
            }
            out.push_str(&item.to_string());
            self.passed += 1;
        }
        Ok(out)
    }

    /// The text that ends the answer, once the provider's has ended whole.
    pub(crate) fn finish(&mut self) -> Result<String, String> {
        self.reader.finish().map_err(|error| error.to_string())?;
        let mut out = self.open();
        out.push_str("]}");
        Ok(out)
    }

    fn open(&mut self) -> String {
        if std::mem::replace(&mut self.opened, true) {
            String::new()
        } else {
            format!("{{\"{ITEMS_KEY}\": [")
        }
    }
}

/// `raw`, a provider's streamed answer text, passed on through an
/// [`ItemRelay`]. A provider's piece that is not a valid part of its list
/// ends the stream with the reason, naming the adapter.
pub(crate) fn relay_items(raw: LlmChunkStream, form: ItemForm, adapter: &'static str) -> LlmChunkStream {
    use futures::StreamExt;
    let failed = move |message: String| RuntimeError::AdapterFailed { adapter: adapter.into(), message };
    let relayed = futures::stream::unfold((raw, ItemRelay::new(form), false), move |(mut raw, mut relay, ended)| async move {
        if ended {
            return None;
        }
        let next = match raw.next().await? {
            Err(error) => Err(error),
            Ok(chunk) => {
                let passed = relay.feed(&chunk.delta).and_then(|mut text| {
                    if chunk.done {
                        text.push_str(&relay.finish()?);
                    }
                    Ok(text)
                });
                passed
                    .map(|delta| LlmStreamChunk { delta, ..chunk })
                    .map_err(|problem| failed(format!("the streamed answer is not a list of items: {problem}")))
            }
        };
        let ended = next.as_ref().map_or(true, |chunk| chunk.done);
        Some((next, (raw, relay, ended)))
    });
    Box::pin(relayed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn relay_whole(pieces: &[&str], form: ItemForm) -> Result<String, String> {
        let mut relay = ItemRelay::new(form);
        let mut out = String::new();
        for piece in pieces {
            out.push_str(&relay.feed(piece)?);
        }
        out.push_str(&relay.finish()?);
        Ok(out)
    }

    #[test]
    fn a_typed_streams_request_has_its_item_schema() {
        let schema = json!({ "type": "object", "properties": { "items": { "type": "array", "items": { "type": "integer" } } }, "required": ["items"] });
        assert_eq!(item_schema(&schema), Some(&json!({ "type": "integer" })));
        assert_eq!(item_schema(&json!({ "type": "object", "properties": { "items": {} }, "required": ["items", "more"] })), None);
        assert_eq!(item_schema(&json!({ "type": "integer" })), None);
    }

    #[test]
    fn items_are_passed_on_in_corvids_form_however_the_answer_is_split() {
        let answer = r#"{"items": [{"item_0": 1, "item_1": "a"}, {"item_0": 2, "item_1": "b"}]}"#;
        let tuple: fn(Value) -> Result<Value, String> = |item| Ok(json!([item["item_0"], item["item_1"]]));
        for cut in 0..answer.len() {
            let relayed = relay_whole(&[&answer[..cut], &answer[cut..]], Box::new(tuple)).unwrap();
            let read: Value = serde_json::from_str(&relayed).unwrap();
            assert_eq!(read, json!({ "items": [[1, "a"], [2, "b"]] }), "split at {cut}");
        }
        assert_eq!(relay_whole(&[r#"{"items": []}"#], Box::new(Ok)).unwrap(), r#"{"items": []}"#);
    }

    #[test]
    fn an_unfinished_or_misshapen_answer_is_refused() {
        assert!(relay_whole(&[r#"{"items": [1, 2"#], Box::new(Ok)).is_err());
        assert!(relay_whole(&[r#"{"answer": 1}"#], Box::new(Ok)).is_err());
        assert!(relay_whole(&[r#"{"items": [1]}"#], Box::new(|_| Err("not an item".into()))).is_err());
    }
}
