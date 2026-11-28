//! A model file opened for a program: its identity and typed signature,
//! read when the program is checked, and a run that checks every input
//! against the signature before the backend sees it.

use crate::error::ModelError;
#[cfg(feature = "onnx")]
use crate::identity::sha256_hex;
use crate::identity::ModelIdentity;
use crate::signature::{ModelFormat, ModelSignature};
use crate::tensor::TensorValue;
use std::path::Path;

#[derive(Debug)]
pub struct ModelFile {
    identity: ModelIdentity,
    signature: ModelSignature,
    backend: Backend,
}

#[derive(Debug)]
enum Backend {
    #[cfg(feature = "onnx")]
    Onnx(crate::onnx::OnnxModel),
}

impl ModelFile {
    /// Open the model at `path`, named as the program names it.
    pub fn open(path: &Path, named: &str) -> Result<Self, ModelError> {
        let format = ModelFormat::of(path).ok_or_else(|| ModelError::UnknownFormat { path: named.to_string() })?;
        let bytes = std::fs::read(path)
            .map_err(|error| ModelError::Unreadable { path: named.to_string(), reason: error.to_string() })?;
        Self::from_bytes(named, format, &bytes)
    }

    /// A model of `format` from its bytes.
    pub fn from_bytes(named: &str, format: ModelFormat, bytes: &[u8]) -> Result<Self, ModelError> {
        #[cfg(not(feature = "onnx"))]
        let _ = bytes;
        match format {
            #[cfg(feature = "onnx")]
            ModelFormat::Onnx => {
                let identity = ModelIdentity { path: named.to_string(), format, sha256: sha256_hex(bytes) };
                let model = crate::onnx::OnnxModel::parse(bytes)
                    .map_err(|reason| ModelError::Invalid { path: named.to_string(), reason })?;
                Ok(ModelFile { identity, signature: model.signature().clone(), backend: Backend::Onnx(model) })
            }
            // Refused by name: the backend was not built into this corvid.
            #[cfg(not(feature = "onnx"))]
            ModelFormat::Onnx => Err(ModelError::BackendNotBuilt {
                path: named.to_string(),
                format: format.name(),
                feature: format.feature(),
            }),
        }
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn signature(&self) -> &ModelSignature {
        &self.signature
    }

    /// Run the model on `inputs`, one per declared input in order. Each is
    /// checked against the signature first, so a tensor that does not fit
    /// is refused by name and never reaches the backend.
    pub fn run(&self, inputs: &[TensorValue]) -> Result<Vec<TensorValue>, ModelError> {
        if inputs.len() != self.signature.inputs.len() {
            return Err(ModelError::InputMismatch {
                input: "(all)".to_string(),
                expected: format!("{} inputs", self.signature.inputs.len()),
                got: format!("{}", inputs.len()),
            });
        }
        for (spec, input) in self.signature.inputs.iter().zip(inputs) {
            if !spec.accepts(input.element(), &input.shape) {
                return Err(ModelError::InputMismatch {
                    input: spec.name.clone(),
                    expected: spec.type_text(),
                    got: format!("Tensor<{}, {:?}>", input.element().name(), input.shape),
                });
            }
        }
        match &self.backend {
            #[cfg(feature = "onnx")]
            Backend::Onnx(model) => model
                .run(inputs)
                .map_err(|reason| ModelError::RunFailed { path: self.identity.path.clone(), reason }),
            #[cfg(not(feature = "onnx"))]
            _ => unreachable!("no backend was built, so no model could be opened"),
        }
    }
}
