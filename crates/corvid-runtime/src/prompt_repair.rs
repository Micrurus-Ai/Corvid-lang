//! The text a `with repair N` retry sends, written and read back.
//!
//! Both engines write a retry with [`prompt_repair_rendered`], so a
//! recording of a repaired call replays on either. Every record of a call
//! reads a retry back with [`RepairRetry::read`] to match it by what it
//! answers (the prompt's text and the reply that was refused), not by the
//! words that say why the reply was refused, which belong to the release
//! that wrote them: replay and recorded answers through
//! [`RepairRetry::ask_the_same`], a job's journal and a held request's
//! record through [`RepairRetry::answers`]
//! ([proposal](../../../docs/proposals/replay-matches-a-repair-retry-by-what-it-answers.md)).
//!
//! A function-calling prompt's retry is a turn of its conversation, not a
//! text: its feedback turn says the same words ([`prompt_repair_feedback`]),
//! and records compare that turn by what it answers too
//! ([`args_by_what_they_answer`]).
//!
//! The fixed text below is in every trace of a repaired call. If it ever
//! changes, `read` must keep reading the text earlier releases wrote, or
//! their traces stop replaying at the retry; the test
//! `reads_the_retry_text_releases_have_written` holds that.

/// Between the prompt's text and the refused reply.
const BEFORE_REPLY: &str = "\n\nYour previous response was:\n";

/// What refused a reply that a `with repair N` retry asks again for. The
/// retry tells the model this, so it is never told something that did not
/// happen: before this was named, a reply a judge refused was retried with
/// "It failed schema validation".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefusedBy {
    /// The reply did not decode as the prompt's type: its shape, a field's
    /// type, or a field's rule.
    Type,
    /// A `with judged` guard's judge scored the decoded answer below its
    /// floor.
    Judge,
}

impl RefusedBy {
    /// The fixed text around why the reply was refused: what comes between
    /// the refused reply and the reason, and what closes the retry. The
    /// type's words are the ones every release has written since repairs
    /// began, for every refusal, so a retry a judge refused that an earlier
    /// release recorded reads back as `Type`. Nothing matches on the kind.
    const fn wording(self) -> (&'static str, &'static str) {
        match self {
            RefusedBy::Type => ("\n\nIt failed schema validation: ", "\nRespond again, matching the required schema exactly."),
            RefusedBy::Judge => ("\n\nA judge refused it: ", "\nRespond again, with an answer the judge will accept."),
        }
    }
}

/// Every kind, in the order `read` tries their words.
const EVERY_KIND: [RefusedBy; 2] = [RefusedBy::Type, RefusedBy::Judge];

/// The prompt a `with repair N` retry sends: the rendered prompt, the
/// reply that failed, what refused it and why. Both tiers build retries
/// with this, so a recording of a repaired call replays on either.
pub fn prompt_repair_rendered(rendered: &str, failed_reply: &serde_json::Value, refused_by: RefusedBy, feedback: &str) -> String {
    let (before_refusal, closing) = refused_by.wording();
    format!("{rendered}{BEFORE_REPLY}{failed_reply}{before_refusal}{feedback}{closing}")
}

/// What a function-calling prompt's retry tells the model, as the turn
/// after its refused reply in the same conversation: what refused the
/// reply, why, and to answer again. The same words a retry's text carries
/// after the refused reply, so both kinds of retry say one thing.
pub fn prompt_repair_feedback(refused_by: RefusedBy, feedback: &str) -> String {
    let (before_refusal, closing) = refused_by.wording();
    format!("{}{feedback}{closing}", before_refusal.trim_start_matches('\n'))
}

/// Whether `text` is a [`prompt_repair_feedback`] turn, of any kind.
fn is_repair_feedback(text: &str) -> bool {
    EVERY_KIND.into_iter().any(|refused_by| {
        let (before_refusal, closing) = refused_by.wording();
        text.strip_prefix(before_refusal.trim_start_matches('\n')).is_some_and(|rest| rest.ends_with(closing))
    })
}

/// What stands in for a feedback turn when two calls are compared by what
/// they answer: the turn is there, its words are not.
const FEEDBACK_TURN: &str = "repair feedback";

/// A function-calling turn's arguments with each retry's feedback turn put
/// as what it answers, or `None` when they hold none. The refused reply
/// stays, as the assistant turn before it; why it was refused is left out,
/// as [`RepairRetry::ask_the_same`] leaves it out of a retry's text, since
/// its words belong to the release that wrote them. Replay and every
/// record that names a turn by its arguments compare them through this.
pub(crate) fn args_by_what_they_answer(args: &[serde_json::Value]) -> Option<Vec<serde_json::Value>> {
    let mut changed = false;
    let out = args
        .iter()
        .map(|arg| {
            let mut arg = arg.clone();
            if let Some(history) = arg.get_mut("history").and_then(serde_json::Value::as_array_mut) {
                for turn in history {
                    if turn["role"] == "user" && turn["content"].as_str().is_some_and(is_repair_feedback) {
                        turn["content"] = serde_json::Value::String(FEEDBACK_TURN.into());
                        changed = true;
                    }
                }
            }
            arg
        })
        .collect();
    changed.then_some(out)
}

/// A retry's text read back into its parts.
#[derive(Debug, PartialEq)]
pub(crate) struct RepairRetry<'a> {
    /// The prompt's own text, as the first call sent it.
    pub prompt: &'a str,
    /// The reply that was refused.
    pub refused_reply: serde_json::Value,
    /// What the retry says refused it. Replay does not compare it: an
    /// earlier release wrote every retry with the type's words.
    pub refused_by: RefusedBy,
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
        EVERY_KIND.into_iter().find_map(|refused_by| {
            let (before_refusal, closing) = refused_by.wording();
            let body = text.strip_suffix(closing)?;
            body.match_indices(BEFORE_REPLY).find_map(|(at, _)| {
                let prompt = &body[..at];
                let rest = &body[at + BEFORE_REPLY.len()..];
                let reply_end = rest.find('\n')?;
                let refusal = rest[reply_end..].strip_prefix(before_refusal)?;
                let refused_reply = serde_json::from_str(&rest[..reply_end]).ok()?;
                Some(Self { prompt, refused_reply, refused_by, refusal })
            })
        })
    }

    /// Whether a recorded call text and a live one ask the same thing: the
    /// same text, or, when both are retries, retries of the same prompt
    /// text for the same refused reply. Why the reply was refused is not
    /// compared: it follows from the reply and the prompt's type, and its
    /// words belong to the release that wrote them. Every record that
    /// matches a call by its text matches it with this (replay, recorded
    /// answers), each saying what "the same text" and "the same reply"
    /// mean for it; a record that fingerprints a call uses
    /// [`Self::answers`], the same rule in a form that can be hashed.
    pub(crate) fn ask_the_same(
        recorded: &str,
        live: &str,
        same_text: impl Fn(&str, &str) -> bool,
        same_reply: impl Fn(&serde_json::Value, &serde_json::Value) -> bool,
    ) -> bool {
        same_text(recorded, live)
            || match (RepairRetry::read(recorded), RepairRetry::read(live)) {
                (Some(recorded), Some(live)) => same_text(recorded.prompt, live.prompt) && same_reply(&recorded.refused_reply, &live.refused_reply),
                _ => false,
            }
    }

    /// What a retry answers, as a value a record can fingerprint: the
    /// prompt's text and the refused reply, without the words that say why.
    /// `None` for a text that is not a retry, which is fingerprinted as it
    /// is. Two texts [`Self::ask_the_same`] matches with exact comparisons
    /// give the same value.
    pub(crate) fn answers(text: &str) -> Option<serde_json::Value> {
        RepairRetry::read(text).map(|retry| serde_json::json!({ "prompt": retry.prompt, "refused_reply": retry.refused_reply }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_retry_reads_back_into_what_wrote_it() {
        let reply = serde_json::json!({ "name": "Ana", "note": "two\nlines", "age": 969 });
        let text = prompt_repair_rendered("Who is \"the oldest\"", &reply, RefusedBy::Type, "`age`: Write a number between 0 and 150");
        assert_eq!(
            RepairRetry::read(&text),
            Some(RepairRetry {
                prompt: "Who is \"the oldest\"",
                refused_reply: reply,
                refused_by: RefusedBy::Type,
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
        assert_eq!(prompt_repair_rendered(read.prompt, &read.refused_reply, read.refused_by, read.refusal), recorded);
    }

    #[test]
    fn a_prompt_that_quotes_the_marker_is_read_whole() {
        let prompt = "Explain this text:\n\nYour previous response was:\nnot json at all";
        let text = prompt_repair_rendered(prompt, &serde_json::json!(7), RefusedBy::Type, "why");
        let read = RepairRetry::read(&text).expect("reads");
        assert_eq!(read.prompt, prompt);
        assert_eq!(read.refused_reply, serde_json::json!(7));
    }

    #[test]
    fn a_retry_is_the_same_question_whatever_its_refusal_says() {
        let exact = |a: &str, b: &str| a == b;
        let equal = |a: &serde_json::Value, b: &serde_json::Value| a == b;
        let reply = serde_json::json!({ "age": 969 });
        let old = prompt_repair_rendered("Guess", &reply, RefusedBy::Type, "at `age`: expected a number between 0 and 150, found 969");
        let new = prompt_repair_rendered("Guess", &reply, RefusedBy::Type, "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)");
        assert!(RepairRetry::ask_the_same(&old, &new, exact, equal));
        assert_eq!(RepairRetry::answers(&old), RepairRetry::answers(&new));
        assert!(RepairRetry::answers(&old).is_some());

        let other_prompt = prompt_repair_rendered("Guess again", &reply, RefusedBy::Type, "x");
        let other_reply = prompt_repair_rendered("Guess", &serde_json::json!({ "age": 970 }), RefusedBy::Type, "x");
        assert!(!RepairRetry::ask_the_same(&old, &other_prompt, exact, equal));
        assert!(!RepairRetry::ask_the_same(&old, &other_reply, exact, equal));
        assert_ne!(RepairRetry::answers(&old), RepairRetry::answers(&other_prompt));
        assert_ne!(RepairRetry::answers(&old), RepairRetry::answers(&other_reply));

        // A plain prompt is the same question only as the same text.
        assert!(RepairRetry::ask_the_same("Guess", "Guess", exact, equal));
        assert!(!RepairRetry::ask_the_same("Guess", "Guess!", exact, equal));
        assert!(!RepairRetry::ask_the_same("Guess", &old, exact, equal));
        assert_eq!(RepairRetry::answers("Guess"), None);
    }

    #[test]
    fn a_text_that_is_not_a_retry_is_not_read_as_one() {
        assert_eq!(RepairRetry::read("Who is \"the oldest\""), None);
        assert_eq!(RepairRetry::read("A\n\nYour previous response was:\n{not json\n\nIt failed schema validation: x\nRespond again, matching the required schema exactly."), None);
        // A refusal's opening with another kind's closing is not a retry.
        assert_eq!(RepairRetry::read("A\n\nYour previous response was:\n7\n\nA judge refused it: x\nRespond again, matching the required schema exactly."), None);
    }

    /// A function-calling prompt's retry turn says what its text says
    /// after the refused reply, and two turns that differ only in why the
    /// reply was refused answer the same thing.
    #[test]
    fn a_feedback_turn_is_compared_by_what_it_answers() {
        let feedback = prompt_repair_feedback(RefusedBy::Judge, "score 0.10 is below min 0.5");
        assert_eq!(feedback, "A judge refused it: score 0.10 is below min 0.5\nRespond again, with an answer the judge will accept.");
        let reply = serde_json::json!("draft");
        assert!(prompt_repair_rendered("Triage", &reply, RefusedBy::Judge, "score 0.10 is below min 0.5").ends_with(&format!("\n\n{feedback}")));

        let turn = |words: &str| {
            vec![serde_json::json!("order 7"), serde_json::json!({"tools": [], "history": [
                {"role": "assistant", "content": "draft"},
                {"role": "user", "content": prompt_repair_feedback(RefusedBy::Type, words)},
            ]})]
        };
        let old = args_by_what_they_answer(&turn("at `$`: expected a number")).expect("holds a feedback turn");
        let new = args_by_what_they_answer(&turn("`$`: Write a number")).expect("holds a feedback turn");
        assert_eq!(old, new);
        assert_eq!(old[1]["history"][0], serde_json::json!({"role": "assistant", "content": "draft"}), "the refused reply stays");

        let other_reply = {
            let mut args = turn("x");
            args[1]["history"][0]["content"] = serde_json::json!("another draft");
            args_by_what_they_answer(&args).unwrap()
        };
        assert_ne!(old, other_reply);
        // A turn a person or the program wrote is not feedback.
        let plain = vec![serde_json::json!({"history": [{"role": "user", "content": "It failed schema validation: nothing"}]})];
        assert_eq!(args_by_what_they_answer(&plain), None);
    }

    /// A reply a judge refused is retried saying a judge refused it, never
    /// that it failed schema validation, which did not happen.
    #[test]
    fn a_judged_refusal_is_told_as_the_judges() {
        let reply = serde_json::json!({ "title": "Quarterly report", "words": 2 });
        let verdict = "prompt `summarise`: judged guard failed — score 0.80 is below min 0.9 for criteria \"contains no names\"";
        let text = prompt_repair_rendered("Summarise the report", &reply, RefusedBy::Judge, verdict);
        assert_eq!(
            text,
            format!("Summarise the report\n\nYour previous response was:\n{reply}\n\nA judge refused it: {verdict}\nRespond again, with an answer the judge will accept.")
        );
        assert!(!text.contains("schema"), "{text}");
        assert_eq!(
            RepairRetry::read(&text),
            Some(RepairRetry { prompt: "Summarise the report", refused_reply: reply, refused_by: RefusedBy::Judge, refusal: verdict })
        );
    }

    /// The retry for a reply a judge refused, as releases before the kind
    /// was named wrote it: with the type's words. It still reads, and it
    /// asks the same as today's retry, so a trace, a recorded answer or a
    /// job's journal from those releases still matches it.
    #[test]
    fn a_judged_retry_in_the_words_earlier_releases_wrote_still_matches() {
        let recorded = "Summarise the report\n\nYour previous response was:\n{\"title\":\"Quarterly report\",\"words\":2}\n\nIt failed schema validation: prompt `summarise`: judged guard failed — score 0.80 is below min 0.9 for criteria \"contains no names\"\nRespond again, matching the required schema exactly.";
        let read = RepairRetry::read(recorded).expect("the recorded retry reads");
        assert_eq!(read.refused_by, RefusedBy::Type);
        let reply = serde_json::json!({ "title": "Quarterly report", "words": 2 });
        assert_eq!(read.refused_reply, reply);
        let today = prompt_repair_rendered("Summarise the report", &reply, RefusedBy::Judge, read.refusal);
        assert!(RepairRetry::ask_the_same(recorded, &today, |a, b| a == b, |a, b| a == b));
        assert_eq!(RepairRetry::answers(recorded), RepairRetry::answers(&today));
    }
}
