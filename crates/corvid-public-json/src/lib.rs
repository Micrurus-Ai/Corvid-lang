//! The public JSON mapping between Corvid values and ordinary JSON.
//!
//! This is the shape Corvid promises to code outside the program:
//! HTTP request and response bodies, the published OpenAPI schemas,
//! and `T.from_json(text)` / `value.to_json()`. It follows the JSON
//! conventions other ecosystems use:
//!
//! | Corvid                 | JSON                                              |
//! | ---------------------- | ------------------------------------------------- |
//! | `Int`                  | integer (a fraction or out-of-range value fails)  |
//! | `Float`                | number (integers are accepted; one that is not zero but reads as zero fails) |
//! | `String`, `Bool`       | string, boolean                                   |
//! | `Nothing`              | `null`                                            |
//! | record                 | object; an `Option` field may be `null` or absent |
//! | `Option<T>`            | the `T` value, or `null` for `None`               |
//! | `List<T>`              | array                                             |
//! | `Map<String, V>`       | object                                            |
//! | `Map<K, V>` (other K)  | array of `[key, value]` pairs                     |
//! | `Result<T, E>`         | `{"tag": "ok", "ok": T}` or `{"tag": "err", "err": E}`; `tag` is optional on input |
//! | sum type               | `{"tag": "variant", "type": …, "variant": …, "fields": [...]}` |
//! | `Grounded<T>`          | `{"value": T, "sources": [...]}` (encode only)    |
//! | `Uncertain<T>`         | `{"value": T, "confidence": 0.62}`               |
//! | `JsonValue`            | the JSON itself                                   |
//! | `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale` | a string in the type's exact canonical text; see [`text_scalar`] |
//!
//! Decoding never fabricates provenance: a `Grounded<T>` target is
//! rejected, because JSON text cannot prove where a value came from.
//!
//! The decoder is written once, against the [`ValueBuilder`] trait.
//! The interpreter builds its own values and the native runtime builds
//! native heap objects, so the two targets accept the same JSON and
//! report the same path, expectation and finding for every failure.

pub mod action_input_refusals;
pub mod calc_rule_answers;
mod calc_fields;
mod calc_rules;
mod decimal_places;
mod decode;
mod encode;
mod error;
pub mod number_text;
pub mod plan;
pub mod refusal_words;
pub mod refused_input;
pub mod repeated_keys;
pub mod request_text;
pub mod returned_refusal;
pub mod request_names;
mod rule_breach;
pub mod schema;
pub mod sent_json;
pub mod text_pattern;
pub mod text_scalar;

pub use calc_rules::{calc_rule_expected, calc_rule_unchecked, caller_checks_calc_rules, leaving_calc_rules_and_listing_them, leaving_calc_rules_to_the_caller, note_refused_so_far, passing_over_under, refused_so_far, PassedOver};
pub use calc_fields::{for_each_calc_field, CalcField};
pub use decimal_places::{can_hold_a_decimal, decimal_places};
pub use decode::{decode, decode_entries_in_order, decode_every_refusal, decode_parameter_every_refusal, FIELD_MISSING, PARAMETER_MISSING, decode_text, has_json_form, is_result_form, no_json_form, parameter_refinement_violation, path_under, push_path_key, refinement_violation, refinement_violation_in, text_type_name, type_name, why_a_rule_refuses, ValueBuilder};
pub use encode::{encode, encode_shown_to_a_model, encode_text, variant_json, ValueReader, REDACTED_SECRET};
pub use error::{conflict_decl, failure_decl, failure_kind_decl, json_error_decl, model_outputs_decl, parse_json_text, read_json_text, ranked_decl, declared_name, refused_decl, response_mismatch, segment_decl, text_chunk_decl, unusable_answer, JsonDecodeError, UnknownFields, MOST_REFUSED};
pub use rule_breach::{rule_breach, RuleSubject};
pub use plan::{builder_shapes, reachable_types, DecodePlan, Shape};

/// A model's reply as the JSON to decode for type `ty`. A provider that
/// answers in text gives the JSON as a string: `"42"` for an `Int`,
/// `"{...}"` for a record. When `ty`'s public form is not itself a JSON
/// string, a string reply holding JSON text is that JSON. A reply for a
/// text-shaped type (a `String`, a `Decimal`, a time value, or an
/// `Option` of one) is read as it came. Both tiers read prompt replies
/// through this one rule.
pub fn model_reply(value: serde_json::Value, ty: &corvid_types::Type) -> serde_json::Value {
    use corvid_types::Type;
    fn text_shaped(ty: &Type) -> bool {
        match ty {
            Type::String => true,
            Type::Option(inner) | Type::Grounded(inner) | Type::Tainted(inner) | Type::Uncertain(inner) => text_shaped(inner),
            other => text_scalar::name(other).is_some(),
        }
    }
    match value {
        serde_json::Value::String(text) if !text_shaped(ty) => {
            serde_json::from_str(text.trim()).unwrap_or(serde_json::Value::String(text))
        }
        other => other,
    }
}

