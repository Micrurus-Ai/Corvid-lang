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
    // An image argument is sent as an image part on the user's message, by
    // the one rule both engines attach it by. A prompt that also asks
    // several models, or streams, sends its request another way, which does
    // not carry the picture yet: refused, never sent without it.
    if prompt.params.iter().any(|param| is_prompt_image(&param.ty, types))
        && (matches!(prompt.return_ty, corvid_types::Type::Stream(_))
            || prompt.ensemble.is_some()
            || prompt.adversarial.is_some()
            || !prompt.progressive.is_empty()
            || prompt.params.iter().any(|param| matches!(param.ty, corvid_types::Type::Function { .. })))
    {
        return Some("an image parameter (`PromptImage`) with a stream, an ensemble, an adversarial check, progressive stages or functions");
    }
    // A type that can be encoded but not decoded holds a grounded value.
    let holds_grounded = |ty: &corvid_types::Type| {
        crate::native_json_encodable_type(ty, types) && !crate::native_public_json_type(ty, types)
    };
    // A streamed answer is read as it arrives, so native code runs only
    // what can be honoured piece by piece (native streamed prompts NS-2).
    // The interpreter answers a streamed prompt with a dispatch clause
    // whole, as a stream of one item; native code has no such stream yet.
    let streamed = matches!(prompt.return_ty, corvid_types::Type::Stream(_));
    if streamed {
        let typed = corvid_prompt_format::streamed_item(&prompt.return_ty).is_some();
        let grounded_argument = prompt.produces_grounded
            || prompt.params.iter().any(|param| matches!(param.ty, corvid_types::Type::Grounded(_)) || holds_grounded(&param.ty));
        let clause = if !crate::native_stream_type(&prompt.return_ty) {
            Some("a stream of partial snapshots or of grounded items")
        } else if prompt.escalate_to.is_some()
            && (prompt.cacheable || prompt.judged_guard.is_some() || prompt.calibrated || prompt.batch || !prompt.messages.is_empty() || prompt.history_param.is_some())
        {
            // The stronger model's request is the plain continuation; with
            // one of these it would also be cached, judged, recorded or
            // sent as a conversation, which native code does not do yet.
            Some("`escalate_to` with role messages, a history, `cacheable`, a `judged` guard, `calibrated` or `with batch`")
        } else if prompt.adversarial.is_some() {
            Some("a streamed answer with an `adversarial` pipeline")
        } else if prompt.cites_strictly_param.is_some() {
            Some("a streamed answer that `cites strictly`")
        } else if streamed_whole(prompt) {
            // Answered whole, with every clause applied as for any prompt,
            // and delivered as a stream of one item (NS-5). Its confidence
            // then depends on its arguments' own when one is grounded,
            // which the native call does not read yet.
            if typed && prompt.escalate_to.is_some() {
                // The answer so far is a list of items there; what the
                // stronger model is shown of it is not settled natively.
                Some("`escalate_to` on a stream of typed items")
            } else if grounded_argument {
                Some("a streamed answer answered whole (with a `route`, a `rollout`, `progressive` stages, `cacheable`, a `judged` guard or `calibrated`) and a grounded argument")
            } else {
                None
            }
        // Read as it arrives: only what can be honoured piece by piece.
        // The interpreter answers a typed stream with a repair or a
        // grounded argument whole.
        } else if typed && grounded_argument {
            Some("a stream of typed items with a grounded argument")
        } else if prompt.batch {
            Some("a streamed answer `with batch`")
        } else {
            None
        };
        if clause.is_some() {
            return clause;
        }
    }
    // A streamed prompt's floor is held by its stream.
    let clause = if prompt.min_confidence.is_some() && !streamed {
        "`min_confidence`"
    } else if prompt.escalate_to.is_some() && !streamed {
        "`escalate_to`"
    } else {
        return None;
    };
    Some(clause)
}

/// Whether a streamed `prompt` is answered whole and delivered as a
/// stream of one item, as the interpreter answers it: it has a clause
/// only its whole answer can honour (`IrPrompt::stream_needs_whole_answer`,
/// the rule the interpreter reads too; native streamed prompts NS-5). Any other streamed prompt is read from the provider as it
/// arrives.
pub fn streamed_whole(prompt: &IrPrompt) -> bool {
    matches!(prompt.return_ty, corvid_types::Type::Stream(_)) && prompt.stream_needs_whole_answer()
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

/// Whether `ty` is std:io's `PromptImage`, the record a prompt sends as an
/// image, by the name the interpreter reads it by.
pub(crate) fn is_prompt_image(ty: &corvid_types::Type, types: &[corvid_ir::IrType]) -> bool {
    match ty {
        corvid_types::Type::Struct(id) => types.iter().any(|declared| declared.id == *id && declared.name.rsplit('.').next() == Some("PromptImage")),
        corvid_types::Type::ImportedStruct(imported) => imported.name.rsplit('.').next() == Some("PromptImage"),
        _ => false,
    }
}
