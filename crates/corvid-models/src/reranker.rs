//! A cross-encoder reranker (AI breadth B4): a Hugging Face model folder
//! that reads a query and a passage together and gives one score for how
//! well the passage answers the query. `ranker.rerank(query, items, text)`
//! scores each item's text with it.
//!
//! The folder is what a sentence-transformers cross-encoder exports:
//! `config.json` naming a `...ForSequenceClassification` architecture with
//! one label, `tokenizer.json`, and the ONNX model, as `model.onnx` or
//! `onnx/model.onnx`. Its identity is the SHA-256 of a manifest of those
//! three files, as a Whisper folder's is.
//!
//! The ONNX model runs through [`ModelFile`], with its inputs matched by
//! name: `input_ids`, `attention_mask` and, when the model takes it,
//! `token_type_ids`. Each pair is tokenized as the model was trained, the
//! query then the passage with the tokenizer's own separators, and only the
//! passage is cut to the model's length, never the query.

use crate::error::ModelError;
use crate::identity::ModelIdentity;
use crate::model_file::ModelFile;
use crate::signature::ModelFormat;
use crate::text_model::{self, TextInput};
use std::path::{Path, PathBuf};

/// Whether the folder's `config.json` describes a cross-encoder: a
/// sequence classifier. Read by [`ModelFormat::of`] to tell the folder
/// from a Whisper one.
pub fn is_reranker_folder(folder: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(folder.join("config.json")) else { return false };
    let Ok(config) = serde_json::from_str::<serde_json::Value>(&text) else { return false };
    config
        .get("architectures")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|names| names.iter().filter_map(serde_json::Value::as_str).any(|name| name.ends_with("ForSequenceClassification")))
}

#[derive(Debug)]
#[cfg_attr(not(feature = "tokenizer"), allow(dead_code))]
pub struct RerankerModel {
    identity: ModelIdentity,
    folder: PathBuf,
    model: ModelFile,
    #[cfg(feature = "tokenizer")]
    tokenizer: tokenizers::Tokenizer,
    /// Each input the model takes, in its order.
    inputs: Vec<TextInput>,
}

impl RerankerModel {
    /// Open the cross-encoder folder at `folder`, named `named` in the
    /// program.
    pub fn open(folder: &Path, named: &str) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: named.to_string(), reason };
        if !folder.is_dir() {
            return Err(ModelError::WrongKind { path: named.to_string(), reason: "a reranker is a model folder".to_string() });
        }
        let model_place = text_model::model_place(folder)
            .ok_or_else(|| invalid("a reranker folder holds its ONNX model as `model.onnx` or `onnx/model.onnx`".to_string()))?;
        let sha256 = text_model::folder_sha256(folder, &["config.json", "tokenizer.json", model_place], named, "reranker")?;
        let identity = ModelIdentity { path: named.to_string(), format: ModelFormat::Reranker, sha256 };
        let config = text_model::read_json(folder, "config.json", named)?;
        if !is_reranker_folder(folder) {
            return Err(invalid("its `config.json` names no `...ForSequenceClassification` architecture, so it is not a cross-encoder".to_string()));
        }
        let labels = config
            .get("id2label")
            .and_then(serde_json::Value::as_object)
            .map(|labels| labels.len())
            .or_else(|| config.get("num_labels").and_then(serde_json::Value::as_u64).map(|n| n as usize))
            .unwrap_or(1);
        if labels != 1 {
            return Err(invalid(format!("it gives {labels} scores per pair, and a reranker gives one")));
        }
        let max_length = config.get("max_position_embeddings").and_then(serde_json::Value::as_u64).unwrap_or(512) as usize;

        let model = ModelFile::open(&folder.join(model_place), named)?;
        let inputs = text_model::text_inputs(&model, named, "cross-encoder")?;
        Self::with_tokenizer(folder, identity, model, inputs, max_length)
    }

    #[cfg(feature = "tokenizer")]
    fn with_tokenizer(folder: &Path, identity: ModelIdentity, model: ModelFile, inputs: Vec<TextInput>, max_length: usize) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: identity.path.clone(), reason };
        let mut tokenizer = tokenizers::Tokenizer::from_file(folder.join("tokenizer.json"))
            .map_err(|error| invalid(format!("its `tokenizer.json` cannot be read: {error}")))?;
        // Only the passage is cut to the model's length, never the query.
        tokenizer
            .with_truncation(Some(tokenizers::TruncationParams {
                max_length,
                strategy: tokenizers::TruncationStrategy::OnlySecond,
                ..Default::default()
            }))
            .map_err(|error| invalid(format!("its tokenizer cannot be set to the model's length: {error}")))?;
        tokenizer.with_padding(None);
        Ok(RerankerModel { identity, folder: folder.to_path_buf(), model, tokenizer, inputs })
    }

    #[cfg(not(feature = "tokenizer"))]
    fn with_tokenizer(_folder: &Path, identity: ModelIdentity, _model: ModelFile, _inputs: Vec<TextInput>, _max_length: usize) -> Result<Self, ModelError> {
        Err(ModelError::BackendNotBuilt { path: identity.path, format: ModelFormat::Reranker.name(), feature: ModelFormat::Reranker.feature() })
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// How well each passage answers `query`: one score per passage, in
    /// their order, higher meaning a better answer. The pairs run as one
    /// batch, each padded to the longest.
    #[cfg(feature = "tokenizer")]
    pub fn score(&self, query: &str, passages: &[String]) -> Result<Vec<f32>, ModelError> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let failed = |reason: String| ModelError::RunFailed { path: self.identity.path.clone(), reason };
        let encodings = passages
            .iter()
            .map(|passage| self.tokenizer.encode((query, passage.as_str()), true))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| failed(format!("a pair cannot be tokenized: {error}")))?;
        let (inputs, _, _) = text_model::batch(&encodings, &self.inputs).map_err(&failed)?;
        let outputs = self.model.run(&inputs)?;
        let logits = outputs.first().ok_or_else(|| failed("the model gave no output".to_string()))?;
        let scores = text_model::floats(logits).map_err(&failed)?;
        if scores.len() != passages.len() {
            return Err(failed(format!("the model gave {} scores for {} passages", scores.len(), passages.len())));
        }
        if let Some(position) = scores.iter().position(|score| !score.is_finite()) {
            return Err(ModelError::NotFinite {
                path: self.identity.path.clone(),
                what: format!("a score ({}) for passage {}", scores[position], position + 1),
            });
        }
        Ok(scores)
    }

    #[cfg(not(feature = "tokenizer"))]
    pub fn score(&self, _query: &str, _passages: &[String]) -> Result<Vec<f32>, ModelError> {
        unreachable!("a reranker cannot be opened without its tokenizer")
    }
}
