//! An imported model file, opened: what the checker types a call against
//! and what the program runs, so both use the same file.

use crate::{ModelFile, TokenizerFile};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum LoadedModel {
    /// A model called with tensors (ONNX).
    Tensors(Arc<ModelFile>),
    /// A tokenizer, used through its [`TokenizerOperation`](crate::TokenizerOperation)s.
    Tokenizer(Arc<TokenizerFile>),
}
