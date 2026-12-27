//! How a local model's own failure becomes the runtime's: the one place
//! that decides which failures a program may catch.
//!
//! A model that ran but answered with a NaN or an infinity gave an
//! unusable reply, an outage `try ... else` catches and `on error retry`
//! asks again, the same as an ONNX model's non-finite output. Every other
//! failure (a broken file, an input that does not fit) is the model
//! failing, which no retry mends.

use corvid_models::ModelError;

use crate::errors::RuntimeError;

/// The runtime's failure for `error`, raised by the local model named
/// `model` in the program.
pub(crate) fn local_model_error(model: impl Into<String>, error: ModelError) -> RuntimeError {
    let model = model.into();
    match error {
        ModelError::NotFinite { .. } => RuntimeError::LocalModelUnusable { model, message: error.to_string() },
        other => RuntimeError::LocalModelFailed { model, message: other.to_string() },
    }
}
