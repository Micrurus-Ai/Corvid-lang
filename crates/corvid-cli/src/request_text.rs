//! Typed values from request text: a query string, a form body or
//! command-line flags. Every field or parameter is read by the one
//! request-text rule (`corvid_vm::public_json::decode_request_text`):
//! a text type once, an `Option` left out when absent, a `List` by
//! repeating the name. `corvid serve` and `corvid act` both read
//! through here.

use std::collections::HashMap;

use corvid_driver::Value;
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;

/// Parse a URL query string (`a=1&b=x`) into the declared query struct
/// value, coercing each field from its string form (slice 52a).
pub(crate) fn urlencoded_record(
    encoded: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    source: &str,
) -> Result<Value, TextRefused> {
    let given = urlencoded_values(encoded).map_err(TextRefused::alone)?;
    record_from_values(&given, ty, types_by_id, source)
}

/// Why request text was refused: the first refusal's sentence, as a
/// request has always been told, and every refused field as the
/// `refused` entries a refused JSON value has
/// (docs/proposals/one-answer-for-every-refused-value.md).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextRefused {
    pub(crate) detail: String,
    pub(crate) refused: Vec<serde_json::Value>,
}

impl TextRefused {
    /// A refusal of the text as a whole, naming no field.
    pub(crate) fn alone(detail: String) -> Self {
        Self { detail, refused: Vec::new() }
    }

    /// The 400 body for `error`: `detail`, and `refused` when a field
    /// was named.
    pub(crate) fn body(&self, error: &str) -> serde_json::Value {
        let mut body = serde_json::json!({ "error": error, "detail": self.detail });
        if !self.refused.is_empty() {
            body["refused"] = serde_json::Value::Array(self.refused.clone());
        }
        body
    }
}

impl std::fmt::Display for TextRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail)
    }
}

/// Every refusal while reading fields, the first first.
#[derive(Default)]
pub(crate) struct Refusals {
    first: Option<String>,
    refused: Vec<serde_json::Value>,
}

impl Refusals {
    pub(crate) fn add(&mut self, sentence: String, entry: serde_json::Value) {
        if self.refused.len() < corvid_public_json::MOST_REFUSED {
            self.refused.push(entry);
        }
        self.first.get_or_insert(sentence);
    }

    pub(crate) fn full(&self) -> bool {
        self.refused.len() >= corvid_public_json::MOST_REFUSED
    }

    pub(crate) fn into_refusal(self) -> Option<TextRefused> {
        self.first.map(|detail| TextRefused { detail, refused: self.refused })
    }
}

/// The refusal for field `name` of type `ty` read from `given`.
pub(crate) fn field_refused(given: &HashMap<String, Vec<String>>, source: &str, name: &str, ty: &Type, sentence: &str, rule: Option<&str>) -> serde_json::Value {
    let raw = given.get(name).and_then(|texts| texts.first()).map(String::as_str);
    let rule = rule.map(str::to_string).unwrap_or_else(|| ty.display_name());
    corvid_public_json::request_text::refused_text_entry(source, name, sentence, raw, &rule)
}

/// The declared record `ty` from text values already collected by name,
/// such as a form body's pairs or command-line flags.
pub(crate) fn record_from_values(
    given: &HashMap<String, Vec<String>>,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    source: &str,
) -> Result<Value, TextRefused> {
    let def_id = match ty {
        Type::Struct(id) => id,
        Type::ImportedStruct(record) => &record.def_id,
        _ => return Err(TextRefused::alone(format!("{source} type must be a struct"))),
    };
    let ir_type = types_by_id
        .get(def_id)
        .copied()
        .ok_or_else(|| TextRefused::alone(format!("unknown {source} struct type")))?;
    // Every field is read, so every refused one is reported.
    let mut fields: Vec<(String, Value)> = Vec::new();
    let mut refusals = Refusals::default();
    for field in &ir_type.fields {
        if refusals.full() {
            break;
        }
        let value = match urlencoded_value(given, &field.name, &field.ty, types_by_id, source) {
            Ok(value) => value,
            Err(sentence) => {
                let entry = field_refused(given, source, &field.name, &field.ty, &sentence, None);
                refusals.add(sentence, entry);
                continue;
            }
        };
        // The field's `where` refinement, by the rule and in the words the
        // JSON decoder and a built server's route runner use.
        if let Some(error) = corvid_public_json::refinement_violation(&field.name, field, &corvid_vm::value_to_json(&value)) {
            let raw = match &value {
                Value::List(_) => None,
                _ => given.get(&field.name).and_then(|texts| texts.first()).map(String::as_str),
            };
            let problem = corvid_public_json::request_text::decoded_text_refused(raw, &error);
            let sentence = corvid_public_json::request_text::field_text_refused(source, &field.name, &problem);
            let entry = corvid_public_json::request_text::refused_rule_entry(source, &field.name, &sentence, raw, &error);
            refusals.add(sentence, entry);
            continue;
        }
        fields.push((field.name.clone(), value));
    }
    if let Some(refused) = refusals.into_refusal() {
        return Err(refused);
    }
    Ok(Value::Struct(corvid_driver::StructValue::new(
        ir_type.id,
        ir_type.name.clone(),
        fields,
    )))
}

/// Every value under each name of form-encoded text, in order: a `List`
/// reads them all, and a name of one value refuses being given twice.
pub(crate) fn urlencoded_values(encoded: &str) -> Result<HashMap<String, Vec<String>>, String> {
    let mut given: HashMap<String, Vec<String>> = HashMap::new();
    for pair in encoded.split('&').filter(|s| !s.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        given.entry(urldecode(key)?).or_default().push(urldecode(value)?);
    }
    Ok(given)
}

/// One named value of form-encoded text, read as `ty` by the request
/// text rule: a text type is required once, an `Option` of one may be
/// left out, and a `List` of one repeats the name. A record's fields and
/// an action's parameters both read through it.
pub(crate) fn urlencoded_value(
    given: &HashMap<String, Vec<String>>,
    name: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    source: &str,
) -> Result<Value, String> {
    use corvid_types::text_parameters::QueryFieldShape;
    use corvid_public_json::request_text::{field_cannot_be_text, field_text_refused, field_texts, FieldTexts};
    let plain = |ty: &Type| corvid_vm::public_json::has_plain_variants(ty, types_by_id);
    let read = |raw: &str, ty: &Type| coerce_str_to_value(raw, ty, types_by_id).map_err(|e| field_text_refused(source, name, &e));
    let given = given.get(name).map(Vec::as_slice).unwrap_or(&[]);
    let shape = corvid_types::text_parameters::query_field_shape(ty, &plain).ok_or_else(|| field_cannot_be_text(source, name))?;
    match (field_texts(given, shape, source, name)?, ty) {
        (FieldTexts::One(raw), Type::Option(inner)) if matches!(shape, QueryFieldShape::Optional(_)) => {
            Ok(Value::OptionSome(corvid_vm::value::BoxedValue::new(read(raw, inner)?)))
        }
        (FieldTexts::One(raw), ty) => read(raw, ty),
        (FieldTexts::Absent, _) => Ok(Value::OptionNone),
        (FieldTexts::Many(values), Type::List(inner)) => {
            let items = values.iter().map(|raw| read(raw, inner)).collect::<Result<Vec<_>, _>>()?;
            Ok(Value::List(corvid_driver::ListValue::new(items)))
        }
        _ => Err(field_cannot_be_text(source, name)),
    }
}

/// Decode form-encoded query text as UTF-8 after expanding percent escapes.
/// A query-string or form-body value: `corvid_text::decode_form_component`,
/// where `+` is a space.
pub(crate) fn urldecode(s: &str) -> Result<String, String> {
    corvid_text::decode_form_component(s)
}

pub(crate) fn coerce_str_to_value(raw: &str, ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Result<Value, String> {
    corvid_vm::public_json::decode_request_text(raw, ty, types_by_id)
        .unwrap_or_else(|| Err(format!("`{}` cannot be read from request text", ty.display_name())))
}
