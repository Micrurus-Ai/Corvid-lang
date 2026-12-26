//! Reading a GGUF file's metadata by key, each value checked for the type
//! the key must have, so a malformed file is refused with the key named.

use super::{Architecture, LanguageModelInfo};
use candle_core::quantized::gguf_file::Value;
use std::collections::HashMap;

pub(super) struct Metadata<'a> {
    values: &'a HashMap<String, Value>,
}

impl<'a> Metadata<'a> {
    pub(super) fn new(values: &'a HashMap<String, Value>) -> Self {
        Metadata { values }
    }

    fn get(&self, key: &str) -> Result<&'a Value, String> {
        self.values.get(key).ok_or_else(|| format!("it has no `{key}`"))
    }

    pub(super) fn string(&self, key: &str) -> Result<&'a str, String> {
        self.get(key)?.to_string().map(String::as_str).map_err(|_| format!("its `{key}` is not text"))
    }

    pub(super) fn optional_string(&self, key: &str) -> Result<Option<&'a str>, String> {
        match self.values.get(key) {
            None => Ok(None),
            Some(value) => value.to_string().map(|text| Some(text.as_str())).map_err(|_| format!("its `{key}` is not text")),
        }
    }

    /// A whole number, of any of the integer types GGUF writes, that is
    /// not negative.
    pub(super) fn count(&self, key: &str) -> Result<u64, String> {
        let value = self.get(key)?;
        let wrong = || format!("its `{key}` is not a whole number of zero or more");
        match value {
            Value::U8(n) => Ok(u64::from(*n)),
            Value::U16(n) => Ok(u64::from(*n)),
            Value::U32(n) => Ok(u64::from(*n)),
            Value::U64(n) => Ok(*n),
            Value::I8(n) => u64::try_from(*n).map_err(|_| wrong()),
            Value::I16(n) => u64::try_from(*n).map_err(|_| wrong()),
            Value::I32(n) => u64::try_from(*n).map_err(|_| wrong()),
            Value::I64(n) => u64::try_from(*n).map_err(|_| wrong()),
            _ => Err(wrong()),
        }
    }

    pub(super) fn optional_count(&self, key: &str) -> Result<Option<u64>, String> {
        if self.values.contains_key(key) {
            self.count(key).map(Some)
        } else {
            Ok(None)
        }
    }

    pub(super) fn optional_bool(&self, key: &str) -> Result<Option<bool>, String> {
        match self.values.get(key) {
            None => Ok(None),
            Some(value) => value.to_bool().map(Some).map_err(|_| format!("its `{key}` is not true or false")),
        }
    }

    pub(super) fn strings(&self, key: &str) -> Result<Vec<&'a str>, String> {
        let items = self.get(key)?.to_vec().map_err(|_| format!("its `{key}` is not a list"))?;
        items
            .iter()
            .map(|item| item.to_string().map(String::as_str).map_err(|_| format!("its `{key}` holds an item that is not text")))
            .collect()
    }

    pub(super) fn floats(&self, key: &str) -> Result<Vec<f32>, String> {
        let items = self.get(key)?.to_vec().map_err(|_| format!("its `{key}` is not a list"))?;
        items
            .iter()
            .map(|item| match item {
                Value::F32(n) => Ok(*n),
                Value::F64(n) => crate::tensor::float32_of(*n).map_err(|reason| format!("its `{key}` cannot be read: {reason}")),
                _ => Err(format!("its `{key}` holds an item that is not a number")),
            })
            .collect()
    }

    pub(super) fn optional_counts(&self, key: &str) -> Result<Option<Vec<u64>>, String> {
        let Some(value) = self.values.get(key) else { return Ok(None) };
        let items = value.to_vec().map_err(|_| format!("its `{key}` is not a list"))?;
        items
            .iter()
            .map(|item| match item {
                Value::I32(n) => u64::try_from(*n).map_err(|_| format!("its `{key}` holds a negative number")),
                Value::U32(n) => Ok(u64::from(*n)),
                _ => Err(format!("its `{key}` holds an item that is not a whole number")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// The architecture, context length and ending tokens. A family N3
    /// does not run is refused by name, never run as another.
    pub(super) fn language_model_info(&self) -> Result<LanguageModelInfo, String> {
        let name = self.string("general.architecture")?;
        let architecture = Architecture::named(name).ok_or_else(|| {
            format!(
                "its architecture is `{name}`, and Corvid runs {} for now",
                Architecture::ALL.iter().map(|a| format!("`{}`", a.name())).collect::<Vec<_>>().join(", ")
            )
        })?;
        let context_length = self.count(&format!("{name}.context_length"))?;
        if context_length == 0 {
            return Err(format!("its `{name}.context_length` is 0"));
        }
        let token = |key: &str| -> Result<Option<u32>, String> {
            self.optional_count(key)?
                .map(|id| u32::try_from(id).map_err(|_| format!("its `{key}` is too large for a token id")))
                .transpose()
        };
        let mut end_tokens = Vec::new();
        for key in ["tokenizer.ggml.eos_token_id", "tokenizer.ggml.eot_token_id"] {
            if let Some(id) = token(key)? {
                if !end_tokens.contains(&id) {
                    end_tokens.push(id);
                }
            }
        }
        if end_tokens.is_empty() {
            return Err("it names no token that ends an answer (`tokenizer.ggml.eos_token_id`)".to_string());
        }
        Ok(LanguageModelInfo { architecture, context_length, end_tokens })
    }
}
