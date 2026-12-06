//! Which prompt clauses native code honours, decided in one place for the
//! native-ability scan and for lowering (found by native local models NL-4).
//!
//! A native prompt call renders the prompt's template, sends it to the
//! model its unconditional `route: _ -> model` names (or the runtime's
//! default model when it has none), repairs and decodes the reply, attests
//! grounding and checks `cites strictly`, sends a `with batch` prompt
//! through the batch path, answers a `cacheable` prompt through the
//! prompt-response cache, chooses a `rollout`'s model through the
//! runtime, has the runtime's judge score a `with judged` answer, marks a
//! `with provider_cache` prompt's fixed text for the provider's cache, has
//! the runtime select the model for a `requires:` or `output_format:`, has it
//! ask a `progressive:` prompt's stages in turn, expands a call to an
//! `adversarial:` prompt into its three calls, has the runtime ask an
//! `ensemble`'s members and vote, records a `calibrated` answer, and sends
//! a prompt's `system:`, `user:` and `assistant:` messages as role messages. Every other clause shapes what the call sends or
//! accepts, so ignoring it would run a different program; a prompt that
//! has one is refused by name and runs on the interpreter, never degraded.

use corvid_ir::{IrPrompt, IrRoutePattern};

/// Why native code cannot run `prompt` yet, naming the clause, or `None`
/// when it can.
///
/// `types` are the program's declared types: a `progressive` prompt whose
/// arguments hold a grounded value is refused for now, because its answer's
/// confidence then depends on those values' own, which the native call
/// does not read yet.
pub fn native_prompt_refusal(prompt: &IrPrompt, types: &[corvid_ir::IrType]) -> Option<&'static str> {
    // A type that can be encoded but not decoded holds a grounded value.
    let holds_grounded = |ty: &corvid_types::Type| {
        crate::native_json_encodable_type(ty, types) && !crate::native_public_json_type(ty, types)
    };
    // An ensemble votes on each answer's text. The interpreter writes a
    // text as itself and any other answer in its own value form, which is
    // the public JSON only for these three types.
    let voted = match &prompt.return_ty {
        corvid_types::Type::Grounded(inner) => inner.as_ref(),
        other => other,
    };
    let clause = if prompt.history_param.is_some() {
        "a conversation with a history parameter"
    } else if prompt.min_confidence.is_some() {
        "`min_confidence`"
    } else if prompt.escalate_to.is_some() {
        "`escalate_to`"
    } else if !prompt.progressive.is_empty() && prompt.params.iter().any(|param| holds_grounded(&param.ty)) {
        "`progressive` stages with a grounded argument"
    } else if prompt.ensemble.is_some() && !matches!(voted, corvid_types::Type::String | corvid_types::Type::Int | corvid_types::Type::Bool) {
        "an `ensemble` whose answer is not text, a whole number or a boolean"
    } else {
        return None;
    };
    Some(clause)
}

/// The model a native call of `prompt` is sent to: the model its first
/// `route:` arm names when that arm is unconditional (`_ -> model`), which
/// every call takes. `None` when the prompt has no route, so the runtime's
/// default model answers, or when its route has guards.
pub fn native_prompt_model(prompt: &IrPrompt) -> Option<&str> {
    match prompt.route.first() {
        Some(arm) if matches!(arm.pattern, IrRoutePattern::Wildcard) => Some(arm.model_name.as_str()),
        _ => None,
    }
}
