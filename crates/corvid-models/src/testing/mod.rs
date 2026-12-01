//! Tiny model files built in code, for tests here and in other crates:
//! nothing is downloaded or committed. Not for programs.

#[cfg(feature = "gguf")]
mod gguf;
#[cfg(feature = "onnx")]
mod onnx;
#[cfg(all(feature = "onnx", feature = "tokenizer"))]
mod reranker;
#[cfg(all(feature = "onnx", feature = "tokenizer"))]
mod sentence_encoder;
mod tokenizer;
mod wav;
#[cfg(feature = "whisper")]
mod whisper;

#[cfg(feature = "gguf")]
pub use gguf::{TinyGguf, CONTROL_TOKENS, TINY_CHAT_TEMPLATE};
#[cfg(feature = "onnx")]
pub use onnx::*;
#[cfg(all(feature = "onnx", feature = "tokenizer"))]
pub use reranker::TinyCrossEncoder;
#[cfg(all(feature = "onnx", feature = "tokenizer"))]
pub use sentence_encoder::{word_vector, TinySentenceEncoder};
pub use tokenizer::WORD_TOKENIZER;
pub use wav::wav;
#[cfg(feature = "whisper")]
pub use whisper::TinyWhisper;
