//! A run's answer that is not a stream, in the run's own words: the
//! action's answer as JSON, kept up to [`ANSWER_KEPT_LIMIT_BYTES`].
//!
//! An answer past that is not kept. The run's result then says so, with
//! the answer's size, and gives no part of it, so a reader never takes a
//! cut-off or empty body for the action's answer. A streamed run's result
//! is `streamed_result`'s. Both servers give a run's result through these.

/// The most answer text a run keeps for its result: the same 8 MB a run
/// keeps of a stream's items.
pub const ANSWER_KEPT_LIMIT_BYTES: usize = crate::streamed_result::ITEMS_KEPT_LIMIT_BYTES;

/// The answer of an action, kept while its bytes are read.
#[derive(Debug)]
pub struct KeptAnswer {
    /// `None` once the answer outgrew the limit.
    bytes: Option<Vec<u8>>,
    /// Every byte the answer came to, kept or not.
    size: u64,
}

impl Default for KeptAnswer {
    fn default() -> Self {
        Self::new()
    }
}

impl KeptAnswer {
    pub fn new() -> Self {
        Self { bytes: Some(Vec::new()), size: 0 }
    }

    /// Keep the next part of the answer, unless the answer has outgrown
    /// what a run keeps; its size is counted either way.
    pub fn keep(&mut self, part: &[u8]) {
        self.size += part.len() as u64;
        let Some(bytes) = self.bytes.as_mut() else { return };
        if bytes.len() + part.len() > ANSWER_KEPT_LIMIT_BYTES {
            self.bytes = None;
            return;
        }
        bytes.extend_from_slice(part);
    }

    /// The run's result body: the answer as JSON (or as text, when it is
    /// not JSON), or, past the limit, that it was not kept and its size.
    pub fn finish(self) -> serde_json::Value {
        match self.bytes {
            Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| serde_json::Value::String(String::from_utf8_lossy(&bytes).into_owned())),
            None => serde_json::json!({ "answer_not_kept": answer_not_kept(self.size), "answer_bytes": self.size }),
        }
    }

    /// The run's result body when the answer could not be read to its end:
    /// that it was not kept, and how much of it was read.
    pub fn unread(self) -> serde_json::Value {
        serde_json::json!({ "answer_not_kept": ANSWER_NOT_READ, "answer_bytes_read": self.size })
    }
}

/// What a run's result says when its answer could not be read to its end.
pub const ANSWER_NOT_READ: &str = "the action's answer could not be read to its end, so it is not kept";

/// What a run's result says when its answer, of `size` bytes, outgrew what
/// a run keeps. The size is in megabytes, rounded up to a tenth, so it
/// never reads as no more than the limit.
pub fn answer_not_kept(size: u64) -> String {
    const MB: u64 = 1024 * 1024;
    let tenths = size.saturating_mul(10).div_ceil(MB);
    format!("the action's answer came to {}.{} MB, more than the 8 MB a run keeps, so it is not kept", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn kept(parts: &[&[u8]]) -> serde_json::Value {
        let mut answer = KeptAnswer::new();
        for part in parts {
            answer.keep(part);
        }
        answer.finish()
    }

    #[test]
    fn an_answer_is_kept_as_json_or_as_text() {
        assert_eq!(kept(&[b"{\"n\":", b"2}"]), json!({"n": 2}));
        assert_eq!(kept(&[b"not json"]), json!("not json"));
        assert_eq!(kept(&[]), json!(""), "an empty answer is the action's own");
    }

    #[test]
    fn an_answer_up_to_the_limit_is_kept() {
        let answer = format!("\"{}\"", "x".repeat(ANSWER_KEPT_LIMIT_BYTES - 2));
        assert_eq!(kept(&[answer.as_bytes()]).as_str().map(str::len), Some(ANSWER_KEPT_LIMIT_BYTES - 2));
    }

    #[test]
    fn an_answer_past_the_limit_says_so_with_its_size_and_gives_no_part() {
        let half = vec![b'x'; ANSWER_KEPT_LIMIT_BYTES / 2];
        let result = kept(&[&half, &half, b"!"]);
        let size = ANSWER_KEPT_LIMIT_BYTES as u64 + 1;
        assert_eq!(result, json!({"answer_not_kept": answer_not_kept(size), "answer_bytes": size}));
        // One byte past the limit still reads as more than it.
        assert_eq!(
            answer_not_kept(size),
            "the action's answer came to 8.1 MB, more than the 8 MB a run keeps, so it is not kept"
        );
    }

    #[test]
    fn an_unread_answer_says_so() {
        let mut answer = KeptAnswer::new();
        answer.keep(b"[1,");
        assert_eq!(answer.unread(), json!({"answer_not_kept": ANSWER_NOT_READ, "answer_bytes_read": 3}));
    }

    #[test]
    fn the_message_names_the_limit() {
        assert_eq!(ANSWER_KEPT_LIMIT_BYTES, 8 * 1024 * 1024);
        assert!(answer_not_kept(9 * 1024 * 1024).contains("9.0 MB") && answer_not_kept(0).contains("8 MB"));
    }
}
