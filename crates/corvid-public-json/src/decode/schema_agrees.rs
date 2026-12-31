//! The published description of a choice is held to the reader and the
//! writer: what [`crate::schema::sum_sent`] allows is what `decode` reads,
//! and what the encoder writes is what [`crate::schema::sum`] allows.
//!
//! Each sample choice is tried with a set of values made by rule: every
//! option's name and near misses as a string, and every object that can be
//! made by leaving out, getting right or getting wrong each of the four
//! keys. Nothing is listed by hand per type, so a new form the reader takes
//! (or stops taking) without the description following fails here.

use super::tests::Counting;
use super::*;
use crate::schema;
use corvid_ast::Span;
use corvid_ir::IrEnumVariant;
use serde_json::json;

/// Whether `value` is allowed by `schema`, for the keywords a choice's
/// description is written with.
fn allows(schema: &J, value: &J) -> bool {
    if let Some(options) = schema.get("oneOf").and_then(J::as_array) {
        return options.iter().filter(|option| allows(option, value)).count() == 1;
    }
    if schema.get("const").is_some_and(|constant| constant != value) {
        return false;
    }
    if schema.get("enum").and_then(J::as_array).is_some_and(|names| !names.contains(value)) {
        return false;
    }
    let kind = match value {
        J::Null => "null",
        J::Bool(_) => "boolean",
        J::Number(_) => "integer",
        J::String(_) => "string",
        J::Array(_) => "array",
        J::Object(_) => "object",
    };
    if schema.get("type").and_then(J::as_str).is_some_and(|wanted| wanted != kind) {
        return false;
    }
    if let J::Object(object) = value {
        let required = schema.get("required").and_then(J::as_array).into_iter().flatten();
        if required.into_iter().any(|key| !object.contains_key(key.as_str().unwrap())) {
            return false;
        }
        let described = |key: &str| schema.get("properties").and_then(|properties| properties.get(key));
        if object.iter().any(|(key, held)| described(key).is_some_and(|property| !allows(property, held))) {
            return false;
        }
    }
    if let J::Array(items) = value {
        let count = items.len() as u64;
        let within = |bound: &str, holds: fn(u64, u64) -> bool| schema.get(bound).and_then(J::as_u64).map_or(true, |limit| holds(count, limit));
        if !within("minItems", |count, least| count >= least) || !within("maxItems", |count, most| count <= most) {
            return false;
        }
        let each = schema.get("prefixItems").and_then(J::as_array).into_iter().flatten();
        if each.zip(items).any(|(item, held)| !allows(item, held)) {
            return false;
        }
    }
    true
}

fn option(name: &str, payload: &[Type]) -> IrEnumVariant {
    let span = Span::new(0, 0);
    let fields = payload
        .iter()
        .map(|ty| IrField { name: "of".into(), ty: ty.clone(), refinement: None, label: None, json_key: None, span })
        .collect();
    IrEnumVariant { name: name.into(), fields, status: None, span }
}

/// A plain choice, a plain choice of one option, a choice with one option
/// that carries data, and a choice whose every option does.
fn samples() -> Vec<IrType> {
    let choice = |name: &str, variants: Vec<IrEnumVariant>| IrType { id: DefId(1), name: name.into(), fields: vec![], variants, span: Span::new(0, 0) };
    vec![
        choice("Season", vec![option("Spring", &[]), option("Summer", &[]), option("Autumn", &[])]),
        choice("Only", vec![option("This", &[])]),
        choice("Step", vec![option("Wait", &[]), option("Move", &[Type::Int])]),
        choice("Outcome", vec![option("Saved", &[Type::Int]), option("Changed", &[Type::Int, Type::String])]),
    ]
}

/// The description of `ty`, its options put together by `sum`: the
/// request's ([`schema::sum_sent`]) or the answer's ([`schema::sum`]).
fn described(ty: &IrType, sum: fn(Vec<J>) -> J) -> J {
    let of = |field: &IrField| match field.ty {
        Type::Int => schema::int(),
        _ => json!({ "type": "string" }),
    };
    sum(ty.variants.iter().map(|variant| schema::variant(&ty.name, &variant.name, variant.fields.iter().map(of).collect())).collect())
}

/// A payload `variant` takes.
fn payload(variant: &IrEnumVariant) -> Vec<J> {
    variant.fields.iter().map(|field| if field.ty == Type::Int { json!(7) } else { json!("seven") }).collect()
}

/// Values to try as a `ty`, made by rule. Each is paired with whether it
/// holds a key the description does not name.
fn candidates(ty: &IrType) -> Vec<(J, bool)> {
    let mut tried: Vec<(J, bool)> = [json!(null), json!(7), json!(true), json!([]), json!({}), json!(""), json!("Nope")].into_iter().map(|value| (value, false)).collect();
    let mut names: Vec<J> = Vec::new();
    for variant in &ty.variants {
        let name = variant.name.as_str();
        names.extend([json!(name), json!(name.to_lowercase()), json!(format!(" {name}"))]);
        tried.push((json!([name]), false));
    }
    names.extend([json!("Nope"), json!(7)]);
    tried.extend(names.iter().filter(|name| name.is_string()).map(|name| (name.clone(), false)));
    // `None` leaves the key out.
    let tags = [None, Some(json!("variant")), Some(json!("other")), Some(json!(null))];
    let types = [None, Some(json!(ty.name)), Some(json!("Other"))];
    let mut payloads: Vec<Option<J>> = vec![None, Some(json!([])), Some(json!([1])), Some(json!(["one"])), Some(json!([1, 2])), Some(json!("fields"))];
    payloads.extend(ty.variants.iter().map(|variant| Some(J::Array(payload(variant)))));
    for name in &names {
        for tag in &tags {
            for type_name in &types {
                for fields in &payloads {
                    for extra in [false, true] {
                        let mut object = serde_json::Map::new();
                        object.insert("variant".into(), name.clone());
                        for (key, held) in [("tag", tag), ("type", type_name), ("fields", fields)] {
                            if let Some(held) = held {
                                object.insert(key.into(), held.clone());
                            }
                        }
                        if extra {
                            object.insert("note".into(), json!("x"));
                        }
                        tried.push((J::Object(object), extra));
                    }
                }
            }
        }
    }
    tried
}

fn reads(ty: &IrType, value: &J) -> bool {
    let by_id: HashMap<DefId, &IrType> = HashMap::from([(ty.id, ty)]);
    decode(value, &Type::Struct(ty.id), &by_id, UnknownFields::Reject, &mut Counting::default()).is_ok()
}

/// What a request's description allows is what the reader takes, both
/// ways, for every value tried.
#[test]
fn a_request_may_send_exactly_what_the_reader_takes() {
    for ty in samples() {
        let sent = described(&ty, schema::sum_sent);
        let (mut taken, mut refused) = (0, 0);
        for (value, holds_an_unnamed_key) in candidates(&ty) {
            let read = reads(&ty, &value);
            if holds_an_unnamed_key {
                // A route's reader refuses a key it does not know, and a
                // choice's description does not yet say so. Whatever is
                // read is still allowed.
                assert!(!read, "`{}` read {value}", ty.name);
                continue;
            }
            assert_eq!(allows(&sent, &value), read, "`{}`: {value} against {sent}", ty.name);
            if read { taken += 1 } else { refused += 1 }
        }
        assert!(taken >= ty.variants.len() && refused > taken, "`{}`: {taken} taken, {refused} refused", ty.name);
    }
}

/// The name is read for a plain choice and is the first form its
/// request's description gives; a choice with data has the one form.
#[test]
fn a_plain_choices_name_is_the_first_form_a_request_is_told() {
    for ty in samples() {
        let sent = described(&ty, schema::sum_sent);
        let answered = described(&ty, schema::sum);
        let names: Vec<&str> = ty.variants.iter().map(|variant| variant.name.as_str()).collect();
        if is_plain_choice(&ty) {
            assert_eq!(sent["oneOf"][0], json!({ "type": "string", "enum": names }), "{sent}");
            assert_eq!(sent["oneOf"].as_array().unwrap()[1..], answered["oneOf"].as_array().unwrap()[..], "the object for each option follows: {sent}");
        } else {
            assert_eq!(sent, answered, "`{}` has one form", ty.name);
        }
        for name in names {
            assert_eq!(reads(&ty, &json!(name)), is_plain_choice(&ty), "`{}` from \"{name}\"", ty.name);
            assert_eq!(allows(&sent, &json!(name)), is_plain_choice(&ty), "{sent}");
        }
    }
}

/// An answer's description allows what the encoder writes, the object
/// with its four keys, and never the name alone; and what is answered can
/// be sent back.
#[test]
fn an_answer_is_described_as_the_object_the_encoder_writes() {
    for ty in samples() {
        let sent = described(&ty, schema::sum_sent);
        let answered = described(&ty, schema::sum);
        for variant in &ty.variants {
            let written = crate::variant_json(&ty.name, &variant.name, payload(variant));
            assert_eq!(written.as_object().map(|object| object.len()), Some(4), "{written}");
            assert!(allows(&answered, &written), "{written} against {answered}");
            assert!(allows(&sent, &written) && reads(&ty, &written), "{written} sent back");
            assert!(!allows(&answered, &json!(variant.name)), "an answer never writes the name alone: {answered}");
        }
    }
}
