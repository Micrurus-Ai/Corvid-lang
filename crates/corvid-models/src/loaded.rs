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
    /// Open the model file at `path`, named `named` in the program, by its
    /// format, on its default engine: the one opener the driver and a
    /// native program both use. A backend `corvid.toml` chooses is applied
    /// by the driver on top of this.
    pub fn open(path: &std::path::Path, named: &str) -> Result<Self, crate::ModelError> {
        use crate::ModelFormat;
        Ok(match ModelFormat::of(path) {
            Some(ModelFormat::Tokenizer) => LoadedModel::Tokenizer(Arc::new(TokenizerFile::open(path, named)?)),
            Some(ModelFormat::Gguf) => LoadedModel::Language(Arc::new(GgufFile::open(path, named)?)),
            Some(ModelFormat::Whisper) => LoadedModel::Speech(Arc::new(WhisperModel::open(path, named)?)),
            Some(ModelFormat::SentenceEncoder) => LoadedModel::Embedder(Arc::new(SentenceEncoder::open(path, named)?)),
            Some(ModelFormat::Reranker) => LoadedModel::Reranker(Arc::new(RerankerModel::open(path, named)?)),
            _ => LoadedModel::Tensors(Arc::new(ModelFile::open(path, named)?)),
        })
    }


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
