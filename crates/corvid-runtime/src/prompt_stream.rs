//! What a streamed prompt's answer is held to as it arrives: its token
//! limit, its confidence floor, and where its cost is charged. The
//! interpreter and (native streamed prompts NS-2 on) the native stream
//! both put each chunk a provider sends through one meter here, so the
//! two tiers stop a stream at the same chunk for the same reason.

use corvid_decimal::Decimal;

use crate::llm::LlmStreamChunk;

/// The limits a prompt declares for its streamed answer.
#[derive(Debug, Clone, Copy)]
pub struct PromptStreamLimits {
    /// `with max_tokens N`: the answer's tokens so far may not pass it.
    pub max_tokens: Option<u64>,
    /// `with min_confidence X`: no chunk's confidence may fall below it.
    pub min_confidence: Option<f64>,
    /// The prompt's declared confidence, a chunk's own when the model
    /// reports none.
    pub effect_confidence: f64,
    /// The prompt's declared cost, charged once, on the last chunk.
    pub cost: Decimal,
}

/// The tokens of a streamed answer `characters` long when its provider
/// gives no count: four characters to a token, at least one for any
/// text, the estimate the runtime makes for every prompt
/// (`estimate_tokens`). A text stream and a stream of typed items both
/// count with it, so one answer cannot pass one's limit and break the
/// other's.
fn estimated_tokens(characters: u64) -> u64 {
    if characters == 0 {
        0
    } else {
        (characters / 4).max(1)
    }
}

/// One chunk of a streamed answer as the program receives it.
#[derive(Debug, Clone, PartialEq)]
pub struct MeteredChunk {
    pub text: String,
    /// The declared cost on the last chunk, zero on every other, so a
    /// budget checked mid-stream sees the whole cost exactly once.
    pub cost: Decimal,
    pub confidence: f64,
    /// The tokens this chunk added.
    pub tokens: u64,
    /// Whether this is the answer's last chunk.
    pub done: bool,
}

/// Why a stream stops before its answer is complete.
#[derive(Debug, Clone, PartialEq)]
pub enum StreamStop {
    /// The answer passed the prompt's `max_tokens`.
    TokenLimit { limit: u64, used: u64 },
    /// A chunk's confidence fell below the prompt's `min_confidence`.
    ConfidenceFloor { floor: f64, actual: f64 },
}

/// Counts a streamed answer's tokens and applies the prompt's limits to
/// each chunk in turn.
#[derive(Debug, Clone)]
pub struct PromptStreamMeter {
    limits: PromptStreamLimits,
    emitted_tokens: u64,
    characters: u64,
}

impl PromptStreamMeter {
    pub fn new(limits: PromptStreamLimits) -> Self {
        Self { limits, emitted_tokens: 0, characters: 0 }
    }

    /// The next chunk a provider sent, as the program receives it: `None`
    /// for a chunk that carries no text and is not the last, and a
    /// [`StreamStop`] when the answer breaks a limit, after which the
    /// stream delivers nothing more.
    ///
    /// Tokens are counted across the whole answer. A provider's own count
    /// on a chunk is authoritative; without one the answer's characters so
    /// far are estimated at four to a token.
    pub fn take(&mut self, chunk: LlmStreamChunk) -> Result<Option<MeteredChunk>, StreamStop> {
        self.characters = self.characters.saturating_add(chunk.delta.chars().count() as u64);
        let total_tokens = match &chunk.usage {
            Some(usage) => u64::from(usage.completion_tokens),
            None => estimated_tokens(self.characters),
        };
        let tokens = total_tokens.saturating_sub(self.emitted_tokens);
        self.emitted_tokens = total_tokens;
        if let Some(limit) = self.limits.max_tokens {
            if total_tokens > limit {
                return Err(StreamStop::TokenLimit { limit, used: total_tokens });
            }
        }
        let confidence = chunk.confidence.unwrap_or(self.limits.effect_confidence);
        if let Some(floor) = self.limits.min_confidence {
            if confidence < floor {
                return Err(StreamStop::ConfidenceFloor { floor, actual: confidence });
            }
        }
        if chunk.delta.is_empty() && !chunk.done {
            return Ok(None);
        }
        let cost = if chunk.done { self.limits.cost } else { Decimal::ZERO };
        Ok(Some(MeteredChunk { text: chunk.delta, cost, confidence, tokens, done: chunk.done }))
    }
}

/// One item of a typed stream's answer: its JSON, and which item of the
/// answer it is, counted from 1.
#[derive(Debug, Clone, PartialEq)]
pub struct StreamedItem {
    pub json: serde_json::Value,
    pub number: usize,
}

/// Why a stream of typed items stops before its answer is complete.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemStreamStop {
    /// The answer broke one of its prompt's limits.
    Limit(StreamStop),
    /// The answer is not the list of items it was asked for; the reason
    /// follows the prompt's name in the failure.
    Unusable(String),
}

/// Reads a typed stream's answer, `{"items": [...]}`, as it arrives:
/// counts its tokens against the prompt's limit, holds each chunk's
/// confidence to the prompt's floor, and hands over each item the moment
/// its text is complete. The interpreter and the native stream
/// both feed it each chunk a provider sends, so the two tiers yield the
/// same items and stop at the same chunk for the same reason.
///
/// Tokens are counted across the whole answer: a provider's own count on
/// a chunk is authoritative, and without one the answer's characters so
/// far are estimated as a text stream's are ([`estimated_tokens`]).
#[derive(Debug)]
pub struct PromptItemMeter {
    max_tokens: Option<u64>,
    min_confidence: Option<f64>,
    effect_confidence: f64,
    reader: crate::llm::stream_items::StreamItemReader,
    characters: u64,
    tokens: u64,
}

impl PromptItemMeter {
    /// A meter for `limits`. A stream of items charges its cost where its
    /// last item is delivered, which the meter does not see, so
    /// `limits.cost` is not read.
    pub fn new(limits: PromptStreamLimits) -> Self {
        Self {
            max_tokens: limits.max_tokens,
            min_confidence: limits.min_confidence,
            effect_confidence: limits.effect_confidence,
            reader: crate::llm::stream_items::StreamItemReader::new(),
            characters: 0,
            tokens: 0,
        }
    }

    /// The items `chunk` completed, in order. After the items of the
    /// answer's last chunk are delivered, [`Self::finish`] says whether
    /// the answer was whole.
    pub fn take(&mut self, chunk: &LlmStreamChunk) -> Result<Vec<StreamedItem>, ItemStreamStop> {
        self.characters = self.characters.saturating_add(chunk.delta.chars().count() as u64);
        self.tokens = match &chunk.usage {
            Some(usage) => u64::from(usage.completion_tokens),
            None => estimated_tokens(self.characters),
        };
        if let Some(limit) = self.max_tokens.filter(|limit| self.tokens > *limit) {
            return Err(ItemStreamStop::Limit(StreamStop::TokenLimit { limit, used: self.tokens }));
        }
        // A chunk with no confidence of its own has the prompt's.
        let confidence = chunk.confidence.unwrap_or(self.effect_confidence);
        if let Some(floor) = self.min_confidence.filter(|floor| confidence < *floor) {
            return Err(ItemStreamStop::Limit(StreamStop::ConfidenceFloor { floor, actual: confidence }));
        }
        let items = self.reader.feed(&chunk.delta).map_err(|error| ItemStreamStop::Unusable(error.to_string()))?;
        // Each item's own place in the answer, also when one chunk
        // completes several.
        let before = self.reader.read() - items.len();
        Ok(items.into_iter().enumerate().map(|(index, json)| StreamedItem { json, number: before + index + 1 }).collect())
    }

    /// Whether the answer, now ended, held a complete list of items.
    pub fn finish(&self) -> Result<(), ItemStreamStop> {
        self.reader.finish().map_err(|error| ItemStreamStop::Unusable(error.to_string()))
    }

    /// The stop for a provider that ended its stream without marking the
    /// answer's last chunk.
    pub fn ended_early() -> ItemStreamStop {
        ItemStreamStop::Unusable("the answer ended before its list of items did".to_string())
    }

    /// The stop for an item that does not hold a value of the stream's
    /// item type; `problem` is the decoder's.
    pub fn malformed(item: &StreamedItem, problem: &str) -> ItemStreamStop {
        ItemStreamStop::Unusable(format!("item {} of the answer: {problem}", item.number))
    }

    /// The answer's tokens so far.
    pub fn tokens(&self) -> u64 {
        self.tokens
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::TokenUsage;

    fn chunk(delta: &str, done: bool) -> LlmStreamChunk {
        LlmStreamChunk { delta: delta.to_string(), done, usage: None, confidence: None }
    }

    fn limits() -> PromptStreamLimits {
        PromptStreamLimits { max_tokens: None, min_confidence: None, effect_confidence: 0.9, cost: Decimal::from_int(2) }
    }

    /// Tokens are estimated from the text so far and each chunk reports
    /// what it added; the cost rides the last chunk alone; a chunk with no
    /// text that is not the last is not delivered.
    #[test]
    fn tokens_are_counted_across_the_answer_and_the_cost_rides_the_last_chunk() {
        let mut meter = PromptStreamMeter::new(limits());
        let first = meter.take(chunk("abcdefgh", false)).unwrap().unwrap();
        assert_eq!((first.tokens, first.cost, first.confidence, first.done), (2, Decimal::ZERO, 0.9, false));
        assert_eq!(meter.take(chunk("", false)).unwrap(), None);
        let second = meter.take(chunk("ijkl", false)).unwrap().unwrap();
        assert_eq!(second.tokens, 1, "twelve characters are three tokens, two already counted");
        let last = meter.take(chunk("", true)).unwrap().unwrap();
        assert_eq!((last.text.as_str(), last.tokens, last.cost, last.done), ("", 0, Decimal::from_int(2), true));
    }

    /// A provider's own token count replaces the estimate.
    #[test]
    fn a_providers_token_count_is_authoritative() {
        let mut meter = PromptStreamMeter::new(limits());
        meter.take(chunk("abcdefgh", false)).unwrap();
        let mut done = chunk("", true);
        done.usage = Some(TokenUsage { completion_tokens: 7, ..TokenUsage::default() });
        assert_eq!(meter.take(done).unwrap().unwrap().tokens, 5, "seven reported, two already counted");
    }

    /// The token limit is on the whole answer so far, and the confidence
    /// floor on each chunk, a chunk with no confidence of its own taking
    /// the prompt's.
    #[test]
    fn a_stream_stops_at_the_chunk_that_breaks_a_limit() {
        let mut limited = PromptStreamMeter::new(PromptStreamLimits { max_tokens: Some(2), ..limits() });
        assert!(limited.take(chunk("abcdefgh", false)).is_ok());
        assert_eq!(limited.take(chunk("ijkl", false)), Err(StreamStop::TokenLimit { limit: 2, used: 3 }));

        let mut floored = PromptStreamMeter::new(PromptStreamLimits { min_confidence: Some(0.5), ..limits() });
        assert!(floored.take(chunk("sure", false)).is_ok(), "0.9 from the prompt");
        let mut unsure = chunk("hm", false);
        unsure.confidence = Some(0.3);
        assert_eq!(floored.take(unsure), Err(StreamStop::ConfidenceFloor { floor: 0.5, actual: 0.3 }));
    }
    /// A typed stream's items are handed over as their text completes,
    /// each with its own place in the answer, also when one chunk
    /// completes two; the answer is whole only once its list has closed.
    #[test]
    fn typed_items_are_read_as_they_complete() {
        let mut meter = PromptItemMeter::new(limits());
        assert_eq!(meter.take(&chunk("{\"items\": [{\"n\": 1", false)).unwrap(), []);
        assert!(meter.finish().is_err(), "the list has not closed");
        let two = meter.take(&chunk("}, {\"n\": 2}, {\"n\": 3}", false)).unwrap();
        assert_eq!(two.iter().map(|item| item.number).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(two[1].json, serde_json::json!({ "n": 2 }));
        assert_eq!(PromptItemMeter::malformed(&two[1], "not a number"), ItemStreamStop::Unusable("item 2 of the answer: not a number".to_string()));
        assert_eq!(meter.take(&chunk("]}", true)).unwrap(), []);
        assert_eq!(meter.finish(), Ok(()));
    }

    /// A typed stream is held to its token limit and to its confidence
    /// floor as it arrives, as a text stream is.
    #[test]
    fn a_typed_stream_stops_at_the_chunk_that_breaks_a_limit() {
        let mut limited = PromptItemMeter::new(PromptStreamLimits { max_tokens: Some(2), ..limits() });
        assert!(limited.take(&chunk("{\"items\"", false)).is_ok(), "eight characters are two tokens");
        assert_eq!(
            limited.take(&chunk(": [1, 2", false)),
            Err(ItemStreamStop::Limit(StreamStop::TokenLimit { limit: 2, used: 3 }))
        );

        let mut floored = PromptItemMeter::new(PromptStreamLimits { min_confidence: Some(0.5), ..limits() });
        assert!(floored.take(&chunk("{\"items\": [1", false)).is_ok(), "0.9 from the prompt");
        let mut unsure = chunk(", 2", false);
        unsure.confidence = Some(0.3);
        assert_eq!(floored.take(&unsure), Err(ItemStreamStop::Limit(StreamStop::ConfidenceFloor { floor: 0.5, actual: 0.3 })));
    }
}
