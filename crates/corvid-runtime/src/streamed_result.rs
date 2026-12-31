//! A streamed run's result in its own words
//! (`docs/proposals/a-streamed-runs-result-in-its-own-words.md`): the items
//! a stream sent, as their public JSON, how many, and how it ended, kept
//! while they come.
//!
//! A run keeps its items up to [`ITEMS_KEPT_LIMIT_BYTES`]. Past that it
//! keeps only the count, says so, and gives no partial list, so a reader
//! never takes the first items for all of them. Both servers give a run's
//! result through this.

use crate::activity::StreamEnded;

/// The most item text, as JSON, a run keeps for its result.
pub const ITEMS_KEPT_LIMIT_BYTES: usize = 8 * 1024 * 1024;

/// What a run's result says when its items outgrew what it keeps.
pub const ITEMS_NOT_KEPT: &str = "the items came to more than 8 MB, more than a run keeps, so only their count is kept";

/// The word `ended` holds in a streamed run's result when its stream
/// completed, and when it failed. A built server writes the same words
/// (`run_receipts_template.rs`, filled from these).
pub const ENDED_COMPLETED: &str = "completed";
pub const ENDED_FAILED: &str = "failed";
/// The word for a stream whose caller left. A built server's template never
/// writes it: a cancelled run's result is `run_receipts::cancelled_result`.
pub const ENDED_CANCELLED: &str = "cancelled";

/// Why a run's stream failed when it ended without saying how: its last
/// event was neither the stream's completion nor its failure.
pub const STREAM_ENDED_UNSAID: &str = "the stream ended without saying how";

/// The items of a stream a run keeps, while the stream is sent.
#[derive(Debug, Default)]
pub struct StreamedResult {
    /// `None` once the items outgrew the limit.
    items: Option<Vec<serde_json::Value>>,
    /// The bytes the kept items take as JSON, one separator each.
    bytes: usize,
}

impl StreamedResult {
    pub fn new() -> Self {
        Self { items: Some(Vec::new()), bytes: 0 }
    }

    /// Keep one item sent, as the public JSON its `chunk` event carried,
    /// unless the items have outgrown what a run keeps.
    pub fn keep(&mut self, item: &serde_json::Value) {
        let Some(items) = self.items.as_mut() else { return };
        let encoded = item.to_string().len() + 1;
        if self.bytes + encoded > ITEMS_KEPT_LIMIT_BYTES {
            self.items = None;
            return;
        }
        self.bytes += encoded;
        items.push(item.clone());
    }

    /// The result of a run whose stream ended `ended` after sending
    /// `items_sent` items, the count its record keeps too.
    pub fn finish(self, ended: &StreamEnded, items_sent: u64) -> serde_json::Value {
        let mut result = serde_json::Map::new();
        match self.items {
            Some(items) => {
                result.insert("items".into(), serde_json::Value::Array(items));
            }
            None => {
                result.insert("items_not_kept".into(), ITEMS_NOT_KEPT.into());
            }
        }
        result.insert("items_sent".into(), items_sent.into());
        let (word, detail) = match ended {
            StreamEnded::Completed => (ENDED_COMPLETED, None),
            StreamEnded::Failed { detail } => (ENDED_FAILED, Some(detail.as_str())),
            // A run reads its own stream to its end, so it has no caller to
            // leave; said for completeness, in the record's words.
            StreamEnded::CallerLeft => (ENDED_CANCELLED, Some(crate::activity::CALLER_LEFT)),
        };
        result.insert("ended".into(), word.into());
        if let Some(detail) = detail {
            result.insert("detail".into(), detail.into());
        }
        serde_json::Value::Object(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_completed_stream_keeps_its_items_and_count() {
        let mut kept = StreamedResult::new();
        kept.keep(&json!("a"));
        kept.keep(&json!({"n": 2}));
        assert_eq!(kept.finish(&StreamEnded::Completed, 2), json!({"items": ["a", {"n": 2}], "items_sent": 2, "ended": "completed"}));
    }

    #[test]
    fn a_failed_stream_says_why() {
        let mut kept = StreamedResult::new();
        kept.keep(&json!(1));
        let failed = StreamEnded::Failed { detail: "The model did not answer.".into() };
        assert_eq!(
            kept.finish(&failed, 1),
            json!({"items": [1], "items_sent": 1, "ended": "failed", "detail": "The model did not answer."})
        );
    }

    #[test]
    fn items_past_the_limit_are_not_kept_and_no_partial_list_is_given() {
        let mut kept = StreamedResult::new();
        let large = json!("x".repeat(ITEMS_KEPT_LIMIT_BYTES / 3));
        for _ in 0..4 {
            kept.keep(&large);
        }
        assert!(kept.items.is_none(), "the kept items are let go once they outgrow the limit");
        // Smaller items after the limit do not start a list again.
        kept.keep(&json!("small"));
        assert_eq!(kept.finish(&StreamEnded::Completed, 5), json!({"items_not_kept": ITEMS_NOT_KEPT, "items_sent": 5, "ended": "completed"}));
    }

    #[test]
    fn items_up_to_the_limit_are_kept() {
        let mut kept = StreamedResult::new();
        // Each one-character string is three bytes of JSON and a separator.
        let fits = ITEMS_KEPT_LIMIT_BYTES / 4;
        for _ in 0..fits {
            kept.keep(&json!("x"));
        }
        assert_eq!(kept.items.as_ref().map(Vec::len), Some(fits));
        kept.keep(&json!("x"));
        assert!(kept.items.is_none());
    }

    #[test]
    fn the_message_names_the_limit() {
        assert_eq!(ITEMS_KEPT_LIMIT_BYTES, 8 * 1024 * 1024);
        assert!(ITEMS_NOT_KEPT.contains("8 MB"));
    }
}
