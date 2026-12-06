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
//! a prompt's conversation: its role messages and the history a parameter
//! holds, fitted to the answering model's context window. A streamed
//! prompt's answer, text or typed items, is opened by its call and read by a `for` loop, held to
//! its `max_tokens` and its `min_confidence` as it arrives. Every other clause shapes what the call sends or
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
    // A streamed answer is read as it arrives, so native code runs only
    // what can be honoured piece by piece (native streamed prompts NS-2).
    // The interpreter answers a streamed prompt with a dispatch clause
    // whole, as a stream of one item; native code has no such stream yet.
    if let corvid_types::Type::Stream(_) = &prompt.return_ty {
        // A stream of typed items is read item by item only when no
        // item needs the whole answer: the interpreter answers one with a
        // repair or a grounded argument whole.
        let typed = corvid_prompt_format::streamed_item(&prompt.return_ty).is_some();
        let clause = if !crate::native_stream_type(&prompt.return_ty) {
            "a stream of partial snapshots or of grounded items"
        } else if typed && prompt.repair_attempts.unwrap_or(0) > 0 {
            "a stream of typed items `with repair`"
        } else if typed && (prompt.produces_grounded || prompt.params.iter().any(|param| matches!(param.ty, corvid_types::Type::Grounded(_)) || holds_grounded(&param.ty))) {
            "a stream of typed items with a grounded argument"
        } else if prompt.escalate_to.is_some() {
            "`escalate_to`"
        } else if !prompt.route.is_empty() {
            "a streamed answer with a `route`"
        } else if !prompt.progressive.is_empty() {
            "a streamed answer with `progressive` stages"
        } else if prompt.rollout.is_some() {
            "a streamed answer with a `rollout`"
        } else if prompt.ensemble.is_some() {
            "a streamed answer with an `ensemble`"
        } else if prompt.adversarial.is_some() {
            "a streamed answer with an `adversarial` pipeline"
        } else if prompt.cacheable {
            "a streamed answer that is `cacheable`"
        } else if prompt.judged_guard.is_some() {
            "a streamed answer with a `judged` guard"
        } else if prompt.cites_strictly_param.is_some() {
            "a streamed answer that `cites strictly`"
        } else if prompt.calibrated {
            "a streamed answer that is `calibrated`"
        } else if prompt.batch {
            "a streamed answer `with batch`"
        } else {
            return None;
        };
        return Some(clause);
    }
    let clause = if prompt.min_confidence.is_some() {
        "`min_confidence`"
    } else if prompt.escalate_to.is_some() {
        "`escalate_to`"
    } else if !prompt.progressive.is_empty() && prompt.params.iter().any(|param| holds_grounded(&param.ty)) {
        "`progressive` stages with a grounded argument"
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
