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
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The model file's place in the folder: at its root, or where
/// sentence-transformers' ONNX export puts it.
const MODEL_PLACES: [&str; 2] = ["model.onnx", "onnx/model.onnx"];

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
    inputs: Vec<PairInput>,
}

/// What a model input carries for each pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PairInput {
    Ids,
    Mask,
    Segments,
}

impl RerankerModel {
    /// Open the cross-encoder folder at `folder`, named `named` in the
    /// program.
    pub fn open(folder: &Path, named: &str) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: named.to_string(), reason };
        if !folder.is_dir() {
            return Err(ModelError::WrongKind { path: named.to_string(), reason: "a reranker is a model folder".to_string() });
        }
        let model_place = MODEL_PLACES
            .iter()
            .find(|place| folder.join(place).is_file())
            .ok_or_else(|| invalid("a reranker folder holds its ONNX model as `model.onnx` or `onnx/model.onnx`".to_string()))?;
        let files = ["config.json", "tokenizer.json", model_place];
        let mut manifest = String::new();
        for file in files {
            let path = folder.join(file);
            if !path.is_file() {
                return Err(invalid(format!("a reranker folder holds `config.json`, `tokenizer.json` and its ONNX model, and `{file}` is missing")));
            }
            let sha = crate::identity::sha256_of_file(&path)
                .map_err(|error| ModelError::Unreadable { path: format!("{named}/{file}"), reason: error.to_string() })?;
            manifest.push_str(&format!("{sha}  {file}\n"));
        }
        let identity = ModelIdentity { path: named.to_string(), format: ModelFormat::Reranker, sha256: corvid_hex::encode(&Sha256::digest(manifest.as_bytes())) };

        let config: serde_json::Value = std::fs::read_to_string(folder.join("config.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .ok_or_else(|| invalid("its `config.json` is not readable JSON".to_string()))?;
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
        let inputs = model
            .signature()
            .inputs
            .iter()
            .map(|input| match input.name.as_str() {
                "input_ids" => Ok(PairInput::Ids),
                "attention_mask" => Ok(PairInput::Mask),
                "token_type_ids" => Ok(PairInput::Segments),
                other => Err(invalid(format!(
                    "its model takes `{other}`, and a cross-encoder takes `input_ids`, `attention_mask` and `token_type_ids`"
                ))),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !inputs.contains(&PairInput::Ids) {
            return Err(invalid("its model takes no `input_ids`".to_string()));
        }
        Self::with_tokenizer(folder, identity, model, inputs, max_length)
    }

    #[cfg(feature = "tokenizer")]
    fn with_tokenizer(folder: &Path, identity: ModelIdentity, model: ModelFile, inputs: Vec<PairInput>, max_length: usize) -> Result<Self, ModelError> {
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
    fn with_tokenizer(_folder: &Path, identity: ModelIdentity, _model: ModelFile, _inputs: Vec<PairInput>, _max_length: usize) -> Result<Self, ModelError> {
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
        use crate::tensor::{TensorData, TensorValue};
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let failed = |reason: String| ModelError::RunFailed { path: self.identity.path.clone(), reason };
        let encodings = passages
            .iter()
            .map(|passage| self.tokenizer.encode((query, passage.as_str()), true))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| failed(format!("a pair cannot be tokenized: {error}")))?;
        let length = encodings.iter().map(|encoding| encoding.get_ids().len()).max().unwrap_or(0);
        let (mut ids, mut mask, mut segments) = (Vec::new(), Vec::new(), Vec::new());
        for encoding in &encodings {
            let padding = length - encoding.get_ids().len();
            ids.extend(encoding.get_ids().iter().map(|id| i64::from(*id)).chain(std::iter::repeat_n(0, padding)));
            mask.extend(encoding.get_attention_mask().iter().map(|m| i64::from(*m)).chain(std::iter::repeat_n(0, padding)));
            segments.extend(encoding.get_type_ids().iter().map(|t| i64::from(*t)).chain(std::iter::repeat_n(0, padding)));
        }
        let shape = vec![passages.len() as u64, length as u64];
        let tensor = |values: &Vec<i64>| TensorValue::new(shape.clone(), TensorData::Int64(values.clone())).map_err(&failed);
        let inputs = self
            .inputs
            .iter()
            .map(|input| match input {
                PairInput::Ids => tensor(&ids),
                PairInput::Mask => tensor(&mask),
                PairInput::Segments => tensor(&segments),
            })
            .collect::<Result<Vec<_>, _>>()?;
        let outputs = self.model.run(&inputs)?;
        let logits = outputs.first().ok_or_else(|| failed("the model gave no output".to_string()))?;
        let scores: Vec<f32> = match &logits.data {
            TensorData::Float32(values) => values.clone(),
            TensorData::Float64(values) => values.iter().map(|v| *v as f32).collect(),
            _ => return Err(failed("the model's score is not a number".to_string())),
        };
        if scores.len() != passages.len() {
            return Err(failed(format!("the model gave {} scores for {} passages", scores.len(), passages.len())));
        }
        if let Some(bad) = scores.iter().find(|score| !score.is_finite()) {
            return Err(failed(format!("the model gave a score that is not a number: {bad}")));
        }
        Ok(scores)
    }

    #[cfg(not(feature = "tokenizer"))]
    pub fn score(&self, _query: &str, _passages: &[String]) -> Result<Vec<f32>, ModelError> {
        unreachable!("a reranker cannot be opened without its tokenizer")
    }
}
