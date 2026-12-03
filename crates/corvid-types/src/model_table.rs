//! The model files a program imports (B51), by the name the program gives
//! each. The driver opens them before checking, so a call is typed against
//! the signature read from the file, and the same opened files run the
//! program.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
pub use corvid_models::LoadedModel;

#[derive(Debug, Clone, Default)]
pub struct ModelTable {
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

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }
}
