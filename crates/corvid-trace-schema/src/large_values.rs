//! Large values kept beside the trace (large values LV-1).
//!
//! A run's trace holds every value the run took and returned, so replay
//! can answer from it, and a generated image or recording is a long base64
//! string. At the one place a trace line is written, any JSON string longer
//! than [`LARGE_VALUE_BYTES`] is stored once in `<run>.values/<sha256>`
//! beside the trace file, and the line holds a reference:
//! `{"$corvid_value": "sha256:<hex>", "length": <n>}`. At the one place a
//! line is read, the reference is replaced by the value, after its hash is
//! checked. Everything between, replay's exact matching included, sees the
//! values the run had.
//!
//! A program value that is itself shaped like a reference, or like the
//! escape, is written wrapped as `{"$corvid_literal": ...}` and unwrapped
//! on reading, so nothing reads back as other than what was written.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The length, in bytes of JSON string text, above which a value is kept
/// beside the trace instead of in its line.
pub const LARGE_VALUE_BYTES: usize = 64 * 1024;

const REFERENCE: &str = "$corvid_value";
const LENGTH: &str = "length";
const LITERAL: &str = "$corvid_literal";

/// The directory holding the large values of the trace at `trace`:
/// `runs/abc.jsonl` keeps them in `runs/abc.values/`.
pub fn values_dir(trace: &Path) -> PathBuf {
    trace.with_extension("values")
}

/// Whether `map` has the shape a reference or the escape has, so a program
/// value of that shape must be escaped.
fn reserved(map: &Map<String, Value>) -> bool {
    (map.len() == 2 && map.contains_key(REFERENCE) && map.contains_key(LENGTH)) || (map.len() == 1 && map.contains_key(LITERAL))
}

/// `value` with each string longer than [`LARGE_VALUE_BYTES`] stored in
/// `dir` and replaced by its reference, and each reserved shape escaped.
pub fn keep_large_values_beside(value: Value, dir: &Path) -> std::io::Result<Value> {
    Ok(match value {
        Value::String(text) if text.len() > LARGE_VALUE_BYTES => {
            let hash = corvid_hex::encode(&Sha256::digest(text.as_bytes()));
            let path = dir.join(&hash);
            if !path.exists() {
                std::fs::create_dir_all(dir)?;
                // Written under a temporary name and renamed, so a reader
                // never sees half a value.
                let partial = dir.join(format!("{hash}.partial"));
                std::fs::write(&partial, text.as_bytes())?;
                std::fs::rename(&partial, &path)?;
            }
            let mut reference = Map::new();
            reference.insert(REFERENCE.into(), Value::String(format!("sha256:{hash}")));
            reference.insert(LENGTH.into(), Value::from(text.len()));
            Value::Object(reference)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|item| keep_large_values_beside(item, dir)).collect::<Result<_, _>>()?),
        Value::Object(map) => {
            let escape = reserved(&map);
            let mut kept = Map::new();
            for (key, item) in map {
                kept.insert(key, keep_large_values_beside(item, dir)?);
            }
            if escape {
                let mut literal = Map::new();
                literal.insert(LITERAL.into(), Value::Object(kept));
                Value::Object(literal)
            } else {
                Value::Object(kept)
            }
        }
        other => other,
    })
}

/// `value` with each reference replaced by the value kept in `dir`, its
/// hash and length checked, and each escape unwrapped.
pub fn read_large_values_from(value: Value, dir: &Path) -> Result<Value, String> {
    Ok(match value {
        Value::Array(items) => Value::Array(items.into_iter().map(|item| read_large_values_from(item, dir)).collect::<Result<_, _>>()?),
        Value::Object(mut map) if reserved(&map) && map.contains_key(LITERAL) => {
            let Some(Value::Object(inner)) = map.remove(LITERAL) else {
                return Err("an escaped trace value is not an object".to_string());
            };
            let mut read = Map::new();
            for (key, item) in inner {
                read.insert(key, read_large_values_from(item, dir)?);
            }
            Value::Object(read)
        }
        Value::Object(map) if reserved(&map) => {
            let hash = map
                .get(REFERENCE)
                .and_then(Value::as_str)
                .and_then(|reference| reference.strip_prefix("sha256:"))
                .filter(|hash| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
                .ok_or_else(|| "a trace value reference does not name a SHA-256".to_string())?;
            // The whole directory missing is one fact, named once: the
            // trace was moved or copied without it (large values LV-2).
            if !dir.is_dir() {
                return Err(format!(
                    "the trace keeps its large values in `{}`, which is missing; a trace's `.values` directory travels with it, so copy or restore it beside the trace",
                    dir.display()
                ));
            }
            let path = dir.join(hash);
            let bytes = std::fs::read(&path)
                .map_err(|e| format!("the trace's value sha256:{hash} is missing from `{}`: {e}", dir.display()))?;
            if corvid_hex::encode(&Sha256::digest(&bytes)) != hash || map.get(LENGTH).and_then(Value::as_u64) != Some(bytes.len() as u64) {
                return Err(format!("the trace's value sha256:{hash} in `{}` was changed after it was recorded", dir.display()));
            }
            Value::String(String::from_utf8(bytes).map_err(|_| format!("the trace's value sha256:{hash} is not text"))?)
        }
        Value::Object(map) => {
            let mut read = Map::new();
            for (key, item) in map {
                read.insert(key, read_large_values_from(item, dir)?);
            }
            Value::Object(read)
        }
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_large_string_is_kept_beside_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let large = "x".repeat(LARGE_VALUE_BYTES + 1);
        let value = json!({"result": large, "small": "ok", "list": [large]});
        let kept = keep_large_values_beside(value.clone(), dir.path()).unwrap();
        assert!(kept.to_string().len() < 1000, "the line holds references: {kept}");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "the same value is stored once");
        assert_eq!(read_large_values_from(kept, dir.path()).unwrap(), value);
    }

    #[test]
    fn a_value_shaped_like_a_reference_reads_back_as_written() {
        let dir = tempfile::tempdir().unwrap();
        for value in [
            json!({"$corvid_value": "sha256:00", "length": 2}),
            json!({"$corvid_literal": {"a": 1}}),
            json!({"$corvid_literal": {"$corvid_literal": 1}}),
        ] {
            let kept = keep_large_values_beside(value.clone(), dir.path()).unwrap();
            assert_eq!(read_large_values_from(kept, dir.path()).unwrap(), value);
        }
    }

    #[test]
    fn a_changed_or_missing_value_is_refused_naming_its_hash() {
        let dir = tempfile::tempdir().unwrap();
        let kept = keep_large_values_beside(json!("y".repeat(LARGE_VALUE_BYTES + 5)), dir.path()).unwrap();
        let file = std::fs::read_dir(dir.path()).unwrap().next().unwrap().unwrap().path();
        let hash = file.file_name().unwrap().to_string_lossy().to_string();
        std::fs::write(&file, "z".repeat(LARGE_VALUE_BYTES + 5)).unwrap();
        let error = read_large_values_from(kept.clone(), dir.path()).unwrap_err();
        assert!(error.contains(&hash) && error.contains("changed"), "{error}");
        std::fs::remove_file(&file).unwrap();
        assert!(read_large_values_from(kept, dir.path()).unwrap_err().contains("missing"));
    }
}
