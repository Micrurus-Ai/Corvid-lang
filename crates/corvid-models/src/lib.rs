//! Model files run in-process (B51): a model file's typed signature is
//! read from the file, it runs with no Python and no network, and every
//! run is named by the file's identity, so a prediction can be traced and
//! replayed without loading the model. See
//! `docs/proposals/native-model-inference.md`.
//!
//! Each backend is a cargo feature (`onnx`), off unless a build asks for
//! it. A model whose backend was not built is refused by name
//! ([`ModelError::BackendNotBuilt`]), never run another way.

#[cfg(any(feature = "gguf", feature = "whisper"))]
mod device;
#[cfg(feature = "gguf")]
mod constraint;
mod error;
mod gguf;
mod identity;
mod loaded;
mod model_file;
mod reranker;
mod sentence_encoder;
mod text_model;
#[cfg(feature = "onnx")]
mod onnx;
#[cfg(feature = "onnxruntime")]
mod onnx_runtime;
mod signature;
mod tensor;
mod tokenizer;
pub mod whisper;

#[cfg(feature = "gguf")]
pub use constraint::{shape_instruction, OutputConstraint};
pub use error::ModelError;
pub use gguf::{Architecture, GgufEngine, GgufFile, LanguageModelInfo};
#[cfg(feature = "gguf")]
pub use gguf::{GenerationSettings, Generated, StopReason};
#[cfg(any(feature = "gguf", feature = "whisper"))]
pub use device::ComputeDevice;
pub use identity::{embedding_model_identity, sha256_hex, sha256_of_file, ModelIdentity, LOCAL_EMBEDDING_PROVIDER};
pub use loaded::LoadedModel;
pub use model_file::{ExecutionProvider, ModelBackend, ModelFile};
#[cfg(feature = "onnxruntime")]
pub use onnx_runtime::load_onnx_runtime;
pub use signature::{tensor_fits, tensor_type_text, Dim, ElementType, ModelFormat, ModelSignature, TensorSpec};
pub use tensor::{float32_of, TensorData, TensorItems, TensorValue};
pub use tokenizer::{TokenizerFile, TokenizerOperation};
pub use reranker::{is_reranker_folder, RerankerModel};
pub use sentence_encoder::{is_sentence_encoder_folder, Pooling, SentenceEncoder};
pub use whisper::{SpeechModelInfo, WhisperModel};

/// The ONNX protobuf types, for building a model in a test without a file
/// (the backend's own, so the two cannot disagree).
#[cfg(feature = "onnx")]
pub use tract_onnx::pb as onnx_proto;

/// Tiny models built in code, for tests here and in other crates.
#[doc(hidden)]
pub mod testing;
