//! Tiny model files built in code, for tests here and in other crates:
//! nothing is downloaded or committed. Not for programs.

#[cfg(feature = "onnx")]
mod onnx;

#[cfg(feature = "onnx")]
pub use onnx::*;
