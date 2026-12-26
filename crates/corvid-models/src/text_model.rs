//! What every Hugging Face text model folder Corvid reads shares (AI
//! breadth B4, embeddings E5): where its ONNX model is, the folder's
//! identity from its files, its inputs matched by name, and a batch of
//! tokenized texts as the padded tensors it takes. The reranker and the
//! sentence encoder both read their folders through this, so they find,
//! name and feed a model the same way.

use crate::error::ModelError;
use crate::model_file::ModelFile;
use sha2::{Digest, Sha256};
use std::path::Path;

/// The ONNX model's place in a folder: at its root, or where
/// sentence-transformers' ONNX export puts it.
pub(crate) const MODEL_PLACES: [&str; 2] = ["model.onnx", "onnx/model.onnx"];

/// The first of [`MODEL_PLACES`] the folder holds.
pub(crate) fn model_place(folder: &Path) -> Option<&'static str> {
    MODEL_PLACES.iter().copied().find(|place| folder.join(place).is_file())
}

/// The SHA-256 of a manifest of `files`, each with its own SHA-256, in the
/// order given: the folder's identity. `kind` names the folder in the
/// message when a file is missing.
pub(crate) fn folder_sha256(folder: &Path, files: &[&str], named: &str, kind: &str) -> Result<String, ModelError> {
    let mut manifest = String::new();
    for file in files {
        let path = folder.join(file);
        if !path.is_file() {
            return Err(ModelError::Invalid {
                path: named.to_string(),
                reason: format!(
                    "a {kind} folder holds {}, and `{file}` is missing",
                    files.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", ")
                ),
            });
        }
        let sha = crate::identity::sha256_of_file(&path)
            .map_err(|error| ModelError::Unreadable { path: format!("{named}/{file}"), reason: error.to_string() })?;
        manifest.push_str(&format!("{sha}  {file}\n"));
    }
    Ok(corvid_hex::encode(&Sha256::digest(manifest.as_bytes())))
}

/// The folder's `config.json`, or why it cannot be read.
pub(crate) fn read_json(folder: &Path, file: &str, named: &str) -> Result<serde_json::Value, ModelError> {
    std::fs::read_to_string(folder.join(file))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| ModelError::Invalid { path: named.to_string(), reason: format!("its `{file}` is not readable JSON") })
}

/// What one model input carries for each tokenized text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextInput {
    Ids,
    Mask,
    Segments,
}

/// Each input `model` takes, in its order, matched by name; any other
/// input, or a model without `input_ids`, is refused.
pub(crate) fn text_inputs(model: &ModelFile, named: &str, kind: &str) -> Result<Vec<TextInput>, ModelError> {
    let invalid = |reason: String| ModelError::Invalid { path: named.to_string(), reason };
    let inputs = model
        .signature()
        .inputs
        .iter()
        .map(|input| match input.name.as_str() {
            "input_ids" => Ok(TextInput::Ids),
            "attention_mask" => Ok(TextInput::Mask),
            "token_type_ids" => Ok(TextInput::Segments),
            other => Err(invalid(format!("its model takes `{other}`, and a {kind} takes `input_ids`, `attention_mask` and `token_type_ids`"))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if !inputs.contains(&TextInput::Ids) {
        return Err(invalid("its model takes no `input_ids`".to_string()));
    }
    Ok(inputs)
}

/// The tensors `inputs` take for a batch of tokenized texts, each padded to
/// the longest with id 0 and a mask of 0, and the attention mask itself,
/// row by row, for pooling.
#[cfg(feature = "tokenizer")]
pub(crate) fn batch(
    encodings: &[tokenizers::Encoding],
    inputs: &[TextInput],
) -> Result<(Vec<crate::tensor::TensorValue>, Vec<Vec<i64>>, usize), String> {
    use crate::tensor::{TensorData, TensorValue};
    let length = encodings.iter().map(|encoding| encoding.get_ids().len()).max().unwrap_or(0);
    let (mut ids, mut mask, mut segments, mut masks) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for encoding in encodings {
        let padding = length - encoding.get_ids().len();
        ids.extend(encoding.get_ids().iter().map(|id| i64::from(*id)).chain(std::iter::repeat_n(0, padding)));
        let row: Vec<i64> = encoding.get_attention_mask().iter().map(|m| i64::from(*m)).chain(std::iter::repeat_n(0, padding)).collect();
        mask.extend(row.iter().copied());
        masks.push(row);
        segments.extend(encoding.get_type_ids().iter().map(|t| i64::from(*t)).chain(std::iter::repeat_n(0, padding)));
    }
    let shape = vec![encodings.len() as u64, length as u64];
    let tensor = |values: &Vec<i64>| TensorValue::new(shape.clone(), TensorData::Int64(values.clone()));
    let tensors = inputs
        .iter()
        .map(|input| match input {
            TextInput::Ids => tensor(&ids),
            TextInput::Mask => tensor(&mask),
            TextInput::Segments => tensor(&segments),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((tensors, masks, length))
}

/// A model output's numbers as `f32`, or why they are not numbers.
#[cfg(feature = "tokenizer")]
pub(crate) fn floats(output: &crate::tensor::TensorValue) -> Result<Vec<f32>, String> {
    use crate::tensor::TensorData;
    match &output.data {
        TensorData::Float32(values) => Ok(values.clone()),
        TensorData::Float64(values) => values.iter().map(|v| crate::tensor::float32_of(*v)).collect(),
        _ => Err("the model's output is not a number".to_string()),
    }
}
