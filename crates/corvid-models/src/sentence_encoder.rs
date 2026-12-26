//! A sentence-transformers embedding model (embeddings E5): a Hugging Face
//! model folder whose `modules.json` names a pooling module. `minilm.embed(text)`
//! turns a text into the folder's vector, in-process.
//!
//! The folder holds `modules.json`, `config.json`, `tokenizer.json`, the
//! pooling module's `config.json` (as `1_Pooling/config.json`) and the ONNX
//! model (`model.onnx` or `onnx/model.onnx`); `sentence_bert_config.json`
//! too when the export has it. Its identity is the SHA-256 of a manifest of
//! those files.
//!
//! The vector is made as the model was trained: the token vectors pooled by
//! the folder's own pooling (their mean under the attention mask, or the
//! first token's), then normalized when `modules.json` has a `Normalize`
//! module. Any other pooling is refused when the folder is opened, never
//! approximated, and a text longer than the model reads is refused by name,
//! never cut.

use crate::error::ModelError;
use crate::identity::ModelIdentity;
use crate::model_file::ModelFile;
use crate::signature::ModelFormat;
use crate::text_model::{self, TextInput};
use std::path::{Path, PathBuf};

/// How the token vectors become one vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pooling {
    /// The mean of the token vectors the attention mask keeps.
    Mean,
    /// The first token's vector (`[CLS]`).
    FirstToken,
}

/// The sentence-transformers modules a folder lists, as `(path, type)`.
fn modules(folder: &Path) -> Option<Vec<(String, String)>> {
    let text = std::fs::read_to_string(folder.join("modules.json")).ok()?;
    let listed: Vec<serde_json::Value> = serde_json::from_str(&text).ok()?;
    Some(
        listed
            .iter()
            .filter_map(|module| Some((module.get("path")?.as_str()?.to_string(), module.get("type")?.as_str()?.to_string())))
            .collect(),
    )
}

/// Whether the folder is a sentence-transformers model: its `modules.json`
/// names a pooling module. Read by [`ModelFormat::of`].
pub fn is_sentence_encoder_folder(folder: &Path) -> bool {
    modules(folder).is_some_and(|modules| modules.iter().any(|(_, kind)| kind.ends_with("Pooling")))
}

#[derive(Debug)]
#[cfg_attr(not(feature = "tokenizer"), allow(dead_code))]
pub struct SentenceEncoder {
    identity: ModelIdentity,
    folder: PathBuf,
    model: ModelFile,
    #[cfg(feature = "tokenizer")]
    tokenizer: tokenizers::Tokenizer,
    inputs: Vec<TextInput>,
    dimension: u32,
    pooling: Pooling,
    normalize: bool,
    max_length: usize,
}

impl SentenceEncoder {
    /// Open the sentence-transformers folder at `folder`, named `named` in
    /// the program.
    pub fn open(folder: &Path, named: &str) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: named.to_string(), reason };
        if !folder.is_dir() {
            return Err(ModelError::WrongKind { path: named.to_string(), reason: "an embedding model is a model folder".to_string() });
        }
        let listed = modules(folder).ok_or_else(|| invalid("its `modules.json` is not a sentence-transformers module list".to_string()))?;
        let pooling_path = listed
            .iter()
            .find(|(_, kind)| kind.ends_with("Pooling"))
            .map(|(path, _)| path.clone())
            .ok_or_else(|| invalid("its `modules.json` names no pooling module".to_string()))?;
        let normalize = listed.iter().any(|(_, kind)| kind.ends_with("Normalize"));
        let model_place = text_model::model_place(folder)
            .ok_or_else(|| invalid("an embedding model folder holds its ONNX model as `model.onnx` or `onnx/model.onnx`".to_string()))?;
        let pooling_config = format!("{pooling_path}/config.json");
        let mut files = vec!["modules.json", "config.json", "tokenizer.json", pooling_config.as_str(), model_place];
        if folder.join("sentence_bert_config.json").is_file() {
            files.push("sentence_bert_config.json");
        }
        let sha256 = text_model::folder_sha256(folder, &files, named, "embedding model")?;
        let identity = ModelIdentity { path: named.to_string(), format: ModelFormat::SentenceEncoder, sha256 };

        let pooled = text_model::read_json(folder, &pooling_config, named)?;
        let dimension = pooled
            .get("word_embedding_dimension")
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid(format!("its `{pooling_config}` names no `word_embedding_dimension`")))?;
        let mode = |name: &str| pooled.get(name).and_then(serde_json::Value::as_bool).unwrap_or(false);
        let others = ["pooling_mode_max_tokens", "pooling_mode_mean_sqrt_len_tokens", "pooling_mode_weightedmean_tokens", "pooling_mode_lasttoken"];
        if let Some(other) = others.iter().find(|name| mode(name)) {
            return Err(invalid(format!("it pools with `{other}`, and Corvid pools by the mean of the tokens or the first token for now")));
        }
        let pooling = match (mode("pooling_mode_mean_tokens"), mode("pooling_mode_cls_token")) {
            (true, false) => Pooling::Mean,
            (false, true) => Pooling::FirstToken,
            (true, true) => return Err(invalid("it pools two ways at once, which makes a longer vector than one model's".to_string())),
            (false, false) => return Err(invalid(format!("its `{pooling_config}` names no pooling mode"))),
        };
        let config = text_model::read_json(folder, "config.json", named)?;
        let max_length = text_model::read_json(folder, "sentence_bert_config.json", named)
            .ok()
            .and_then(|bert| bert.get("max_seq_length").and_then(serde_json::Value::as_u64))
            .or_else(|| config.get("max_position_embeddings").and_then(serde_json::Value::as_u64))
            .unwrap_or(512) as usize;

        let model = ModelFile::open(&folder.join(model_place), named)?;
        let inputs = text_model::text_inputs(&model, named, "sentence encoder")?;
        Self::with_tokenizer(folder, identity, model, inputs, dimension, pooling, normalize, max_length)
    }

    #[cfg(feature = "tokenizer")]
    #[allow(clippy::too_many_arguments)]
    fn with_tokenizer(
        folder: &Path,
        identity: ModelIdentity,
        model: ModelFile,
        inputs: Vec<TextInput>,
        dimension: u32,
        pooling: Pooling,
        normalize: bool,
        max_length: usize,
    ) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: identity.path.clone(), reason };
        let mut tokenizer = tokenizers::Tokenizer::from_file(folder.join("tokenizer.json"))
            .map_err(|error| invalid(format!("its `tokenizer.json` cannot be read: {error}")))?;
        // The length is checked, never cut: a text is the whole text or refused.
        tokenizer.with_truncation(None).map_err(|error| invalid(format!("its tokenizer cannot be read whole: {error}")))?;
        tokenizer.with_padding(None);
        Ok(SentenceEncoder { identity, folder: folder.to_path_buf(), model, tokenizer, inputs, dimension, pooling, normalize, max_length })
    }

    #[cfg(not(feature = "tokenizer"))]
    #[allow(clippy::too_many_arguments)]
    fn with_tokenizer(
        _folder: &Path,
        identity: ModelIdentity,
        _model: ModelFile,
        _inputs: Vec<TextInput>,
        _dimension: u32,
        _pooling: Pooling,
        _normalize: bool,
        _max_length: usize,
    ) -> Result<Self, ModelError> {
        Err(ModelError::BackendNotBuilt { path: identity.path, format: ModelFormat::SentenceEncoder.name(), feature: ModelFormat::SentenceEncoder.feature() })
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The length of the model's vectors.
    pub fn dimension(&self) -> u32 {
        self.dimension
    }

    pub fn pooling(&self) -> Pooling {
        self.pooling
    }

    pub fn normalizes(&self) -> bool {
        self.normalize
    }

    /// The most tokens the model reads in one text.
    pub fn max_length(&self) -> usize {
        self.max_length
    }

    /// Each text's vector, in their order, `dimension()` long. A text longer
    /// than the model reads is refused, naming its length and the model's.
    #[cfg(feature = "tokenizer")]
    pub fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let failed = |reason: String| ModelError::RunFailed { path: self.identity.path.clone(), reason };
        let encodings = texts
            .iter()
            .map(|text| self.tokenizer.encode(text.as_str(), true))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| failed(format!("a text cannot be tokenized: {error}")))?;
        if let Some(long) = encodings.iter().map(|encoding| encoding.get_ids().len()).find(|length| *length > self.max_length) {
            return Err(failed(format!(
                "a text is {long} tokens, and the model reads at most {}; split it with `text.chunks(size)` and embed each piece",
                self.max_length
            )));
        }
        let (inputs, masks, length) = text_model::batch(&encodings, &self.inputs).map_err(&failed)?;
        let outputs = self.model.run(&inputs)?;
        let output = outputs.first().ok_or_else(|| failed("the model gave no output".to_string()))?;
        let values = text_model::floats(output).map_err(&failed)?;
        let width = self.dimension as usize;
        let batch = texts.len();
        let vectors: Vec<Vec<f32>> = match output.shape.as_slice() {
            // Already one vector per text.
            [b, h] if *b as usize == batch && *h as usize == width => values.chunks(width).map(<[f32]>::to_vec).collect(),
            // A vector per token, pooled here.
            [b, s, h] if *b as usize == batch && *s as usize == length && *h as usize == width => (0..batch)
                .map(|row| {
                    let tokens = &values[row * length * width..(row + 1) * length * width];
                    match self.pooling {
                        Pooling::FirstToken => tokens[..width].to_vec(),
                        Pooling::Mean => {
                            let kept: Vec<usize> = (0..length).filter(|t| masks[row][*t] != 0).collect();
                            let mut sum = vec![0f64; width];
                            for t in &kept {
                                for (d, total) in sum.iter_mut().enumerate() {
                                    *total += f64::from(tokens[t * width + d]);
                                }
                            }
                            let count = kept.len().max(1) as f64;
                            sum.into_iter().map(|total| (total / count) as f32).collect()
                        }
                    }
                })
                .collect(),
            shape => {
                return Err(failed(format!(
                    "the model gave an output of shape {shape:?}, and a model of {width} dimensions gives [texts, {width}] or [texts, tokens, {width}]"
                )))
            }
        };
        vectors
            .into_iter()
            .enumerate()
            .map(|(text, vector)| {
                if vector.iter().any(|value| !value.is_finite()) {
                    return Err(ModelError::NotFinite {
                        path: self.identity.path.clone(),
                        what: format!("a vector for text {} with a value", text + 1),
                    });
                }
                Ok(if self.normalize { normalized(vector) } else { vector })
            })
            .collect()
    }

    #[cfg(not(feature = "tokenizer"))]
    pub fn embed(&self, _texts: &[String]) -> Result<Vec<Vec<f32>>, ModelError> {
        unreachable!("an embedding model cannot be opened without its tokenizer")
    }
}

/// `vector` at length one; a vector of zeros stays zeros.
#[cfg_attr(not(feature = "tokenizer"), allow(dead_code))]
fn normalized(vector: Vec<f32>) -> Vec<f32> {
    let length = vector.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>().sqrt();
    if length == 0.0 {
        return vector;
    }
    vector.into_iter().map(|v| (f64::from(v) / length) as f32).collect()
}
