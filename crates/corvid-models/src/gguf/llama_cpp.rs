//! GGUF language models run by llama.cpp (Native model inference N5c), for
//! a model `corvid.toml` names under `[models.backends]`. Only the forward
//! pass is llama.cpp's: Corvid tokenizes the prompt, applies the chat
//! template, samples each token and holds the answer to its constraint, so
//! token counts, seeds and typed answers are the same on both backends.

use llama_cpp_2::context::params::LlamaContextParams;
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::LlamaModel;
use llama_cpp_2::token::LlamaToken;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::OnceLock;

/// llama.cpp's backend, started once per process, with its own logging
/// turned off: Corvid reports what happened.
static BACKEND: OnceLock<Result<LlamaBackend, String>> = OnceLock::new();

fn backend() -> Result<&'static LlamaBackend, String> {
    BACKEND
        .get_or_init(|| {
            // llama.cpp's and ggml's own logging, Metal's start-up included,
            // turned off before anything starts.
            llama_cpp_2::send_logs_to_tracing(llama_cpp_2::LogOptions::default().with_logs_enabled(false));
            LlamaBackend::init().map_err(|error| format!("llama.cpp could not start: {error}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

/// A GGUF model's weights, read by llama.cpp.
pub(super) struct LlamaCppModel {
    model: LlamaModel,
}

impl std::fmt::Debug for LlamaCppModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LlamaCppModel")
    }
}

impl LlamaCppModel {
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        // On the GPU only in a corvid built with `metal`, as candle is, so
        // the device a trace reports is the one that ran.
        let params = if cfg!(all(feature = "metal", target_os = "macos")) {
            LlamaModelParams::default()
        } else {
            LlamaModelParams::default().with_n_gpu_layers(0)
        };
        let model = LlamaModel::load_from_file(backend()?, path, &params)
            .map_err(|error| format!("llama.cpp cannot read its weights: {error}"))?;
        Ok(LlamaCppModel { model })
    }

    /// The vocabulary size llama.cpp reads, which must be Corvid's.
    pub(super) fn vocabulary_size(&self) -> usize {
        usize::try_from(self.model.n_vocab()).unwrap_or(0)
    }

    /// One answer's attention cache, holding `context` tokens.
    pub(super) fn answer(&self, context: usize) -> Result<LlamaAnswer<'_>, String> {
        let size = u32::try_from(context).map_err(|_| format!("a context of {context} tokens is too large for llama.cpp"))?;
        let params = LlamaContextParams::default().with_n_ctx(NonZeroU32::new(size)).with_n_batch(size).with_n_ubatch(size.min(512));
        let context = self
            .model
            .new_context(backend()?, params)
            .map_err(|error| format!("llama.cpp cannot hold the answer: {error}"))?;
        Ok(LlamaAnswer { context, batch: LlamaBatch::new(size as usize, 1) })
    }
}

/// The attention cache of one answer.
pub(super) struct LlamaAnswer<'a> {
    context: LlamaContext<'a>,
    batch: LlamaBatch<'a>,
}

impl LlamaAnswer<'_> {
    /// The logits for the token after `tokens`, which start at `position`.
    pub(super) fn next_logits(&mut self, tokens: &[u32], position: usize) -> Result<Vec<f32>, String> {
        self.batch.clear();
        let last = tokens.len().checked_sub(1).ok_or_else(|| "no tokens to read".to_string())?;
        for (index, token) in tokens.iter().enumerate() {
            let id = i32::try_from(*token).map_err(|_| format!("token {token} is out of llama.cpp's range"))?;
            let at = i32::try_from(position + index).map_err(|_| "the answer is too long for llama.cpp".to_string())?;
            self.batch.add(LlamaToken(id), at, &[0], index == last).map_err(|error| error.to_string())?;
        }
        self.context.decode(&mut self.batch).map_err(|error| format!("llama.cpp failed: {error}"))?;
        Ok(self.context.get_logits_ith(self.batch.n_tokens() - 1).to_vec())
    }
}
