//! A model's price (model prices MP-1): `input_cost_per_million` and
//! `output_cost_per_million`, dollar amounts, both or neither. The retired
//! per-token names are refused with the per-million amount to write, so no
//! price is silently dropped. Its cache prices (AI breadth B6c),
//! `cache_read_cost_per_million` and `cache_write_cost_per_million`, price
//! part of a call's prompt, so they need the other two. Its batch prices
//! (batch requests BR-3), `batch_input_cost_per_million` and
//! `batch_output_cost_per_million`, come as a pair and need the other two.

use corvid_ast::{DimensionValue, ModelDecl, ModelField};

use crate::effects::{CostNodeKind, CostTreeNode};

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind};

impl<'a> Checker<'a> {
    pub(super) fn check_model_prices(&mut self, m: &ModelDecl) {
        let invalid = |field: &ModelField, message: String| {
            TypeError::new(
                TypeErrorKind::ModelFieldInvalid { model: m.name.name.clone(), field: field.name.name.clone(), message },
                field.span,
            )
        };
        let mut prices = [None, None];
        let mut batch_prices = [None, None];
        let mut cache_prices = Vec::new();
        for field in &m.fields {
            let name = field.name.name.as_str();
            if corvid_ast::retired_model_price_field(name).is_some() {
                let per_token = match field.value {
                    DimensionValue::Cost(amount) => Some(amount.to_float()),
                    DimensionValue::Number(amount) => Some(amount),
                    _ => None,
                };
                let hint = corvid_ast::retired_model_price_hint(name, per_token).unwrap_or_default();
                self.errors.push(invalid(field, hint));
                continue;
            }
            match name {
                corvid_ast::MODEL_INPUT_PRICE_FIELD => prices[0] = Some(field),
                corvid_ast::MODEL_OUTPUT_PRICE_FIELD => prices[1] = Some(field),
                corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD => batch_prices[0] = Some(field),
                corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD => batch_prices[1] = Some(field),
                corvid_ast::MODEL_CACHE_READ_PRICE_FIELD | corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD => cache_prices.push(field),
                _ => continue,
            }
            if !matches!(field.value, DimensionValue::Cost(amount) if amount >= corvid_decimal::Decimal::ZERO) {
                self.errors.push(invalid(
                    field,
                    format!("`{name}` is a dollar amount for a million tokens, such as `$0.15`"),
                ));
            }
        }
        let missing = match prices {
            [Some(present), None] => Some((present, corvid_ast::MODEL_OUTPUT_PRICE_FIELD)),
            [None, Some(present)] => Some((present, corvid_ast::MODEL_INPUT_PRICE_FIELD)),
            _ => None,
        };
        if let Some((present, missing)) = missing {
            self.errors.push(invalid(
                present,
                format!(
                    "a model with `{}` also needs `{missing}`: a call is priced by both its prompt and its completion tokens",
                    present.name.name
                ),
            ));
        }
        let batch_missing = match batch_prices {
            [Some(present), None] => Some((present, corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD)),
            [None, Some(present)] => Some((present, corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD)),
            _ => None,
        };
        if let Some((present, missing)) = batch_missing {
            self.errors.push(invalid(
                present,
                format!(
                    "a model with `{}` also needs `{missing}`: a batch call is priced by both its prompt and its completion tokens",
                    present.name.name
                ),
            ));
        }
        if matches!(prices, [None, None]) {
            for field in cache_prices.into_iter().chain(batch_prices.into_iter().flatten()) {
                self.errors.push(invalid(
                    field,
                    format!(
                        "`{}` prices part of a call's prompt, so the model also needs `{}` and `{}`",
                        field.name.name,
                        corvid_ast::MODEL_INPUT_PRICE_FIELD,
                        corvid_ast::MODEL_OUTPUT_PRICE_FIELD
                    ),
                ));
            }
        }
    }

    /// `with provider_cache` on a prompt that can reach a model declared with
    /// a price but no `cache_write_cost_per_million` (AI breadth B6c): a cache
    /// write can cost more than an ordinary prompt token, so its calls could
    /// not be charged to a budget.
    pub(super) fn check_cache_write_prices(&mut self, prompt: &corvid_ast::PromptDecl, span: corvid_ast::Span) {
        for model in prompt.named_models() {
            let Some(corvid_resolve::Binding::Decl(id)) = self.bindings.get(&model.span) else { continue };
            let Some(declared) = self.models_by_id.get(id).copied() else { continue };
            let has = |name: &str| declared.fields.iter().any(|field| field.name.name == name);
            if has(corvid_ast::MODEL_INPUT_PRICE_FIELD) && !has(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD) {
                self.errors.push(TypeError::new(
                    TypeErrorKind::CacheWritePriceMissing { prompt: prompt.name.name.clone(), model: model.name.clone() },
                    span,
                ));
            }
        }
    }
}

/// The prompts in a budgeted agent's call tree, in this file, that can call a
/// declared model with a billed provider and no price, with that model
/// (model prices MP-2). The tree is the cost analysis's own, so the check
/// covers exactly the prompts the budget is charged for. A prompt that names
/// no model takes it at run time, where the runtime refuses an unpriced
/// billed call under a budget instead.
pub(crate) fn unpriced_billed_models<'f>(
    tree: &CostTreeNode,
    file: &'f corvid_ast::File,
) -> Vec<(&'f corvid_ast::PromptDecl, &'f corvid_ast::Ident)> {
    let mut prompt_names = Vec::new();
    collect_prompts(tree, &mut prompt_names);
    let mut found: Vec<(&corvid_ast::PromptDecl, &corvid_ast::Ident)> = Vec::new();
    for name in prompt_names {
        // A prompt declared as a method is in the tree as `Type.method`.
        let Some(prompt) = file.decls.iter().find_map(|decl| match decl {
            corvid_ast::Decl::Prompt(prompt) if prompt.name.name == name => Some(prompt),
            corvid_ast::Decl::Extend(ext) => ext.methods.iter().find_map(|method| {
                let method = crate::effects::MethodDecl { type_name: ext.type_name.name.as_str(), kind: &method.kind };
                method.prompt().filter(|_| method.label() == name)
            }),
            _ => None,
        }) else {
            continue;
        };
        for model in prompt.named_models() {
            let unpriced = file.decls.iter().any(|decl| matches!(decl, corvid_ast::Decl::Model(declared)
                if declared.name.name == model.name && bills_without_a_price(declared)));
            let seen = found.iter().any(|(p, m)| p.name.name == prompt.name.name && m.name == model.name);
            if unpriced && !seen {
                found.push((prompt, model));
            }
        }
    }
    found
}

fn collect_prompts(node: &CostTreeNode, out: &mut Vec<String>) {
    if node.kind == CostNodeKind::Prompt && node.file.is_none() && !out.contains(&node.name) {
        out.push(node.name.clone());
    }
    for child in &node.children {
        collect_prompts(child, out);
    }
}

/// A model served by a provider that bills per token, with no price. A model
/// with no `provider:` is served by whatever adapter answers to its name,
/// which the checker cannot see; the runtime holds its calls to a price.
/// The prompts that route by `requires:` and the declared models they could
/// choose that a billed provider serves with no price (declared model
/// routing DM-1). Routing picks the cheapest candidate, and an unpriced one
/// would rank as free, so each pair is refused rather than assumed to cost
/// nothing. A candidate is a declared language model with a provider and the
/// provider's id for it, whose capability meets the requirement.
pub(crate) fn unpriced_routing_candidates(file: &corvid_ast::File) -> Vec<(&corvid_ast::PromptDecl, &ModelDecl)> {
    let has = |model: &ModelDecl, field: &str| model.fields.iter().any(|f| f.name.name == field);
    let capability = |model: &ModelDecl| {
        model.fields.iter().find_map(|f| match &f.value {
            DimensionValue::Name(value) if f.name.name == "capability" => Some(value.clone()),
            _ => None,
        })
    };
    let candidates: Vec<&ModelDecl> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Model(model) => Some(model),
            _ => None,
        })
        .filter(|model| has(model, "provider") && has(model, "name"))
        .filter(|model| ["embeds", "transcribes", "speaks", "draws"].iter().all(|field| !has(model, field)))
        .collect();
    let mut found = Vec::new();
    for decl in &file.decls {
        let corvid_ast::Decl::Prompt(prompt) = decl else { continue };
        let Some(required) = &prompt.capability_required else { continue };
        for model in &candidates {
            if corvid_ast::capability_satisfies(capability(model).as_deref(), &required.name) && bills_without_a_price(model) {
                found.push((prompt, *model));
            }
        }
    }
    found
}

fn bills_without_a_price(model: &ModelDecl) -> bool {
    let provider = model.fields.iter().find_map(|field| match &field.value {
        DimensionValue::Name(provider) if field.name.name == "provider" => Some(provider.as_str()),
        _ => None,
    });
    let priced = model.fields.iter().any(|field| field.name.name == corvid_ast::MODEL_INPUT_PRICE_FIELD);
    provider.is_some_and(|provider| !crate::UNBILLED_MODEL_PROVIDERS.contains(&provider)) && !priced
}
