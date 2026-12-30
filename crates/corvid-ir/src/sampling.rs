//! A prompt call's sampling settings (slice 46a): the prompt's own
//! `with temperature/top_p/max_tokens` beat the selected model's declared
//! fields, and anything left unset falls through to the adapter's
//! default. The interpreter and native code both resolve them here, so a
//! prompt samples the same way on either tier.

use crate::types::{IrModel, IrPrompt};

/// Resolved sampling for one call; `None` is the adapter's default.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct IrSampling {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<u64>,
}

impl IrPrompt {
    /// This prompt's sampling when it is answered by `model`, the model
    /// declaration its route selected, if the program declares one.
    pub fn sampling(&self, model: Option<&IrModel>) -> IrSampling {
        IrSampling {
            temperature: self.temperature.or_else(|| model.and_then(|m| m.temperature)),
            top_p: self.top_p.or_else(|| model.and_then(|m| m.top_p)),
            // Which limit a call carries is one rule, which the compile-time
            // `@budget` bound reads too.
            max_tokens: corvid_ast::call_token_limit(self.max_tokens, model.and_then(|m| m.max_tokens)),
        }
    }
}
