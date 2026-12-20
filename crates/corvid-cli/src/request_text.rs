//! Typed values from request text: a query string, a form body or
//! command-line flags. Every field or parameter is read by the one
//! request-text rule (`corvid_vm::public_json::decode_request_text`):
//! a text type once, an `Option` left out when absent, a `List` by
//! repeating the name. `corvid serve` and `corvid act` both read
//! through here.

use std::collections::HashMap;

use corvid_driver::Value;
use corvid_ir::IrType;
use corvid_public_json::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules};
use corvid_resolve::DefId;
use corvid_types::Type;

/// Parse a URL query string (`a=1&b=x`) into the declared query struct
/// value, coercing each field from its string form (slice 52a).
pub(crate) fn urlencoded_record(
    encoded: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    sent: Sent,
) -> Result<Value, RefusedInput> {
    let given = urlencoded_values(encoded).map_err(|detail| text_refused_alone(sent, detail))?;
    record_from_values(&given, ty, types_by_id, sent)
}

/// A refusal of the text that was `sent` as a whole, naming no field. A
/// refusal of fields is a [`RefusedInput`] too: every refused field, and
/// the first's sentence beside them, as a request has always been told
/// (docs/proposals/one-shape-for-a-refused-input.md).
pub(crate) fn text_refused_alone(sent: Sent, detail: String) -> RefusedInput {
    RefusedInput::whole(error_code(sent, WhichRules::BuiltIn), detail)
}

/// Every refusal while reading fields, the first first.
#[derive(Default)]
pub(crate) struct Refusals {
    refused: Vec<Refused>,
}

impl Refusals {
    pub(crate) fn add(&mut self, refused: Refused) {
        if self.refused.len() < corvid_public_json::MOST_REFUSED {
            self.refused.push(refused);
        }
        // What places a value left to a calc rule among these.
        corvid_public_json::note_refused_so_far(self.refused.len());
    }

    pub(crate) fn full(&self) -> bool {
        self.refused.len() >= corvid_public_json::MOST_REFUSED
    }

    /// The refusal of what was `sent`, when a field was refused.
    pub(crate) fn into_refusal(self, sent: Sent) -> Option<RefusedInput> {
        RefusedInput::new(error_code(sent, WhichRules::BuiltIn), self.refused)
    }
}

/// The refusal for field `name` of type `ty` read from `given`, which
/// `sentence` says. `label` is the field's `shown as`, when it has one.
pub(crate) fn field_refused(given: &HashMap<String, Vec<String>>, sent: Sent, name: &str, ty: &Type, sentence: &str, rule: Option<&str>, label: Option<&str>) -> Refused {
    let raw = given.get(name).and_then(|texts| texts.first()).map(String::as_str);
    let rule = rule.map(str::to_string).unwrap_or_else(|| ty.display_name());
    Refused::text_as_said(sent, name, sentence, raw, &rule, label)
}

/// The refusal of `value`, read from the text `given` under `name` as a
/// `ty`, when the `where` rule of its field or parameter refuses it.
/// `check` is that rule's check (`corvid_public_json::refinement_violation_in`
/// for a record's field, `parameter_refinement_violation` for an action's
/// parameter), asked of the value in its public JSON form, as a JSON
/// body's is: a value left to a calc rule is read back from it when
/// another field is refused. What was found is the one text that was
/// sent, or for a list what the rule measured. The refusal is named as
/// the check names it: a field by its `shown as` or the label made from
/// its name, a parameter by the label made from its name.
pub(crate) fn refused_by_rule(
    given: &HashMap<String, Vec<String>>,
    sent: Sent,
    name: &str,
    ty: &Type,
    value: &Value,
    types_by_id: &HashMap<DefId, &IrType>,
    check: impl FnOnce(&serde_json::Value) -> Option<corvid_public_json::JsonDecodeError>,
) -> Option<Refused> {
    let as_json = corvid_vm::encode_public_json(value, ty, types_by_id).unwrap_or_else(|_| corvid_vm::value_to_json(value));
    let error = check(&as_json)?;
    let raw = match value {
        Value::List(_) => None,
        _ => given.get(name).and_then(|texts| texts.first()).map(String::as_str),
    };
    Some(Refused::text_by_rule(sent, name, raw, &error, None))
}

/// The declared record `ty` from text values already collected by name,
/// such as a form body's pairs or command-line flags.
pub(crate) fn record_from_values(
    given: &HashMap<String, Vec<String>>,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    sent: Sent,
) -> Result<Value, RefusedInput> {
    let source = sent.word();
    let def_id = match ty {
        Type::Struct(id) => id,
        Type::ImportedStruct(record) => &record.def_id,
        _ => return Err(text_refused_alone(sent, format!("{source} type must be a struct"))),
    };
    let ir_type = types_by_id
        .get(def_id)
        .copied()
        .ok_or_else(|| text_refused_alone(sent, format!("unknown {source} struct type")))?;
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
                refusals.add(field_refused(given, sent, &field.name, &field.ty, &sentence, None, field.label.as_deref()));
                continue;
            }
        };
        // The field's `where` refinement, by the rule and in the words the
        // JSON decoder and a built server's route runner use.
        let by_rule = refused_by_rule(given, sent, &field.name, &field.ty, &value, types_by_id, |as_json| {
            corvid_public_json::refinement_violation_in(&ir_type.name, &field.name, field, as_json)
        });
        if let Some(refused) = by_rule {
            refusals.add(refused);
            continue;
        }
        fields.push((field.name.clone(), value));
    }
    if let Some(refused) = refusals.into_refusal(sent) {
        // A field with a `shown as` label is named by it in `detail`.
        let labelled = refused.refused().first().and_then(|first| corvid_runtime::refused_form::labelled_sentence(&ir_type.fields, &first.entry()));
        return Err(match labelled {
            Some(words) => refused.said(words),
            None => refused,
        });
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
    corvid_text::form_values(encoded)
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


/// Read request text (a path segment or one query value) as a value of
/// its declared type, through the public JSON decoder, so a `Decimal`,
/// time or plain variant reads exactly as in a JSON body. A type that
/// cannot be request text is refused here as the checker refuses it,
/// never passed on as text where another type was declared.
pub(crate) fn coerce_str_to_value(raw: &str, ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Result<Value, String> {
    corvid_vm::public_json::decode_request_text(raw, ty, types_by_id)
        .unwrap_or_else(|| Err(format!("`{}` cannot be read from request text", ty.display_name())))
}
