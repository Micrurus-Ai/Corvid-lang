//! The model files a program imports (B51), by the name the program gives
//! each. The driver opens them before checking, so a call is typed against
//! the signature read from the file, and the same opened files run the
//! program.

use std::collections::HashMap;
pub use corvid_models::LoadedModel;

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
