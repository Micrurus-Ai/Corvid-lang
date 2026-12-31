//! Typed values from request text: a query string, a form body or
//! command-line flags. Every field or parameter is read by the one
//! request-text rule (`corvid_vm::public_json::decode_request_text`):
//! a text type once, an `Option` left out when absent, a `List` by
//! repeating the name. `corvid serve` and `corvid act` both read
//! through here.

use std::collections::HashMap;

use corvid_driver::Value;
use corvid_ir::IrType;
use corvid_public_json::UnknownFields;
use corvid_public_json::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules, Why};
use corvid_resolve::DefId;
use corvid_types::Type;

/// Parse a URL query string (`a=1&b=x`) or a form's body into the declared
/// struct value, coercing each field from its string form (slice 52a).
/// `unknown` is what a name the struct does not declare is: refused in a
/// form a page posts, ignored in a query and in a verified delivery.
pub(crate) fn urlencoded_record(
    encoded: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    sent: Sent,
    unknown: UnknownFields,
) -> Result<Value, RefusedInput> {
    let given = urlencoded_values(encoded).map_err(|detail| text_refused_alone(sent, detail))?;
    record_from_values(&given, ty, types_by_id, sent, unknown)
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

/// The refusal for field `name` of type `ty` read from `given`, refused
/// for `why`. `label` is what a page calls the field, when the caller holds
/// it; without one it is made from `name`. The type
/// is named as the JSON decoder names it when it refuses a value there
/// (`corvid_public_json::text_type_name`), so a choice is its declared
/// name and never `struct`.
pub(crate) fn field_refused(
    given: &HashMap<String, Vec<String>>,
    sent: Sent,
    name: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    why: Why,
    label: Option<&str>,
) -> Refused {
    // A list is refused for one of its items, and that is the one shown.
    let item = match ty {
        Type::List(item) => Some(item.as_ref()),
        _ => None,
    };
    let raw = given.get(name).and_then(|texts| {
        corvid_public_json::request_text::refused_text(texts, item.is_some(), |text| item.is_some_and(|item| coerce_str_to_value(text, item, types_by_id).is_ok()))
    });
    Refused::text_refused(sent, name, why, raw, &corvid_public_json::text_type_name(ty, types_by_id), label)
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
    unknown: UnknownFields,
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
    // A form and a query are read by each field's JSON key, by the rule a
    // built server reads them by; a flag is a field's name.
    let by_key = match sent {
        Sent::Flag => std::borrow::Cow::Borrowed(given),
        _ => corvid_public_json::request_names::under_their_keys(given, &ir_type.fields),
    };
    let given = by_key.as_ref();
    // Every field is read, so every refused one is reported.
    let mut fields: Vec<(String, Value)> = Vec::new();
    let mut refusals = Refusals::default();
    for field in &ir_type.fields {
        if refusals.full() {
            break;
        }
        let name = corvid_public_json::request_names::name_in_request_text(field, sent);
        let value = match urlencoded_value(given, name, &field.ty, types_by_id) {
            Ok(value) => value,
            Err(why) => {
                refusals.add(field_refused(given, sent, name, &field.ty, types_by_id, why.in_a_place_held_to(field.refinement.as_ref()), Some(&field.shown_label())));
                continue;
            }
        };
        // The field's `where` refinement, by the rule and in the words the
        // JSON decoder and a built server's route runner use.
        let by_rule = refused_by_rule(given, sent, name, &field.ty, &value, types_by_id, |as_json| {
            corvid_public_json::refinement_violation_in(&ir_type.name, &corvid_public_json::request_names::path_in_request_text(name), field, as_json)
        });
        if let Some(refused) = by_rule {
            refusals.add(refused);
            continue;
        }
        fields.push((field.name.clone(), value));
    }
    let declares = |name: &str| ir_type.fields.iter().any(|field| corvid_public_json::request_names::name_in_request_text(field, sent) == name);
    for refused in corvid_public_json::request_text::undeclared_fields(given, sent, unknown, &ir_type.name, declares) {
        refusals.add(refused);
    }
    // `detail` names the first refused field as it is sent, whether or not
    // it has a `shown as`: the label is in its entry.
    if let Some(refused) = refusals.into_refusal(sent) {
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
    corvid_text::form_values(encoded)
}

/// One named value of form-encoded text, read as `ty` by the request
/// text rule: a text type is required once, an `Option` of one may be
/// left out, and a `List` of one repeats the name. A record's fields and
/// an action's parameters both read through it. A value that does not
/// read says why ([`Why`]), and nothing here words it.
pub(crate) fn urlencoded_value(
    given: &HashMap<String, Vec<String>>,
    name: &str,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Value, Why> {
    use corvid_types::text_parameters::QueryFieldShape;
    use corvid_public_json::request_text::{field_texts, FieldTexts};
    let plain = |ty: &Type| corvid_vm::public_json::has_plain_variants(ty, types_by_id);
    let read = |raw: &str, ty: &Type| coerce_str_to_value(raw, ty, types_by_id);
    let given = given.get(name).map(Vec::as_slice).unwrap_or(&[]);
    // A type no request text can carry: the checker refuses such a
    // declaration, so this is a backstop.
    let shape = corvid_types::text_parameters::query_field_shape(ty, &plain).ok_or(Why::NotAccepted)?;
    match (field_texts(given, shape)?, ty) {
        (FieldTexts::One(raw), Type::Option(inner)) if matches!(shape, QueryFieldShape::Optional(_)) => {
            Ok(Value::OptionSome(corvid_vm::value::BoxedValue::new(read(raw, inner)?)))
        }
        (FieldTexts::One(raw), ty) => read(raw, ty),
        (FieldTexts::Absent, _) => Ok(Value::OptionNone),
        (FieldTexts::Many(values), Type::List(inner)) => {
            let items = values.iter().map(|raw| read(raw, inner)).collect::<Result<Vec<_>, _>>()?;
            Ok(Value::List(corvid_driver::ListValue::new(items)))
        }
        _ => Err(Why::NotAccepted),
    }
}


/// Read request text (a path segment or one query value) as a value of
/// its declared type, through the public JSON decoder, so a `Decimal`,
/// time or plain variant reads exactly as in a JSON body. A type that
/// cannot be request text is refused here as the checker refuses it,
/// never passed on as text where another type was declared. Text that is
/// not a value of the type says why.
pub(crate) fn coerce_str_to_value(raw: &str, ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Result<Value, Why> {
    corvid_vm::public_json::decode_request_text(raw, ty, types_by_id).unwrap_or(Err(Why::NotAccepted))
}
