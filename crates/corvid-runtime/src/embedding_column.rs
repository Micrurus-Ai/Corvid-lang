//! How an `Embedding<m>` is stored in a table column (embeddings E2b).
//!
//! A vector means something only beside vectors from the model that made
//! it, so each stored value carries that model's identity: the bytes are
//! `CVE1`, the first 16 bytes of the model's identity hash, then the
//! numbers as little-endian 32-bit floats. Reading a value made by another
//! model, or of another length, fails by name instead of searching it as
//! if it were comparable. The identity is the one a trace records for the
//! model's calls ([`model_identity`]).

/// What every stored embedding starts with: the format and its version.
const TAG: &[u8; 4] = b"CVE1";
/// How many bytes of the model's identity hash a stored value carries.
const IDENTITY_BYTES: usize = 16;

/// A declared embedding model's identity: its provider and the provider's
/// id for it, hashed. A trace records it for each `embed` call, and each
/// stored vector carries it, so a changed model diverges on replay and is
/// refused on read.
pub fn model_identity(provider: &str, model_id: &str) -> String {
    corvid_models::embedding_model_identity(provider, model_id)
}

/// The provider name a local embedding model's identity is made under
/// (embeddings E5), with its folder's SHA-256 as the model's id: the same
/// files give the same identity on every machine.
pub const LOCAL_PROVIDER: &str = corvid_models::LOCAL_EMBEDDING_PROVIDER;

/// The identity of the embedding model the program names `model`, a
/// declared model or an imported folder, as its stored vectors carry it.
/// The runtime's registry and the PostgreSQL column comment both read it
/// here, so the identity a column records is the one a search checks.
pub fn ir_embedding_identity(ir: &corvid_ir::IrFile, model: &str) -> Option<String> {
    if let Some(declared) = ir.models.iter().find(|declared| declared.name == model) {
        return Some(model_identity(declared.provider.as_deref()?, declared.provider_model.as_deref()?));
    }
    ir.imports.iter().find_map(|import| match (&import.alias, &import.model) {
        (Some(alias), Some(corvid_models::LoadedModel::Embedder(encoder))) if alias == model => {
            Some(model_identity(LOCAL_PROVIDER, &encoder.identity().sha256))
        }
        _ => None,
    })
}

/// The bytes a column stores for `values`, made by the model whose
/// identity is `identity` (a hex SHA-256).
pub fn encode(identity: &str, values: &[f32]) -> Result<Vec<u8>, String> {
    let prefix = identity_prefix(identity)?;
    let mut bytes = Vec::with_capacity(TAG.len() + IDENTITY_BYTES + values.len() * 4);
    bytes.extend_from_slice(TAG);
    bytes.extend_from_slice(&prefix);
    for value in values {
        if !value.is_finite() {
            return Err("an embedding holds a number that is not finite".to_string());
        }
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    Ok(bytes)
}

/// The numbers a column stored, checked to have been made by the model
/// `model` names (identity `identity`) and to hold `dimension` of them.
pub fn decode(bytes: &[u8], model: &str, identity: &str, dimension: u32) -> Result<Vec<f32>, String> {
    let header = TAG.len() + IDENTITY_BYTES;
    if bytes.len() < header || &bytes[..TAG.len()] != TAG {
        return Err(format!("the stored value is not an embedding Corvid wrote for `{model}`"));
    }
    if bytes[TAG.len()..header] != identity_prefix(identity)? {
        return Err(format!(
            "the stored vector was made by another model than `{model}`, so it is not comparable with `{model}`'s; embed the text again with `{model}`"
        ));
    }
    let numbers = &bytes[header..];
    let expected = dimension as usize * 4;
    if numbers.len() != expected {
        return Err(format!(
            "the stored vector holds {} numbers, and `{model}` declares `embeds: {dimension}`",
            numbers.len() / 4
        ));
    }
    Ok(numbers.chunks_exact(4).map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])).collect())
}

/// Whether two stored vectors were made by the same model: the same tag
/// and model identity.
pub fn same_model(a: &[u8], b: &[u8]) -> bool {
    let header = TAG.len() + IDENTITY_BYTES;
    a.len() >= header && b.len() >= header && a[..header] == b[..header]
}

/// The numbers of a stored vector, without checking its model: for a
/// PostgreSQL column, whose model is checked once on the column
/// (embeddings E3b), not on each value.
pub fn numbers(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let header = TAG.len() + IDENTITY_BYTES;
    if bytes.len() < header || &bytes[..TAG.len()] != TAG || (bytes.len() - header) % 4 != 0 {
        return Err("the value is not an embedding Corvid wrote".to_string());
    }
    Ok(bytes[header..].chunks_exact(4).map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])).collect())
}

/// A vector in pgvector's text form, `[0.5,-0.25,1]`. Each number is
/// written in Rust's shortest form that reads back as the same `f32`, so
/// pgvector's 32-bit floats keep every value exactly.
pub fn vector_text(values: &[f32]) -> String {
    let numbers: Vec<String> = values.iter().map(|value| value.to_string()).collect();
    format!("[{}]", numbers.join(","))
}

/// The numbers of a vector in pgvector's text form, held to `dimension`.
pub fn parse_vector_text(text: &str, model: &str, dimension: u32) -> Result<Vec<f32>, String> {
    let inner = text
        .trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .ok_or_else(|| format!("the stored value `{text}` is not a vector"))?;
    let values = if inner.trim().is_empty() {
        Vec::new()
    } else {
        inner
            .split(',')
            // Read as a 32-bit float directly, so a value `vector_text`
            // wrote reads back exactly; text past its range, `inf` or `NaN`
            // reads as an infinity or NaN, which is refused.
            .map(|number| {
                number
                    .trim()
                    .parse::<f32>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .ok_or_else(|| format!("the stored vector holds `{}`, which is not a finite 32-bit number", number.trim()))
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    if values.len() != dimension as usize {
        return Err(format!("the stored vector holds {} numbers, and `{model}` declares `embeds: {dimension}`", values.len()));
    }
    Ok(values)
}

/// The comment a PostgreSQL embedding column carries: its model's
/// identity, written when the column is created and checked before the
/// program uses the table.
pub fn model_comment(identity: &str) -> String {
    format!("corvid embedding {identity}")
}

/// The model identity a column's comment records, or `None` when it
/// records none.
pub fn comment_identity(comment: &str) -> Option<&str> {
    comment.strip_prefix("corvid embedding ")
}

fn identity_prefix(identity: &str) -> Result<[u8; IDENTITY_BYTES], String> {
    let hex = identity.get(..IDENTITY_BYTES * 2).ok_or_else(|| format!("`{identity}` is not a model identity"))?;
    let mut prefix = [0u8; IDENTITY_BYTES];
    for (index, byte) in prefix.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).map_err(|_| format!("`{identity}` is not a model identity"))?;
    }
    Ok(prefix)
}

/// The column value a vector of the model `model` (identity `identity`)
/// is stored as: its numbers with that identity. The one way a vector is
/// written to a column, whichever engine holds it.
pub fn column_value(model: &str, identity: &str, vector: &corvid_models::TensorValue) -> Result<crate::db::DbValue, String> {
    let corvid_models::TensorData::Float32(values) = &vector.data else {
        return Err(format!("a `{model}` embedding holds numbers that are not 32-bit floats"));
    };
    Ok(crate::db::DbValue::Bytes(encode(identity, values)?))
}

/// The vector a column of the model `model` (identity `identity`,
/// `embeds: dimension`) stored: Corvid's stored form on SQLite, checked
/// against the model, or pgvector's text form on PostgreSQL, whose model
/// was checked on the column. The one way a vector is read back.
pub fn vector_from_column(model: &str, identity: &str, dimension: u32, column: crate::db::DbValue) -> Result<corvid_models::TensorValue, String> {
    let values = match column {
        crate::db::DbValue::Text(text) => parse_vector_text(&text, model, dimension)?,
        crate::db::DbValue::Bytes(bytes) => decode(&bytes, model, identity, dimension)?,
        other => return Err(format!("the database holds {other:?} where a `{model}` embedding belongs")),
    };
    corvid_models::TensorValue::new(vec![u64::from(dimension)], corvid_models::TensorData::Float32(values))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_reads_back_only_for_its_model_and_dimension() {
        let small = model_identity("openai", "text-embedding-3-small");
        let large = model_identity("openai", "text-embedding-3-large");
        let bytes = encode(&small, &[0.5, -0.25, 1.0]).unwrap();
        assert_eq!(bytes.len(), 4 + 16 + 12);
        assert_eq!(decode(&bytes, "text_small", &small, 3).unwrap(), vec![0.5, -0.25, 1.0]);
        let other = decode(&bytes, "text_large", &large, 3).unwrap_err();
        assert!(other.contains("made by another model than `text_large`"), "{other}");
        let short = decode(&bytes, "text_small", &small, 4).unwrap_err();
        assert!(short.contains("holds 3 numbers") && short.contains("`embeds: 4`"), "{short}");
        assert!(decode(b"not one", "text_small", &small, 3).unwrap_err().contains("not an embedding Corvid wrote"));
        assert!(encode(&small, &[f32::NAN]).is_err());
    }

    #[test]
    fn a_stored_vector_past_the_float32_range_is_refused_not_made_infinite() {
        assert_eq!(parse_vector_text("[0.5,-0.25,1e-50]", "m", 3).unwrap(), vec![0.5, -0.25, 0.0]);
        for text in ["[1e39]", "[inf]", "[NaN]"] {
            let err = parse_vector_text(text, "m", 1).unwrap_err();
            assert!(err.contains("not a finite 32-bit number"), "{text}: {err}");
        }
    }
}
