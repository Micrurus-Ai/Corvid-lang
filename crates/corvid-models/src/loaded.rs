//! An imported model file, opened: what the checker types a call against
//! and what the program runs, so both use the same file.

use crate::{GgufFile, ModelFile, ModelIdentity, RerankerModel, SentenceEncoder, TokenizerFile, WhisperModel};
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
    /// A cross-encoder (a model folder), used through
    /// `rerank(query, items, text)` (AI breadth B4).
    Reranker(Arc<RerankerModel>),
    /// A sentence-transformers embedding model (a model folder), used
    /// through `embed(text)` and named by `Embedding<model>` (embeddings E5).
    Embedder(Arc<SentenceEncoder>),
}

impl LoadedModel {
    /// The file's path, format and SHA-256.
    pub fn identity(&self) -> &ModelIdentity {
        match self {
            LoadedModel::Tensors(model) => model.identity(),
            LoadedModel::Tokenizer(tokenizer) => tokenizer.identity(),
            LoadedModel::Language(model) => model.identity(),
            LoadedModel::Speech(model) => model.identity(),
            LoadedModel::Reranker(model) => model.identity(),
            LoadedModel::Embedder(model) => model.identity(),
        }
    }
}
