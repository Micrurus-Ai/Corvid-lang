//! Where a `with provider_cache` prompt asks its provider to cache (AI
//! breadth B6b): the end of the prompt's fixed text. It is a fact of the
//! declaration, so the interpreter and native code both read it here and
//! mark the same point on either tier.

use crate::types::IrPrompt;

/// The end of a prompt's fixed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrCachePoint {
    /// After the prompt's `system:` messages.
    AfterSystem,
    /// After the first `bytes` of the rendered template: its text before
    /// the first placeholder.
    AfterPrefix { bytes: usize },
}

impl IrPrompt {
    /// Where the provider may cache this prompt: after its system
    /// messages, or after its template's text before the first
    /// placeholder. `None` without `with provider_cache`. The checker
    /// refuses the declaration on a prompt with neither, so a declared
    /// prompt always has one.
    pub fn provider_cache_point(&self) -> Option<IrCachePoint> {
        if !self.provider_cache {
            return None;
        }
        if self.messages.iter().any(|message| message.role == "system") {
            return Some(IrCachePoint::AfterSystem);
        }
        // The checker's rule for whether there is a prefix to cache, read
        // the same way.
        let names: Vec<&str> = self.params.iter().map(|param| param.name.as_str()).collect();
        let bytes = corvid_ast::prompt_template::fixed_prefix_len(&self.template, &names);
        (bytes > 0).then_some(IrCachePoint::AfterPrefix { bytes })
    }
}
