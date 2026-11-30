//! A model's price (model prices MP-1): `input_cost_per_million` and
//! `output_cost_per_million`, dollar amounts, both or neither. The retired
//! per-token names are refused with the per-million amount to write, so no
//! price is silently dropped.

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
                corvid_ast::MODEL_INPUT_PRICE_FIELD => 0,
                corvid_ast::MODEL_OUTPUT_PRICE_FIELD => 1,
                _ => continue,
            };
            prices[slot] = Some(field);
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
    }
}
