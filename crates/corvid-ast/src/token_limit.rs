//! Which token limit a model call carries: the `max_tokens` its request
//! sends, which is the most tokens its answer can take.
//!
//! A limit is written in two places: on a prompt (`with max_tokens 200`)
//! and on a model (`max_tokens: 200`). The interpreter and native code
//! decide what a request sends through `IrPrompt::sampling`, and the
//! compile-time `@budget` bound decides what an answer can cost; both read
//! the rule here, so a budget is never checked against a limit the request
//! does not send.

use crate::decl::{Decl, File, ModelDecl};
use crate::effect::DimensionValue;

/// The field of a `model` declaration that limits its answers.
pub const MODEL_MAX_TOKENS_FIELD: &str = "max_tokens";

/// The limit a call carries: the prompt's own when it sets one, else the
/// limit of the model the call goes to, else none (the provider's default
/// applies, which no one here knows).
///
/// The prompt's wins even when it is the larger of the two: it is not held
/// to the smaller.
pub fn call_token_limit(prompt_limit: Option<u64>, model_limit: Option<u64>) -> Option<u64> {
    prompt_limit.or(model_limit)
}

/// A model declaration's own `max_tokens:`, when it gives one.
pub fn declared_max_tokens(model: &ModelDecl) -> Option<u64> {
    model.fields.iter().find_map(|field| match &field.value {
        // The checker has refused anything but a whole number from 1 up.
        DimensionValue::Number(limit) if field.name.name == MODEL_MAX_TOKENS_FIELD => Some(*limit as u64),
        _ => None,
    })
}

/// The `max_tokens:` of the model `file` declares under `name`. `None`
/// when the file declares no such model, or the model gives no limit.
pub fn declared_max_tokens_in(file: &File, name: &str) -> Option<u64> {
    file.decls.iter().find_map(|decl| match decl {
        Decl::Model(model) if model.name.name == name => declared_max_tokens(model),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The prompt's limit is the one sent, whichever is smaller; a model's
    /// is sent only when the prompt sets none.
    #[test]
    fn a_prompts_own_limit_is_sent_before_its_models() {
        assert_eq!(call_token_limit(Some(50), Some(200)), Some(50));
        assert_eq!(call_token_limit(Some(500), Some(200)), Some(500), "the prompt's, though it is the larger");
        assert_eq!(call_token_limit(None, Some(200)), Some(200));
        assert_eq!(call_token_limit(Some(50), None), Some(50));
        assert_eq!(call_token_limit(None, None), None);
    }
}
