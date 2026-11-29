//! Whisper speech-to-text models (B51 N4): a Hugging Face model folder,
//! read when the program is checked, whose transcripts are untrusted text.
//! The weights are read only when the model first transcribes; a replayed
//! run never reads them.

#[cfg(feature = "whisper")]
mod audio;
mod folder;
mod mel;
#[cfg(feature = "whisper")]
mod transcribe;

#[cfg(feature = "whisper")]
pub use audio::{decode_audio, AudioError};
pub use folder::{folder_sha256, FILES};
#[cfg(feature = "whisper")]
pub use transcribe::{SpeechSegment, Transcript};
pub use mel::{mel_filters, FREQUENCY_BINS, N_FFT, SAMPLE_RATE};

use crate::error::ModelError;
use crate::identity::ModelIdentity;
use crate::signature::ModelFormat;
use std::path::{Path, PathBuf};

/// The control tokens Whisper's decoding is steered by. A tokenizer
/// without one of them is not a Whisper tokenizer.
pub const CONTROL_TOKENS: [&str; 4] = ["<|startoftranscript|>", "<|endoftext|>", "<|transcribe|>", "<|notimestamps|>"];

/// What a Whisper folder says about its model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeechModelInfo {
    /// Mel bins the audio is turned into: 80, or 128 for large-v3.
    pub mel_bins: usize,
    /// Whether it hears many languages, and so detects which one it hears.
    /// An English-only (`.en`) model hears English.
    pub multilingual: bool,
    /// Whether its tokenizer has timestamp tokens, which give each
    /// segment its start and end.
    pub timestamps: bool,
}

#[derive(Debug)]
pub struct WhisperModel {
    identity: ModelIdentity,
    folder: PathBuf,
    info: SpeechModelInfo,
    #[cfg(feature = "whisper")]
    config: candle_transformers::models::whisper::Config,
    #[cfg(feature = "whisper")]
    tokenizer: tokenizers::Tokenizer,
    /// Read on the first transcript; a replayed run never reads them.
    #[cfg(feature = "whisper")]
    weights: std::sync::Mutex<Option<transcribe::Loaded>>,
}

impl WhisperModel {
    /// Open the Whisper model folder at `folder`, named `named` in the program.
    pub fn open(folder: &Path, named: &str) -> Result<Self, ModelError> {
        if !folder.is_dir() {
            return Err(ModelError::WrongKind { path: named.to_string(), reason: "a Whisper model is a folder".to_string() });
        }
        let sha256 = folder_sha256(folder, named)?;
        let identity = ModelIdentity { path: named.to_string(), format: ModelFormat::Whisper, sha256 };
        Self::read(folder, identity)
    }

    #[cfg(feature = "whisper")]
    fn read(folder: &Path, identity: ModelIdentity) -> Result<Self, ModelError> {
        let invalid = |reason: String| ModelError::Invalid { path: identity.path.clone(), reason };
        let text = std::fs::read_to_string(folder.join("config.json"))
            .map_err(|error| invalid(format!("its `config.json` cannot be read: {error}")))?;
        let raw: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| invalid(format!("its `config.json` is not JSON: {error}")))?;
        match raw.get("model_type").and_then(|kind| kind.as_str()) {
            Some("whisper") => {}
            Some(other) => {
                return Err(invalid(format!(
                    "it is a `{other}` model, and the model folder Corvid reads is Whisper's for now"
                )))
            }
            None => return Err(invalid("its `config.json` names no `model_type`".to_string())),
        }
        let config: candle_transformers::models::whisper::Config =
            serde_json::from_value(raw).map_err(|error| invalid(format!("its `config.json` is not a Whisper config: {error}")))?;
        if !matches!(config.num_mel_bins, 80 | 128) {
            return Err(invalid(format!("it takes {} mel bins, and Whisper takes 80 or 128", config.num_mel_bins)));
        }
        let tokenizer = tokenizers::Tokenizer::from_file(folder.join("tokenizer.json"))
            .map_err(|error| invalid(format!("its `tokenizer.json` cannot be read: {error}")))?;
        for token in CONTROL_TOKENS {
            if tokenizer.token_to_id(token).is_none() {
                return Err(invalid(format!("its tokenizer has no `{token}`, so it is not a Whisper tokenizer")));
            }
        }
        let names = folder::safetensors_names(&folder.join("model.safetensors")).map_err(&invalid)?;
        if !names.iter().any(|name| name.contains("encoder")) || !names.iter().any(|name| name.contains("decoder")) {
            return Err(invalid("its `model.safetensors` holds no Whisper encoder and decoder".to_string()));
        }
        let info = SpeechModelInfo {
            mel_bins: config.num_mel_bins,
            // OpenAI's rule: a multilingual Whisper has the full vocabulary.
            multilingual: config.vocab_size >= 51865,
            timestamps: tokenizer.token_to_id("<|0.00|>").is_some(),
        };
        Ok(WhisperModel { identity, folder: folder.to_path_buf(), info, config, tokenizer, weights: std::sync::Mutex::new(None) })
    }

    // Refused by name: the backend was not built into this corvid.
    #[cfg(not(feature = "whisper"))]
    fn read(_folder: &Path, identity: ModelIdentity) -> Result<Self, ModelError> {
        Err(ModelError::BackendNotBuilt {
            path: identity.path,
            format: ModelFormat::Whisper.name(),
            feature: ModelFormat::Whisper.feature(),
        })
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn info(&self) -> &SpeechModelInfo {
        &self.info
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

#[cfg(feature = "whisper")]
impl WhisperModel {
    /// The mel filters this model's audio is turned into, computed for its
    /// number of bins.
    pub fn filters(&self) -> Vec<f32> {
        mel_filters(self.config.num_mel_bins)
    }

    /// The id of one of the tokenizer's tokens, such as `<|en|>`.
    pub fn token_id(&self, token: &str) -> Option<u32> {
        self.tokenizer.token_to_id(token)
    }
}

#[cfg(feature = "whisper")]
impl WhisperModel {
    /// Whether the weights have been read, which a replayed run never does.
    pub fn weights_read(&self) -> bool {
        self.weights.lock().map(|weights| weights.is_some()).unwrap_or(true)
    }
}
