//! Why a model could not be loaded or run.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelError {
    /// The file could not be read.
    Unreadable { path: String, reason: String },
    /// The extension names no model format Corvid reads.
    UnknownFormat { path: String },
    /// This build of Corvid did not compile the format's backend. A model
    /// is refused, never run some other way.
    BackendNotBuilt { path: String, format: &'static str, feature: &'static str },
    /// The file is a tokenizer, opened where a model with tensors is
    /// expected, or the other way round.
    WrongKind { path: String, reason: String },
    /// The file is not a valid model of its format.
    Invalid { path: String, reason: String },
    /// An input does not fit the signature.
    InputMismatch { input: String, expected: String, got: String },
    /// The model failed while running.
    RunFailed { path: String, reason: String },
}

impl fmt::Display for ModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::Unreadable { path, reason } => write!(f, "cannot read the model `{path}`: {reason}"),
            ModelError::UnknownFormat { path } => {
                write!(f, "`{path}` is not a model file Corvid reads; it reads `.onnx` and `.gguf` files and `tokenizer.json`")
            }
            ModelError::BackendNotBuilt { path, format, feature } => write!(
                f,
                "`{path}` is an {format} model, but this corvid was built without local models; install a release of corvid, or build it with `--features local-models` (the `{feature}` backend)"
            ),
            ModelError::Invalid { path, reason } => write!(f, "`{path}` is not a valid model: {reason}"),
            ModelError::WrongKind { path, reason } => write!(f, "`{path}`: {reason}"),
            ModelError::InputMismatch { input, expected, got } => {
                write!(f, "the model's input `{input}` takes {expected}, but was given {got}")
            }
            ModelError::RunFailed { path, reason } => write!(f, "the model `{path}` failed: {reason}"),
        }
    }
}

impl std::error::Error for ModelError {}
