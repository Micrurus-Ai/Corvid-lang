//! The model files a program imports (B51), by the name the program gives
//! each. The driver opens them before checking, so a call is typed against
//! the signature read from the file, and the same opened files run the
//! program.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
pub use corvid_models::LoadedModel;

#[derive(Debug, Clone, Default)]
pub struct ModelTable {
    // Declarations used only for checking examples without model files.
    declarations: HashMap<String, ModelDeclaration>,
    pub models: HashMap<String, LoadedModel>,
    /// The model files each imported module opens, by the module's path,
    /// so a signature read from that module (`Embedding<minilm>` where the
    /// module imports `minilm`) is typed against the module's own model.
    pub imported: HashMap<PathBuf, HashMap<String, LoadedModel>>,
}

impl ModelTable {
    pub fn get(&self, name: &str) -> Option<&LoadedModel> {
        self.models.get(name)
    }

    /// The model the module at `module` imports as `name`.
    pub fn imported_by(&self, module: &Path, name: &str) -> Option<&LoadedModel> {
        self.imported.get(module).and_then(|models| models.get(name))
    }

    /// Check examples against declared signatures. These models cannot run.
    pub fn from_declarations(declarations: HashMap<String, ModelDeclaration>) -> Self {
        Self { declarations, ..Self::default() }
    }

    pub(crate) fn declaration(&self, name: &str) -> Option<ModelDeclaration> {
        self.get(name).map(ModelDeclaration::from).or_else(|| self.declarations.get(name).cloned())
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.models.contains_key(name) || self.declarations.contains_key(name)
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty() && self.declarations.is_empty()
    }
}

/// The facts the checker needs from a model. Checking a call does not
/// need an inference engine, weights or a file handle.
#[derive(Debug, Clone)]
pub enum ModelDeclaration {
    Tensors { signature: corvid_models::ModelSignature, sha256: String },
    Tokenizer,
    Language,
    Speech,
    Reranker,
    Embedder { dimension: u32, sha256: String },
}

impl From<&LoadedModel> for ModelDeclaration {
    fn from(model: &LoadedModel) -> Self {
        match model {
            LoadedModel::Tensors(file) => Self::Tensors { signature: file.signature().clone(), sha256: file.identity().sha256.clone() },
            LoadedModel::Tokenizer(_) => Self::Tokenizer,
            LoadedModel::Language(_) => Self::Language,
            LoadedModel::Speech(_) => Self::Speech,
            LoadedModel::Reranker(_) => Self::Reranker,
            LoadedModel::Embedder(file) => Self::Embedder { dimension: file.dimension(), sha256: file.identity().sha256.clone() },
        }
    }
}
