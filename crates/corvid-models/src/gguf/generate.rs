//! Generating an answer (B51 N3b): the prompt's tokens go through the
//! model once, then one token at a time is chosen until the model ends
//! its answer, the context is full, or the declared `max_tokens` is
//! reached, whichever comes first. With no temperature the most likely
//! token is always chosen, so a local model gives the same answer twice.

use super::{Architecture, GgufFile};
use crate::constraint::OutputConstraint;
use crate::device::{compute_device, ComputeDevice};
use crate::error::ModelError;
use candle_core::quantized::gguf_file;
use candle_core::{Device, Tensor};
use candle_transformers::generation::{LogitsProcessor, Sampling};
use candle_transformers::models::{quantized_llama, quantized_qwen2, quantized_qwen3};

/// How an answer is chosen and how long it may be, from the prompt's or
/// model's declarations.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GenerationSettings {
    /// `None` or `0` chooses the most likely token each time.
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    /// The most tokens the answer may have.
    pub max_tokens: Option<u64>,
    /// Seeds sampling, when there is a temperature.
    pub seed: u64,
}

/// Why an answer ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    /// The model gave a token that ends an answer.
    EndToken,
    /// The answer reached the declared `max_tokens`.
    MaxTokens,
    /// Prompt and answer filled the model's context.
    ContextFull,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    pub text: String,
    pub prompt_tokens: u64,
    pub answer_tokens: u64,
    pub stop: StopReason,
    /// Where the answer was computed. Arithmetic on a GPU can round
    /// differently from the CPU, so this says which one answered.
    pub device: ComputeDevice,
}

/// The weights and the device they were read onto.
pub(super) struct Loaded {
    weights: Weights,
    device: Device,
    kind: ComputeDevice,
}

impl std::fmt::Debug for Loaded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} on {}", self.weights, self.kind.name())
    }
}

/// A model's weights, read from its file, holding the attention cache of
/// the answer being generated.
pub(super) enum Weights {
    Llama(quantized_llama::ModelWeights),
    Qwen2(quantized_qwen2::ModelWeights),
    Qwen3(quantized_qwen3::ModelWeights),
    /// Read by llama.cpp, for a model `corvid.toml` runs on it. Its
    /// attention cache is one answer's, made for each answer.
    #[cfg(feature = "llama-cpp")]
    LlamaCpp(super::llama_cpp::LlamaCppModel),
}

impl std::fmt::Debug for Weights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Weights::Llama(_) => "Weights::Llama",
            Weights::Qwen2(_) => "Weights::Qwen2",
            Weights::Qwen3(_) => "Weights::Qwen3",
            #[cfg(feature = "llama-cpp")]
            Weights::LlamaCpp(_) => "Weights::LlamaCpp",
        })
    }
}

impl Weights {
    pub(super) fn read(file: &GgufFile, device: &Device) -> Result<Self, String> {
        #[cfg(feature = "llama-cpp")]
        if file.engine() == super::GgufEngine::LlamaCpp {
            let model = super::llama_cpp::LlamaCppModel::read(file.path())?;
            // Corvid tokenizes; llama.cpp must read the same vocabulary.
            if model.vocabulary_size() != file.vocabulary_size() {
                return Err(format!(
                    "llama.cpp reads {} tokens in its vocabulary and Corvid {}; the file's tokenizer is not one both read the same way",
                    model.vocabulary_size(),
                    file.vocabulary_size()
                ));
            }
            return Ok(Weights::LlamaCpp(model));
        }
        let mut reader = std::fs::File::open(file.path()).map_err(|error| format!("cannot read its weights: {error}"))?;
        let content = gguf_file::Content::read(&mut reader).map_err(|error| error.to_string())?;
        let weights = match file.info().architecture {
            Architecture::Llama => quantized_llama::ModelWeights::from_gguf(content, &mut reader, device).map(Weights::Llama),
            Architecture::Qwen2 => quantized_qwen2::ModelWeights::from_gguf(content, &mut reader, device).map(Weights::Qwen2),
            Architecture::Qwen3 => quantized_qwen3::ModelWeights::from_gguf(content, &mut reader, device).map(Weights::Qwen3),
        };
        weights.map_err(|error| format!("its weights cannot be read: {error}"))
    }

    /// The logits for the token after `tokens`, which start at `position`.
    fn next_logits(&mut self, tokens: &[u32], position: usize, device: &Device) -> Result<Vec<f32>, String> {
        let input = Tensor::new(tokens, device).and_then(|t| t.unsqueeze(0)).map_err(|error| error.to_string())?;
        let logits = match self {
            Weights::Llama(model) => model.forward(&input, position),
            Weights::Qwen2(model) => model.forward(&input, position),
            Weights::Qwen3(model) => model.forward(&input, position),
            #[cfg(feature = "llama-cpp")]
            Weights::LlamaCpp(_) => unreachable!("llama.cpp answers through its own attention cache"),
        };
        logits
            .and_then(|logits| logits.squeeze(0))
            .and_then(|logits| logits.to_dtype(candle_core::DType::F32))
            .and_then(|logits| logits.to_vec1::<f32>())
            .map_err(|error| error.to_string())
    }

    fn start_over(&mut self) {
        match self {
            Weights::Llama(model) => model.clear_kv_cache(),
            // Qwen2's cache starts over at position 0, where every answer starts.
            Weights::Qwen2(_) => {}
            Weights::Qwen3(model) => model.clear_kv_cache(),
            #[cfg(feature = "llama-cpp")]
            Weights::LlamaCpp(_) => {}
        }
    }
}

/// The forward pass of one answer.
enum Forward<'w> {
    Candle(&'w mut Weights),
    #[cfg(feature = "llama-cpp")]
    LlamaCpp(super::llama_cpp::LlamaAnswer<'w>),
}

impl Forward<'_> {
    fn next_logits(&mut self, tokens: &[u32], position: usize, device: &Device) -> Result<Vec<f32>, String> {
        match self {
            Forward::Candle(weights) => weights.next_logits(tokens, position, device),
            #[cfg(feature = "llama-cpp")]
            Forward::LlamaCpp(answer) => answer.next_logits(tokens, position),
        }
    }
}

impl GgufFile {
    /// Answer `prompt`, given as it is (see [`GgufFile::prompt_text`] for
    /// the chat template). The weights are read on the first answer and
    /// kept; one answer is generated at a time.
    pub fn generate(&self, prompt: &str, settings: GenerationSettings) -> Result<Generated, ModelError> {
        self.generate_with(prompt, settings, None, &mut |_| {})
    }

    /// [`Self::generate`] or, with a `constraint`, [`Self::generate_value`],
    /// handing `on_text` the answer's text as it is generated, in pieces
    /// that join to the whole answer's text (typed prompt streams TS-2b).
    /// A piece never ends inside a character: the bytes of a character
    /// split across tokens are held until it is whole.
    pub fn generate_streaming(
        &self,
        prompt: &str,
        settings: GenerationSettings,
        constraint: Option<&OutputConstraint>,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<Generated, ModelError> {
        self.generate_with(prompt, settings, constraint, on_text)
    }

    /// Answer `prompt` with a value `constraint` allows, and nothing else:
    /// at each step only the tokens that keep the answer a valid start of
    /// such a value may be chosen, and the answer ends when the value is
    /// complete. An answer that cannot finish within the context or
    /// `max_tokens` fails, never giving a value cut short.
    pub fn generate_value(
        &self,
        prompt: &str,
        settings: GenerationSettings,
        constraint: &OutputConstraint,
    ) -> Result<Generated, ModelError> {
        self.generate_with(prompt, settings, Some(constraint), &mut |_| {})
    }

    fn generate_with(
        &self,
        prompt: &str,
        settings: GenerationSettings,
        constraint: Option<&OutputConstraint>,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<Generated, ModelError> {
        let failed = |reason: String| ModelError::RunFailed { path: self.identity().path.clone(), reason };
        let prompt_ids = self.encode(prompt)?;
        let context = usize::try_from(self.info().context_length).unwrap_or(usize::MAX);
        if prompt_ids.len() >= context {
            return Err(failed(format!(
                "the prompt is {} tokens, and the model's context holds {context} with room for an answer",
                prompt_ids.len()
            )));
        }
        let mut matcher = match constraint {
            Some(constraint) => Some(constraint.matcher(&self.token_env().map_err(&failed)?).map_err(&failed)?),
            None => None,
        };
        let mut loaded = self.weights.lock().map_err(|_| failed("an earlier answer failed while generating".to_string()))?;
        if loaded.is_none() {
            let (device, mut kind) = compute_device();
            let weights = Weights::read(self, &device).map_err(&failed)?;
            // llama.cpp puts the model on the GPU exactly when the build has
            // `metal`, whatever candle's device is.
            if self.engine() == super::GgufEngine::LlamaCpp {
                kind = if cfg!(all(feature = "metal", target_os = "macos")) { ComputeDevice::Metal } else { ComputeDevice::Cpu };
            }
            *loaded = Some(Loaded { weights, device, kind });
        }
        let Loaded { weights, device, kind } = loaded.as_mut().expect("read above");
        let (device, kind) = (device.clone(), *kind);
        weights.start_over();
        let end_tokens = self.info().end_tokens.clone();
        let mut sampler = LogitsProcessor::from_sampling(settings.seed, sampling(&settings));
        // The forward pass: candle's, through the weights' own cache, or
        // llama.cpp's, through one answer's cache made here.
        let mut forward = match weights {
            #[cfg(feature = "llama-cpp")]
            Weights::LlamaCpp(model) => Forward::LlamaCpp(model.answer(context).map_err(&failed)?),
            candle => Forward::Candle(candle),
        };
        let mut text_so_far = TextSoFar::default();
        let answer = answer_tokens(&prompt_ids, context, &end_tokens, settings.max_tokens, |tokens, position| {
            // The token the model just chose, unless it was the first call.
            if position > 0 {
                text_so_far.add(tokens[0], |ids| self.decode(ids).map_err(|error| error.to_string()), on_text)?;
            }
            let mut logits = forward.next_logits(tokens, position, &device)?;
            if let Some(matcher) = matcher.as_mut() {
                if position > 0 {
                    matcher.consume_token(tokens[0]).map_err(|error| error.to_string())?;
                }
                if matcher.is_stopped() {
                    return Ok(end_tokens[0]);
                }
                allow_only(&mut logits, matcher, &end_tokens)?;
            }
            let logits = Tensor::new(logits.as_slice(), &device).map_err(|error| error.to_string())?;
            sampler.sample(&logits).map_err(|error| error.to_string())
        })
        .map_err(&failed)?;
        if let Some(matcher) = matcher.as_mut() {
            let complete = answer.stop == StopReason::EndToken && matcher.is_accepting().unwrap_or(false);
            if !complete {
                let limit = match answer.stop {
                    StopReason::ContextFull => "the model's context",
                    StopReason::MaxTokens => "its `max_tokens`",
                    StopReason::EndToken => "the model's end",
                };
                let partial = self.decode(&answer.tokens).unwrap_or_default();
                let shown: String = partial.chars().take(80).collect();
                return Err(failed(format!(
                    "the answer did not finish its value within {limit}, after {} tokens: `{shown}`",
                    answer.tokens.len()
                )));
            }
        }
        let text = self.decode(&answer.tokens)?;
        // The last token chosen is never given back to the model, so its
        // text, and any character held whole, is handed on here.
        text_so_far.flush(&text, on_text);
        Ok(Generated {
            text,
            prompt_tokens: prompt_ids.len() as u64,
            answer_tokens: answer.tokens.len() as u64,
            stop: answer.stop,
            device: kind,
        })
    }
}

/// The answer's text handed on as tokens arrive: decoded whole each time,
/// since a token's text can depend on the ones before it, and handed on
/// from where the last piece ended, holding back a character still split
/// across tokens (decoded as U+FFFD until its last byte arrives).
#[derive(Default)]
struct TextSoFar {
    tokens: Vec<u32>,
    handed: usize,
}

impl TextSoFar {
    fn add(
        &mut self,
        token: u32,
        decode: impl Fn(&[u32]) -> Result<String, String>,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        self.tokens.push(token);
        let text = decode(&self.tokens)?;
        let whole = text.trim_end_matches('\u{FFFD}');
        if whole.len() > self.handed && whole.is_char_boundary(self.handed) {
            on_text(&whole[self.handed..]);
            self.handed = whole.len();
        }
        Ok(())
    }

    /// Hand on the rest of the whole answer's `text`.
    fn flush(&mut self, text: &str, on_text: &mut dyn FnMut(&str)) {
        if text.len() > self.handed && text.is_char_boundary(self.handed) {
            on_text(&text[self.handed..]);
            self.handed = text.len();
        }
    }
}

/// Every token the constraint does not allow next set to minus infinity.
/// An ending token is allowed only when the value is complete.
fn allow_only(logits: &mut [f32], matcher: &mut llguidance::Matcher, end_tokens: &[u32]) -> Result<(), String> {
    let mask = matcher.compute_mask().map_err(|error| error.to_string())?;
    let accepting = matcher.is_accepting().map_err(|error| error.to_string())?;
    for (id, logit) in logits.iter_mut().enumerate() {
        let id = id as u32;
        let allowed = if end_tokens.contains(&id) { accepting } else { mask.is_allowed(id) };
        if !allowed {
            *logit = f32::NEG_INFINITY;
        }
    }
    if logits.iter().all(|logit| *logit == f32::NEG_INFINITY) {
        return Err("no token can continue the value".to_string());
    }
    Ok(())
}

fn sampling(settings: &GenerationSettings) -> Sampling {
    match (settings.temperature, settings.top_p) {
        (None, _) => Sampling::ArgMax,
        (Some(temperature), _) if temperature <= 0.0 => Sampling::ArgMax,
        (Some(temperature), Some(p)) => Sampling::TopP { p, temperature },
        (Some(temperature), None) => Sampling::All { temperature },
    }
}

struct Answer {
    tokens: Vec<u32>,
    stop: StopReason,
}

/// The answer's tokens. `next` is given the tokens not yet seen by the
/// model and the position of the first, and gives the token after them.
fn answer_tokens(
    prompt: &[u32],
    context: usize,
    end_tokens: &[u32],
    max_tokens: Option<u64>,
    mut next: impl FnMut(&[u32], usize) -> Result<u32, String>,
) -> Result<Answer, String> {
    let limit = max_tokens.map_or(usize::MAX, |max| usize::try_from(max).unwrap_or(usize::MAX));
    let mut tokens = Vec::new();
    if limit == 0 {
        return Ok(Answer { tokens, stop: StopReason::MaxTokens });
    }
    let mut token = next(prompt, 0)?;
    loop {
        if end_tokens.contains(&token) {
            return Ok(Answer { tokens, stop: StopReason::EndToken });
        }
        tokens.push(token);
        if tokens.len() >= limit {
            return Ok(Answer { tokens, stop: StopReason::MaxTokens });
        }
        let position = prompt.len() + tokens.len() - 1;
        if position + 1 >= context {
            return Ok(Answer { tokens, stop: StopReason::ContextFull });
        }
        token = next(&[token], position)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in model that answers from a script, and records what it was
    /// given, so each way an answer ends is checked exactly.
    fn run(script: &[u32], prompt: &[u32], context: usize, max: Option<u64>) -> (Answer, Vec<(Vec<u32>, usize)>) {
        let mut given = Vec::new();
        let mut script = script.iter().copied();
        let answer = answer_tokens(prompt, context, &[99], max, |tokens, position| {
            given.push((tokens.to_vec(), position));
            Ok(script.next().expect("the script is long enough"))
        })
        .unwrap();
        (answer, given)
    }

    #[test]
    fn an_answer_ends_at_the_end_token_without_it() {
        let (answer, given) = run(&[5, 6, 99], &[1, 2, 3], 100, None);
        assert_eq!((answer.tokens, answer.stop), (vec![5, 6], StopReason::EndToken));
        assert_eq!(given, vec![(vec![1, 2, 3], 0), (vec![5], 3), (vec![6], 4)], "the prompt once, then one token at a time");
    }

    #[test]
    fn an_answer_ends_at_max_tokens() {
        let (answer, _) = run(&[5, 6, 7, 8], &[1], 100, Some(3));
        assert_eq!((answer.tokens, answer.stop), (vec![5, 6, 7], StopReason::MaxTokens));
        let (answer, given) = run(&[], &[1], 100, Some(0));
        assert_eq!((answer.tokens.len(), answer.stop, given.len()), (0, StopReason::MaxTokens, 0));
    }

    #[test]
    fn an_answer_ends_when_the_context_is_full() {
        // A context of 5 holds the 3 prompt tokens and 2 answer tokens.
        let (answer, given) = run(&[5, 6, 7], &[1, 2, 3], 5, None);
        assert_eq!((answer.tokens, answer.stop), (vec![5, 6], StopReason::ContextFull));
        assert_eq!(given.last(), Some(&(vec![5], 3)), "the model never sees more than its context");
    }

    #[test]
    fn no_temperature_chooses_the_most_likely_token() {
        let settings = |temperature, top_p| GenerationSettings { temperature, top_p, max_tokens: None, seed: 0 };
        assert!(matches!(sampling(&settings(None, Some(0.9))), Sampling::ArgMax));
        assert!(matches!(sampling(&settings(Some(0.0), None)), Sampling::ArgMax));
        assert!(matches!(sampling(&settings(Some(0.7), Some(0.9))), Sampling::TopP { .. }));
        assert!(matches!(sampling(&settings(Some(0.7), None)), Sampling::All { .. }));
    }

    /// Text handed on as tokens arrive joins to the whole answer, and a
    /// character whose bytes are split across tokens is handed on whole.
    #[test]
    fn text_is_handed_on_in_pieces_that_join_to_the_answer() {
        // Each token is one byte of "a é b": `é` is two bytes, split.
        let bytes = "a é b".as_bytes().to_vec();
        let decode = |ids: &[u32]| Ok(String::from_utf8_lossy(&ids.iter().map(|id| bytes[*id as usize]).collect::<Vec<u8>>()).into_owned());
        let mut pieces: Vec<String> = Vec::new();
        let mut so_far = TextSoFar::default();
        // The last token is never given back to the model: the flush hands it on.
        for id in 0..bytes.len() as u32 - 1 {
            so_far.add(id, decode, &mut |piece| pieces.push(piece.to_string())).unwrap();
        }
        assert!(pieces.iter().all(|piece| !piece.contains('\u{FFFD}')), "{pieces:?}");
        assert!(pieces.contains(&"é".to_string()), "the split character arrives whole: {pieces:?}");
        so_far.flush("a é b", &mut |piece| pieces.push(piece.to_string()));
        assert_eq!(pieces.concat(), "a é b");
    }
}
