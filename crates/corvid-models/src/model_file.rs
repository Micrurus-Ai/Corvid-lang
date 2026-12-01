//! A model file opened for a program: its identity and typed signature,
//! read when the program is checked, and a run that checks every input
//! against the signature before the backend sees it.
//!
//! Opening reads only the signature. The backend's model is built on the
//! first run, so a replayed run, which takes every prediction from its
//! trace, never builds it.

use crate::error::ModelError;
use crate::identity::{sha256_hex, ModelIdentity};
use crate::signature::{ModelFormat, ModelSignature};
use crate::tensor::TensorValue;
use std::path::Path;
use std::sync::{Arc, OnceLock};

#[derive(Debug)]
pub struct ModelFile {
    identity: ModelIdentity,
    signature: ModelSignature,
    // Read by a backend when it builds the model; with none built, no
    // model opens, so nothing reads it.
    #[cfg_attr(not(feature = "onnx"), allow(dead_code))]
    bytes: Arc<[u8]>,
    /// The engine that runs it, `corvid.toml`'s `[models.backends]` choice.
    engine: ModelBackend,
    /// The ONNX Runtime library, for a model it runs.
    #[cfg_attr(not(feature = "onnxruntime"), allow(dead_code))]
    library: Option<std::path::PathBuf>,
    /// ONNX Runtime's execution providers, in priority order.
    providers: Vec<ExecutionProvider>,
    backend: OnceLock<Result<Backend, ModelError>>,
}

/// The engine that runs a model with tensors. `Builtin` is the pure-Rust
/// backend every corvid with local models has (tract, for ONNX); another is
/// used only when `corvid.toml` names it for the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelBackend {
    Builtin,
    OnnxRuntime,
}

impl ModelBackend {
    /// The name `corvid.toml` and a trace use for it.
    pub fn name(self) -> &'static str {
        match self {
            ModelBackend::Builtin => "tract",
            ModelBackend::OnnxRuntime => "onnxruntime",
        }
    }

    /// The backend `corvid.toml` names, or `None` for a name it does not
    /// know. A GGUF import's `llama-cpp` comes with N5c.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "tract" => Some(ModelBackend::Builtin),
            "onnxruntime" => Some(ModelBackend::OnnxRuntime),
            _ => None,
        }
    }
}

/// An ONNX Runtime execution provider (N5b). ONNX Runtime runs each part
/// of a model on the first provider in the list that supports it, as it
/// partitions every graph; the CPU runs what an accelerator cannot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionProvider {
    Cpu,
    CoreMl,
    Cuda,
}

impl ExecutionProvider {
    pub const ALL: [ExecutionProvider; 3] = [ExecutionProvider::Cpu, ExecutionProvider::CoreMl, ExecutionProvider::Cuda];

    /// The name `corvid.toml` and a trace use for it.
    pub fn name(self) -> &'static str {
        match self {
            ExecutionProvider::Cpu => "cpu",
            ExecutionProvider::CoreMl => "coreml",
            ExecutionProvider::Cuda => "cuda",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|provider| provider.name() == name)
    }
}

#[derive(Debug)]
enum Backend {
    #[cfg(feature = "onnx")]
    Onnx(crate::onnx::OnnxModel),
    #[cfg(feature = "onnxruntime")]
    OnnxRuntime(crate::onnx_runtime::OrtModel),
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
        let signature = read_signature(named, format, bytes)?;
        Ok(ModelFile {
            identity: ModelIdentity { path: named.to_string(), format, sha256: sha256_hex(bytes) },
            signature,
            bytes: Arc::from(bytes),
            engine: ModelBackend::Builtin,
            library: None,
            providers: Vec::new(),
            backend: OnceLock::new(),
        })
    }

    /// The model, run by ONNX Runtime loaded from `library`. A corvid built
    /// without the `onnxruntime` feature refuses it by name, and never runs
    /// the model another way.
    pub fn on_onnx_runtime(mut self, library: &Path, providers: &[ExecutionProvider]) -> Result<Self, ModelError> {
        if !cfg!(feature = "onnxruntime") {
            return Err(ModelError::BackendNotBuilt { path: self.identity.path.clone(), format: "ONNX Runtime", feature: "onnxruntime" });
        }
        self.engine = ModelBackend::OnnxRuntime;
        self.library = Some(library.to_path_buf());
        self.providers = if providers.is_empty() { vec![ExecutionProvider::Cpu] } else { providers.to_vec() };
        Ok(self)
    }

    /// The engine as a trace names it: `onnxruntime`, with its providers
    /// when one is not the CPU alone (`onnxruntime[coreml,cpu]`), because
    /// each can round differently. `None` for the built-in backend.
    pub fn backend_label(&self) -> Option<String> {
        match self.engine {
            ModelBackend::Builtin => None,
            ModelBackend::OnnxRuntime if self.providers == [ExecutionProvider::Cpu] => Some("onnxruntime".to_string()),
            ModelBackend::OnnxRuntime => Some(format!(
                "onnxruntime[{}]",
                self.providers.iter().map(|provider| provider.name()).collect::<Vec<_>>().join(",")
            )),
        }
    }

    /// Load what the engine needs before the program starts, so a library
    /// that cannot be loaded stops the program before it runs, not at its
    /// first prediction. Nothing to do for the built-in backend.
    pub fn prepare_backend(&self) -> Result<(), ModelError> {
        match (self.engine, &self.library) {
            #[cfg(feature = "onnxruntime")]
            (ModelBackend::OnnxRuntime, Some(library)) => crate::onnx_runtime::load_onnx_runtime(library)
                .and_then(|()| crate::onnx_runtime::check_providers(&self.providers))
                .map_err(|reason| ModelError::RunFailed { path: self.identity.path.clone(), reason }),
            _ => Ok(()),
        }
    }

    /// The engine that runs the model.
    pub fn backend(&self) -> ModelBackend {
        self.engine
    }

    pub fn identity(&self) -> &ModelIdentity {
        &self.identity
    }

    pub fn signature(&self) -> &ModelSignature {
        &self.signature
    }

    /// Whether a run has built the backend's model. A replayed run takes
    /// every prediction from its trace, so it never does.
    pub fn backend_built(&self) -> bool {
        self.backend.get().is_some()
    }

    /// Check `inputs`, one per declared input in order, against the
    /// signature, refusing by name one that does not fit.
    pub fn check_inputs(&self, inputs: &[TensorValue]) -> Result<(), ModelError> {
        if inputs.len() != self.signature.inputs.len() {
            return Err(ModelError::InputMismatch {
                input: "(all)".to_string(),
                expected: format!("{} inputs", self.signature.inputs.len()),
                got: format!("{}", inputs.len()),
            });
        }
        // A named dimension is one size within a call: two inputs that both
        // say `batch` must agree on it.
        let mut named: std::collections::HashMap<&str, (u64, &str)> = std::collections::HashMap::new();
        for (spec, input) in self.signature.inputs.iter().zip(inputs) {
            if !spec.accepts(input.element(), &input.shape) {
                return Err(ModelError::InputMismatch {
                    input: spec.name.clone(),
                    expected: spec.type_text(),
                    got: format!("Tensor<{}, {:?}>", input.element().name(), input.shape),
                });
            }
            for (dim, size) in spec.shape.iter().zip(&input.shape) {
                let crate::signature::Dim::Named(name) = dim else { continue };
                if name == "?" {
                    continue;
                }
                match named.get(name.as_str()) {
                    Some((first, first_input)) if first != size => {
                        return Err(ModelError::InputMismatch {
                            input: spec.name.clone(),
                            expected: format!("`{name}` = {first}, as input `{first_input}` has it"),
                            got: format!("`{name}` = {size}"),
                        });
                    }
                    Some(_) => {}
                    None => {
                        named.insert(name.as_str(), (*size, spec.name.as_str()));
                    }
                }
            }
        }
        Ok(())
    }

    /// Run the model on `inputs`. They are checked against the signature
    /// first, so a tensor that does not fit never reaches the backend.
    pub fn run(&self, inputs: &[TensorValue]) -> Result<Vec<TensorValue>, ModelError> {
        self.check_inputs(inputs)?;
        match self.backend.get_or_init(|| self.build()) {
            Err(error) => Err(error.clone()),
            #[cfg(feature = "onnx")]
            Ok(Backend::Onnx(model)) => model
                .run(inputs)
                .map_err(|reason| ModelError::RunFailed { path: self.identity.path.clone(), reason }),
            #[cfg(feature = "onnxruntime")]
            Ok(Backend::OnnxRuntime(model)) => model
                .run(inputs)
                .map_err(|reason| ModelError::RunFailed { path: self.identity.path.clone(), reason }),
            #[cfg(not(feature = "onnx"))]
            Ok(_) => unreachable!("no backend was built, so no model could be opened"),
        }
    }

    fn build(&self) -> Result<Backend, ModelError> {
        match self.identity.format {
            #[cfg(feature = "onnxruntime")]
            ModelFormat::Onnx if self.engine == ModelBackend::OnnxRuntime => {
                self.prepare_backend()?;
                crate::onnx_runtime::OrtModel::new(&self.bytes, &self.providers)
                    .map(Backend::OnnxRuntime)
                    .map_err(|reason| ModelError::RunFailed { path: self.identity.path.clone(), reason })
            }
            #[cfg(feature = "onnx")]
            ModelFormat::Onnx => crate::onnx::OnnxModel::parse(&self.bytes)
                .map(Backend::Onnx)
                .map_err(|reason| ModelError::Invalid { path: self.identity.path.clone(), reason }),
            #[cfg(not(feature = "onnx"))]
            ModelFormat::Onnx => unreachable!("an ONNX model cannot be opened without its backend"),
            ModelFormat::Tokenizer | ModelFormat::Gguf | ModelFormat::Whisper | ModelFormat::Reranker | ModelFormat::SentenceEncoder => {
                unreachable!("a tokenizer, a language model, a speech model or a reranker never opens as a model with tensors")
            }
        }
    }
}

/// The signature of a `format` file, or why it cannot be read: a backend
/// this corvid was not built with is refused by name.
fn read_signature(named: &str, format: ModelFormat, bytes: &[u8]) -> Result<ModelSignature, ModelError> {
    match format {
        #[cfg(feature = "onnx")]
        ModelFormat::Onnx => crate::onnx::read_signature(bytes)
            .map_err(|reason| ModelError::Invalid { path: named.to_string(), reason }),
        // Refused by name: the backend was not built into this corvid.
        #[cfg(not(feature = "onnx"))]
        ModelFormat::Onnx => {
            let _ = bytes;
            Err(ModelError::BackendNotBuilt { path: named.to_string(), format: format.name(), feature: format.feature() })
        }
        ModelFormat::Tokenizer => Err(ModelError::WrongKind {
            path: named.to_string(),
            reason: "a tokenizer turns text into token ids; it is opened as a tokenizer, not called with tensors".to_string(),
        }),
        ModelFormat::Whisper => Err(ModelError::WrongKind {
            path: named.to_string(),
            reason: "a Whisper model turns speech into text; it is opened as a speech model, not called with tensors".to_string(),
        }),
        ModelFormat::SentenceEncoder => Err(ModelError::WrongKind {
            path: named.to_string(),
            reason: "an embedding model turns text into vectors; it is opened as an embedding model, not called with tensors".to_string(),
        }),
        ModelFormat::Reranker => Err(ModelError::WrongKind {
            path: named.to_string(),
            reason: "a reranker scores passages against a query; it is opened as a reranker, not called with tensors".to_string(),
        }),
        ModelFormat::Gguf => Err(ModelError::WrongKind {
            path: named.to_string(),
            reason: "a GGUF language model answers prompts; it is opened as a language model, not called with tensors".to_string(),
        }),
    }
}
