//! Tiny model files built in code, for tests here and in other crates:
//! nothing is downloaded or committed. Not for programs.

#[cfg(feature = "gguf")]
mod gguf;
#[cfg(feature = "onnx")]
mod onnx;
mod tokenizer;
mod wav;
#[cfg(feature = "whisper")]
mod whisper;

#[cfg(feature = "gguf")]
pub use gguf::{TinyGguf, CONTROL_TOKENS, TINY_CHAT_TEMPLATE};
#[cfg(feature = "onnx")]
pub use onnx::*;
pub use tokenizer::WORD_TOKENIZER;
pub use wav::wav;
#[cfg(feature = "whisper")]
pub use whisper::TinyWhisper;
