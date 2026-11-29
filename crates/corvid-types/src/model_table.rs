//! The model files a program imports (B51), by the name the program gives
//! each. The driver opens them before checking, so a call is typed against
//! the signature read from the file, and the same opened files run the
//! program.

use std::collections::HashMap;
use std::sync::Arc;

/// An imported model file, opened.
#[derive(Debug, Clone)]
pub enum LoadedModel {
    /// A model called with tensors (ONNX).
    Tensors(Arc<corvid_models::ModelFile>),
    /// A tokenizer, used through `encode`, `decode` and `count`.
    Tokenizer(Arc<corvid_models::TokenizerFile>),
}

#[derive(Debug, Clone, Default)]
pub struct ModelTable {
    pub models: HashMap<String, LoadedModel>,
}

impl ModelTable {
    pub fn get(&self, name: &str) -> Option<&LoadedModel> {
        self.models.get(name)
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}
