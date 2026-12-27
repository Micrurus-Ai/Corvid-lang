//! Which function-calling prompts native code runs: the one answer the
//! driver's native check and the prompt's lowering both read.
//!
//! The conversation itself is the runtime's, shared with the interpreter
//! (`corvid_runtime::prompt_functions`). Native code adds two needs:
//!
//! - each parameter must have a native JSON form, since it is read from the
//!   model's JSON;
//! - the result must have one too, since it is written for the model.
//!
//! Anything else is refused by name, and the program runs on the
//! interpreter.

use corvid_ir::{IrPrompt, IrType};
use corvid_types::Type;

/// Whether `prompt` takes a function the model may call.
pub fn takes_functions(prompt: &IrPrompt) -> bool {
    prompt.params.iter().any(|param| matches!(param.ty, Type::Function { .. }))
}

/// Why native code does not run `prompt`, or `None` when it does. A
/// prompt that takes no function is not this module's to refuse. Any
/// function value may be passed: its parameters are named by the value
/// itself, as on the interpreter.
pub fn prompt_functions_refusal(prompt: &IrPrompt, types: &[IrType]) -> Option<String> {
    if !takes_functions(prompt) {
        return None;
    }
    if prompt.return_ty != Type::String {
        return Some(format!("prompt `{}`: {}", prompt.name, corvid_ast::FUNCTION_PROMPT_MUST_RETURN_STRING));
    }
    for param in &prompt.params {
        let Type::Function { params, ret, .. } = &param.ty else {
            continue;
        };
        let shown_in_text = std::iter::once(prompt.template.as_str())
            .chain(prompt.messages.iter().map(|message| message.template.as_str()))
            .any(|template| template.contains(&format!("{{{}}}", param.name)));
        if shown_in_text {
            return Some(format!(
                "prompt `{}` shows its function `{}` in its text, which has no form a model can read",
                prompt.name, param.name
            ));
        }
        if let Some(unread) = params.iter().find(|ty| !crate::native_public_json_type(ty, types)) {
            return Some(format!(
                "prompt `{}`: the model cannot be given a `{}` for `{}` in native code yet",
                prompt.name,
                unread.display_name(),
                param.name
            ));
        }
        if matches!(**ret, Type::Nothing) || !crate::native_json_encodable_type(ret, types) {
            return Some(format!(
                "prompt `{}`: `{}` answers a `{}`, which native code cannot write for the model yet",
                prompt.name,
                param.name,
                ret.display_name()
            ));
        }
    }
    None
}
