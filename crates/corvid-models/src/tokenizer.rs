//! A Hugging Face tokenizer (`tokenizer.json`), opened for a program
//! (B51 N2): it turns text into the token ids a model takes and back, and
//! counts tokens, so a prompt's length can be known before a call. It is
//! named by its file's SHA-256, as a model is.

use crate::error::ModelError;
use crate::identity::ModelIdentity;
use crate::signature::ModelFormat;
use std::path::Path;

/// What a program can do with an imported tokenizer, by the name it is
/// called with (`tok.encode(text)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenizerOperation {
    /// Text to the ids a model takes, special tokens included.
    Encode,
    /// One sequence of ids back to text, special tokens left out.
    Decode,
    /// How many tokens a text is.
    Count,
}

impl TokenizerOperation {
    pub const ALL: [TokenizerOperation; 3] = [Self::Encode, Self::Decode, Self::Count];

    pub fn name(self) -> &'static str {
        match self {
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::Count => "count",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|operation| operation.name() == name)
    }
}

#[derive(Debug)]
pub struct TokenizerFile {
    identity: ModelIdentity,
    #[cfg(feature = "tokenizer")]
    tokenizer: tokenizers::Tokenizer,
}

impl TokenizerFile {
    pub fn open(path: &Path, named: &str) -> Result<Self, ModelError> {
        if ModelFormat::of(path) != Some(ModelFormat::Tokenizer) {
            return Err(ModelError::WrongKind {
                path: named.to_string(),
                reason: "a tokenizer is a `tokenizer.json` file".to_string(),
            });
        }
        let bytes = std::fs::read(path)
            .map_err(|error| ModelError::Unreadable { path: named.to_string(), reason: error.to_string() })?;
        Self::from_bytes(named, &bytes)
    }

    pub fn from_bytes(named: &str, bytes: &[u8]) -> Result<Self, ModelError> {
        let identity =
            ModelIdentity { path: named.to_string(), format: ModelFormat::Tokenizer, sha256: crate::identity::sha256_hex(bytes) };
        #[cfg(feature = "tokenizer")]
        {
            let tokenizer = tokenizers::Tokenizer::from_bytes(bytes)
                .map_err(|error| ModelError::Invalid { path: named.to_string(), reason: error.to_string() })?;
            Ok(TokenizerFile { identity, tokenizer })
        }
        // Refused by name: the backend was not built into this corvid.
        #[cfg(not(feature = "tokenizer"))]
        {
            let _ = identity;
            Err(ModelError::BackendNotBuilt {
                path: named.to_string(),
                format: ModelFormat::Tokenizer.name(),
                feature: ModelFormat::Tokenizer.feature(),
            })
        }
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    /// The token ids of `text`, with the tokenizer's special tokens, as a
    /// model takes them.
    pub fn encode(&self, text: &str) -> Result<Vec<i64>, ModelError> {
        #[cfg(feature = "tokenizer")]
        {
            let encoding = self.tokenizer.encode(text, true).map_err(|error| self.failed(error))?;
            Ok(encoding.get_ids().iter().map(|id| i64::from(*id)).collect())
        }
        #[cfg(not(feature = "tokenizer"))]
        {
            let _ = text;
            unreachable!("a tokenizer cannot be opened without its backend")
        }
    }

    /// The text `ids` stand for, with special tokens left out. An id below
    /// zero or beyond `u32` is refused, never wrapped.
    pub fn decode(&self, ids: &[i64]) -> Result<String, ModelError> {
        #[cfg(feature = "tokenizer")]
        {
            let ids: Vec<u32> = ids
                .iter()
                .map(|id| u32::try_from(*id))
                .collect::<Result<_, _>>()
                .map_err(|_| ModelError::RunFailed {
                    path: self.identity.path.clone(),
                    reason: "a token id is below zero or too large".to_string(),
                })?;
            self.tokenizer.decode(&ids, true).map_err(|error| self.failed(error))
        }
        #[cfg(not(feature = "tokenizer"))]
        {
            let _ = ids;
            unreachable!("a tokenizer cannot be opened without its backend")
        }
    }

    /// How many tokens `text` is, special tokens included.
    pub fn count(&self, text: &str) -> Result<usize, ModelError> {
        self.encode(text).map(|ids| ids.len())
    }

    #[cfg(feature = "tokenizer")]
    fn failed(&self, error: impl std::fmt::Display) -> ModelError {
        ModelError::RunFailed { path: self.identity.path.clone(), reason: error.to_string() }
    }
}
