//! Generating an answer (B51 N3b): the prompt's tokens go through the
//! model once, then one token at a time is chosen until the model ends
//! its answer, the context is full, or the declared `max_tokens` is
//! reached, whichever comes first. With no temperature the most likely
//! token is always chosen, so a local model gives the same answer twice.

use super::{Architecture, GgufFile};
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

/// What generates a model's answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeDevice {
    Cpu,
    /// The GPU, through Metal on macOS, in a corvid built with `metal`.
    Metal,
}

impl ComputeDevice {
    pub fn name(self) -> &'static str {
        match self {
            ComputeDevice::Cpu => "cpu",
            ComputeDevice::Metal => "metal",
        }
    }
}

/// The GPU through Metal in a corvid built with it, otherwise the CPU. A
/// Mac whose GPU Metal cannot open (a virtual machine without one) answers
/// on the CPU, and each answer says which device it came from.
fn compute_device() -> (Device, ComputeDevice) {
    #[cfg(all(feature = "metal", target_os = "macos"))]
    if let Ok(device) = Device::new_metal(0) {
        return (device, ComputeDevice::Metal);
    }
    (Device::Cpu, ComputeDevice::Cpu)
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
}

impl std::fmt::Debug for Weights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Weights::Llama(_) => "Weights::Llama",
            Weights::Qwen2(_) => "Weights::Qwen2",
            Weights::Qwen3(_) => "Weights::Qwen3",
        })
    }
}

impl Weights {
    pub(super) fn read(file: &GgufFile, device: &Device) -> Result<Self, String> {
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
        }
    }
}

impl GgufFile {
    /// Answer `prompt`, given as it is (see [`GgufFile::prompt_text`] for
    /// the chat template). The weights are read on the first answer and
    /// kept; one answer is generated at a time.
    pub fn generate(&self, prompt: &str, settings: GenerationSettings) -> Result<Generated, ModelError> {
        let failed = |reason: String| ModelError::RunFailed { path: self.identity().path.clone(), reason };
        let prompt_ids = self.encode(prompt)?;
        let context = usize::try_from(self.info().context_length).unwrap_or(usize::MAX);
        if prompt_ids.len() >= context {
            return Err(failed(format!(
                "the prompt is {} tokens, and the model's context holds {context} with room for an answer",
                prompt_ids.len()
            )));
        }
        let mut loaded = self.weights.lock().map_err(|_| failed("an earlier answer failed while generating".to_string()))?;
        if loaded.is_none() {
            let (device, kind) = compute_device();
            let weights = Weights::read(self, &device).map_err(&failed)?;
            *loaded = Some(Loaded { weights, device, kind });
        }
        let Loaded { weights, device, kind } = loaded.as_mut().expect("read above");
        let (device, kind) = (device.clone(), *kind);
        weights.start_over();
        let mut sampler = LogitsProcessor::from_sampling(settings.seed, sampling(&settings));
        let answer = answer_tokens(&prompt_ids, context, &self.info().end_tokens, settings.max_tokens, |tokens, position| {
            let logits = weights.next_logits(tokens, position, &device)?;
            let logits = Tensor::new(logits.as_slice(), &device).map_err(|error| error.to_string())?;
            sampler.sample(&logits).map_err(|error| error.to_string())
        })
        .map_err(failed)?;
        let text = self.decode(&answer.tokens)?;
        Ok(Generated {
            text,
            prompt_tokens: prompt_ids.len() as u64,
            answer_tokens: answer.tokens.len() as u64,
            stop: answer.stop,
            device: kind,
        })
    }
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

    /// The GPU answers when the build has Metal and the Mac can open it;
    /// otherwise the CPU does, and the answer says so.
    #[test]
    fn answers_come_from_metal_when_it_is_built_and_present() {
        let (_, kind) = compute_device();
        #[cfg(all(feature = "metal", target_os = "macos"))]
        assert_eq!(kind == ComputeDevice::Metal, Device::new_metal(0).is_ok());
        #[cfg(not(all(feature = "metal", target_os = "macos")))]
        assert_eq!(kind, ComputeDevice::Cpu);
    }

    #[test]
    fn no_temperature_chooses_the_most_likely_token() {
        let settings = |temperature, top_p| GenerationSettings { temperature, top_p, max_tokens: None, seed: 0 };
        assert!(matches!(sampling(&settings(None, Some(0.9))), Sampling::ArgMax));
        assert!(matches!(sampling(&settings(Some(0.0), None)), Sampling::ArgMax));
        assert!(matches!(sampling(&settings(Some(0.7), Some(0.9))), Sampling::TopP { .. }));
        assert!(matches!(sampling(&settings(Some(0.7), None)), Sampling::All { .. }));
    }
}
