//! The text a `with repair N` retry sends, written and read back.
//!
//! Both engines write a retry with [`prompt_repair_rendered`], so a
//! recording of a repaired call replays on either. Replay reads a retry
//! back with [`RepairRetry::read`] to match it by what it answers (the
//! prompt's text and the reply that was refused), not by the words that
//! say why the reply was refused, which belong to the release that wrote
//! them ([proposal](../../../docs/proposals/replay-matches-a-repair-retry-by-what-it-answers.md)).
//!
//! The fixed text below is in every trace of a repaired call. If it ever
//! changes, `read` must keep reading the text earlier releases wrote, or
//! their traces stop replaying at the retry; the test
//! `reads_the_retry_text_releases_have_written` holds that.

/// Between the prompt's text and the refused reply.
const BEFORE_REPLY: &str = "\n\nYour previous response was:\n";
/// Between the refused reply and why it was refused.
const BEFORE_REFUSAL: &str = "\n\nIt failed schema validation: ";
/// After why it was refused.
const CLOSING: &str = "\nRespond again, matching the required schema exactly.";

/// The prompt a `with repair N` retry sends: the rendered prompt, the
/// reply that failed and why. Both tiers build retries with this, so a
/// recording of a repaired call replays on either.
pub fn prompt_repair_rendered(rendered: &str, failed_reply: &serde_json::Value, feedback: &str) -> String {
    format!("{rendered}{BEFORE_REPLY}{failed_reply}{BEFORE_REFUSAL}{feedback}{CLOSING}")
}

/// A retry's text read back into its parts.
#[derive(Debug, PartialEq)]
pub(crate) struct RepairRetry<'a> {
    /// The prompt's own text, as the first call sent it.
    pub prompt: &'a str,
    /// The reply that was refused.
    pub refused_reply: serde_json::Value,
    /// The words that said why. Replay does not compare them.
    pub refusal: &'a str,
}

impl<'a> RepairRetry<'a> {
    /// `text` read as a retry, or `None` when it is not one. The refused
    /// reply is compact JSON, which never holds a raw line break, so it
    /// ends at the first one. The prompt's text is everything before the
    /// first marker whose remainder reads as a reply and a refusal, so a
    /// prompt that itself quotes the marker is still read right.
    pub(crate) fn read(text: &'a str) -> Option<Self> {
        let body = text.strip_suffix(CLOSING)?;
        body.match_indices(BEFORE_REPLY).find_map(|(at, _)| {
            let prompt = &body[..at];
            let rest = &body[at + BEFORE_REPLY.len()..];
            let reply_end = rest.find('\n')?;
            let refusal = rest[reply_end..].strip_prefix(BEFORE_REFUSAL)?;
            let refused_reply = serde_json::from_str(&rest[..reply_end]).ok()?;
            Some(Self { prompt, refused_reply, refusal })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retry_reads_back_into_what_wrote_it() {
        let reply = serde_json::json!({ "name": "Ana", "note": "two\nlines", "age": 969 });
        let text = prompt_repair_rendered("Who is \"the oldest\"", &reply, "`age`: Write a number between 0 and 150");
        assert_eq!(
            RepairRetry::read(&text),
            Some(RepairRetry {
                prompt: "Who is \"the oldest\"",
                refused_reply: reply,
                refusal: "`age`: Write a number between 0 and 150",
            })
        );
    }

    /// The text releases up to now have written for a retry, held as a
    /// literal so a change to the fixed text cannot pass unnoticed.
    #[test]
    fn reads_the_retry_text_releases_have_written() {
        let recorded = "Score \"great\"\n\nYour previous response was:\n\"very good\"\n\nIt failed schema validation: prompt `score`: at `$`: expected an integer, found a string\nRespond again, matching the required schema exactly.";
        let read = RepairRetry::read(recorded).expect("the recorded retry reads");
        assert_eq!(read.prompt, "Score \"great\"");
        assert_eq!(read.refused_reply, serde_json::json!("very good"));
        assert_eq!(read.refusal, "prompt `score`: at `$`: expected an integer, found a string");
        assert_eq!(prompt_repair_rendered(read.prompt, &read.refused_reply, read.refusal), recorded);
    }

    #[test]
    fn a_prompt_that_quotes_the_marker_is_read_whole() {
        let prompt = "Explain this text:\n\nYour previous response was:\nnot json at all";
        let text = prompt_repair_rendered(prompt, &serde_json::json!(7), "why");
        let read = RepairRetry::read(&text).expect("reads");
        assert_eq!(read.prompt, prompt);
        assert_eq!(read.refused_reply, serde_json::json!(7));
    }

    #[test]
    fn a_text_that_is_not_a_retry_is_not_read_as_one() {
        assert_eq!(RepairRetry::read("Who is \"the oldest\""), None);
        assert_eq!(RepairRetry::read("A\n\nYour previous response was:\n{not json\n\nIt failed schema validation: x\nRespond again, matching the required schema exactly."), None);
    }
}
