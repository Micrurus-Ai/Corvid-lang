//! A model's price (model prices MP-1): `input_cost_per_million` and
//! `output_cost_per_million`, dollar amounts, both or neither. The retired
//! per-token names are refused with the per-million amount to write, so no
//! price is silently dropped. Its cache prices (AI breadth B6c),
//! `cache_read_cost_per_million` and `cache_write_cost_per_million`, price
//! part of a call's prompt, so they need the other two.

use corvid_ast::{DimensionValue, ModelDecl, ModelField};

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
        let mut cache_prices = Vec::new();
        for field in &m.fields {
            let name = field.name.name.as_str();
            if corvid_ast::retired_model_price_field(name).is_some() {
                let per_token = match field.value {
                    DimensionValue::Cost(amount) | DimensionValue::Number(amount) => Some(amount),
                    _ => None,
                };
                let hint = corvid_ast::retired_model_price_hint(name, per_token).unwrap_or_default();
                self.errors.push(invalid(field, hint));
                continue;
            }
            let slot = match name {
                corvid_ast::MODEL_INPUT_PRICE_FIELD => Some(0),
                corvid_ast::MODEL_OUTPUT_PRICE_FIELD => Some(1),
                corvid_ast::MODEL_CACHE_READ_PRICE_FIELD | corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD => None,
                _ => continue,
            };
            match slot {
                Some(slot) => prices[slot] = Some(field),
                None => cache_prices.push(field),
            }
            if !matches!(field.value, DimensionValue::Cost(amount) if amount.is_finite() && amount >= 0.0) {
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
        if matches!(prices, [None, None]) {
            for field in cache_prices {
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
