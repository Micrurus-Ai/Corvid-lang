//! An imported model file, opened: what the checker types a call against
//! and what the program runs, so both use the same file.

use crate::{GgufFile, ModelFile, ModelIdentity, TokenizerFile, WhisperModel};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum LoadedModel {
    /// A model called with tensors (ONNX).
    Tensors(Arc<ModelFile>),
    /// A tokenizer, used through its [`TokenizerOperation`](crate::TokenizerOperation)s.
    Tokenizer(Arc<TokenizerFile>),
    /// A language model (GGUF), which prompts route to.
    Language(Arc<GgufFile>),
    /// A speech-to-text model (a Whisper folder), used through
    /// `transcribe(audio)`.
    Speech(Arc<WhisperModel>),
}

impl LoadedModel {
    /// The file's path, format and SHA-256.
    pub fn identity(&self) -> &ModelIdentity {
        match self {
            LoadedModel::Tensors(model) => model.identity(),
            LoadedModel::Tokenizer(tokenizer) => tokenizer.identity(),
            LoadedModel::Language(model) => model.identity(),
            LoadedModel::Speech(model) => model.identity(),
        }
    }
}
