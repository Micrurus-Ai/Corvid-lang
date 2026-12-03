//! Which prompt clauses native code honours, decided in one place for the
//! native-ability scan and for lowering (found by native local models NL-4).
//!
//! A native prompt call renders the prompt's template, sends it to the
//! model its unconditional `route: _ -> model` names (or the runtime's
//! default model when it has none), repairs and decodes the reply, attests
//! grounding and checks `cites strictly`, and sends a `with batch` prompt
//! through the batch path. Every other clause shapes what the call sends or
//! accepts, so ignoring it would run a different program; a prompt that
//! has one is refused by name and runs on the interpreter, never degraded.

use corvid_ir::{IrPrompt, IrRoutePattern};

/// Why native code cannot run `prompt` yet, naming the clause, or `None`
/// when it can.
pub fn native_prompt_refusal(prompt: &IrPrompt) -> Option<&'static str> {
    let clause = if !prompt.messages.is_empty() || prompt.history_param.is_some() {
        "a conversation (`messages` or a history parameter)"
    } else if prompt.temperature.is_some() || prompt.top_p.is_some() || prompt.max_tokens.is_some() {
        "a sampling setting (`temperature`, `top_p` or `max_tokens`)"
    } else if prompt.min_confidence.is_some() {
        "`min_confidence`"
    } else if prompt.provider_cache || prompt.cacheable {
        "a cache (`with provider_cache` or `cacheable`)"
    } else if prompt.judged_guard.is_some() {
        "a judge's guard"
    } else if prompt.escalate_to.is_some() {
        "`escalate_to`"
    } else if prompt.calibrated {
        "`calibrated`"
    } else if prompt.capability_required.is_some() || prompt.output_format_required.is_some() {
        "a required capability or output format"
    } else if !prompt.route.is_empty() && native_prompt_model(prompt).is_none() {
        "a `route:` with guards"
    } else if !prompt.progressive.is_empty() {
        "`progressive` stages"
    } else if prompt.rollout.is_some() {
        "a `rollout`"
    } else if prompt.ensemble.is_some() {
        "an `ensemble`"
    } else if prompt.adversarial.is_some() {
        "an `adversarial` check"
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
