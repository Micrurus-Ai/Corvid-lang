//! Prompts routed to an imported GGUF language model, checked after
//! lowering (Generation constrained to declared types, G3). A typed answer
//! is generated held to its reply schema, the one `corvid_prompt_format`
//! builds and hosted providers are sent, so the schema is built here from
//! the lowered types rather than a second time in the checker. A schema
//! generation cannot be held to exactly is refused by name (`E0244`), and
//! the template's own words, with the shape line a typed answer adds, must
//! leave room in the model's context for an answer.

use crate::diagnostic::Diagnostic;
use corvid_ir::IrFile;
use corvid_types::{LoadedModel, LocalPrompt, ModelTable, Type, TypeError, TypeErrorKind};
use std::collections::HashMap;

/// The prompts `local_prompts` names, declared in `declared_in` (`None` for
/// the program's own file), checked against that file's `models`.
pub(crate) fn local_prompt_diagnostics(
    ir: &IrFile,
    local_prompts: &[LocalPrompt],
    models: &ModelTable,
    declared_in: Option<&std::path::Path>,
) -> Vec<Diagnostic> {
    let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let mut diagnostics = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for local in local_prompts {
        if !seen.insert((&local.prompt, &local.model)) {
            continue;
        }
        let Some(LoadedModel::Language(file)) = models.get(&local.model) else { continue };
        let Some(prompt) = ir.prompts.iter().find(|prompt| prompt.name == local.prompt && prompt.declared_in.as_deref() == declared_in) else {
            continue;
        };
        let refuse = |problem: String| {
            Diagnostic::from(TypeError::new(
                TypeErrorKind::LocalModelPrompt { prompt: local.prompt.clone(), model: local.model.clone(), problem },
                local.span,
            ))
        };
        let mut words = local.fixed_words.clone();
        // A stream of text is sent text by text with no schema, as the VM's
        // streaming dispatch sends it. A stream of another type is answered
        // as a hosted one is, one value held to the item type's schema.
        let schema = match &prompt.return_ty {
            Type::Stream(inner) if matches!(**inner, Type::String) => None,
            answers => corvid_prompt_format::reply_schema(answers, &types),
        };
        if let Some(schema) = schema {
            match held_to(&schema) {
                Ok(instruction) => words.push_str(&instruction),
                Err(problem) => {
                    diagnostics.push(refuse(problem));
                    continue;
                }
            }
        }
        let context = file.info().context_length;
        match file.prompt_token_count(&words) {
            Ok(count) if count >= context => {
                diagnostics.push(refuse(format!("its fixed text alone is {count} tokens, and the model's context holds {context}")))
            }
            Ok(_) => {}
            Err(error) => diagnostics.push(refuse(error.to_string())),
        }
    }
    diagnostics
}

/// The shape line a typed answer adds, when generation can be held to
/// `schema` exactly.
#[cfg(feature = "local-models")]
fn held_to(schema: &serde_json::Value) -> Result<String, String> {
    corvid_models::OutputConstraint::new(schema)?;
    Ok(corvid_models::shape_instruction(schema))
}

// A corvid without local models opens no GGUF file, so no prompt is
// routed to one and this is never reached.
#[cfg(not(feature = "local-models"))]
fn held_to(_schema: &serde_json::Value) -> Result<String, String> {
    Err("this corvid was built without local models".to_string())
}
