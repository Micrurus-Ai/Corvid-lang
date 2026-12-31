//! [`has_json_form`] agrees with [`decode`]: a type it says has no form is
//! never read from JSON, and is refused with the decoder's words for a
//! type with no form; a type it says has one is read from some JSON, or refused for
//! what was sent and not for the type. It judges the type itself, so a
//! list, an option or a record holding a type with no form has one, and
//! the decoder refuses only an item that is there, at the item's place.

use super::tests::Counting;
use super::*;
use corvid_ast::Span;
use corvid_ir::IrField;
use corvid_types::types::{EmbeddingOf, ImportedStructType};
use serde_json::json;

const NOTE: DefId = DefId(1);
const FOUND: DefId = DefId(2);

/// `Note { text: String }` and `Found { best: Ranked<Note> }`.
fn types() -> Vec<IrType> {
    let span = Span::new(0, 0);
    let field = |name: &str, ty: Type| IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span };
    vec![
        IrType { id: NOTE, name: "Note".into(), fields: vec![field("text", Type::String)], variants: vec![], span },
        IrType { id: FOUND, name: "Found".into(), fields: vec![field("best", ranked())], variants: vec![], span },
    ]
}

fn ranked() -> Type {
    Type::Ranked(Box::new(Type::Struct(NOTE)))
}

fn decoded(json: &J, ty: &Type) -> Result<(), JsonDecodeError> {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    decode(json, ty, &by_id, UnknownFields::Reject, &mut Counting::default()).map(|_| ())
}

/// One JSON value of every kind, and a few shapes and texts types read.
fn every_kind() -> Vec<J> {
    vec![
        json!(null),
        json!(true),
        json!(1),
        json!(1.5),
        json!("text"),
        json!("2026-12-31T00:00:00Z"),
        json!("1.5"),
        json!("USD"),
        json!("en"),
        json!("PT1S"),
        json!("Europe/London"),
        json!("2026-12-31T00:00:00+00:00[Europe/London]"),
        json!([]),
        json!([1.0, 2.0]),
        json!({}),
        json!({ "text": "a" }),
        json!({ "ok": 1 }),
        json!({ "value": 1, "confidence": 0.5 }),
        json!({ "element": "Float32", "shape": [2], "data": [1.0, 2.0] }),
    ]
}

/// Whether `error` is the decoder's refusal of a type with no form, at the
/// value's own place, not a refusal of what was sent.
fn refuses_the_type(error: &JsonDecodeError) -> bool {
    let words = error.message();
    words.contains("a type with a JSON form") || words.contains("cannot carry verified provenance")
}

/// Whether `error` refuses `ty` itself as a type with no form; a type
/// that holds one may be refused for what it holds, in that type's name.
fn names_no_form_of(error: &JsonDecodeError, ty: &Type) -> bool {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    error.message().contains(&format!("(`{}` has none)", type_name(ty, &by_id)))
}

fn with_form() -> Vec<Type> {
    let boxed = |ty: Type| Box::new(ty);
    vec![
        Type::Int,
        Type::Float,
        Type::Decimal,
        Type::Duration,
        Type::Instant,
        Type::TimeZone,
        Type::ZonedTime,
        Type::Currency,
        Type::Locale,
        Type::Bytes,
        Type::String,
        Type::Bool,
        Type::Nothing,
        Type::Struct(NOTE),
        Type::ImportedStruct(ImportedStructType { module_path: "./notes".into(), def_id: NOTE, name: "Note".into() }),
        Type::Tensor { element: corvid_models::ElementType::Float32, shape: vec![corvid_models::Dim::Fixed(2)] },
        Type::List(boxed(Type::Int)),
        Type::Map(boxed(Type::String), boxed(Type::Int)),
        Type::Result(boxed(Type::Int), boxed(Type::String)),
        Type::Option(boxed(Type::Int)),
        Type::Tainted(boxed(Type::Int)),
        Type::Uncertain(boxed(Type::Int)),
        Type::JsonValue,
        // Holding a type with no form does not take a type's own away.
        Type::List(boxed(ranked())),
        Type::Option(boxed(ranked())),
        Type::Struct(FOUND),
    ]
}

fn without_form() -> Vec<Type> {
    let boxed = |ty: Type| Box::new(ty);
    vec![
        Type::Secret,
        Type::Embedding(EmbeddingOf { model: "embedder".into(), dimension: 2, identity: "embedder@1".into() }),
        Type::Grounded(boxed(Type::String)),
        Type::Stream(boxed(Type::Int)),
        Type::Partial(boxed(Type::Int)),
        Type::ResumeToken(boxed(Type::Int)),
        Type::Upload(boxed(Type::Bytes)),
        Type::Page(boxed(Type::Int)),
        Type::Response(boxed(Type::Int)),
        ranked(),
        Type::TraceId,
        Type::DbHandle,
        Type::JsonBuilder,
        Type::JsonError,
        Type::Failure,
        Type::FailureKind,
        Type::RegexMatch,
        Type::Segment,
        Type::TextChunk,
        Type::Refused,
        Type::actor(),
        Type::Unknown,
    ]
}

#[test]
fn a_type_without_a_form_is_refused_whatever_is_sent() {
    for ty in without_form() {
        assert!(!has_json_form(&ty), "`{}` is judged to have a form", ty.display_name());
        // Never read; refused for the type at least for a value of its
        // shape (an embedding of another length is refused for that).
        let mut refused_for_itself = false;
        for json in every_kind() {
            match decoded(&json, &ty) {
                Ok(()) => panic!("`{}` has no form, yet {json} decoded as one", ty.display_name()),
                Err(error) => refused_for_itself |= refuses_the_type(&error),
            }
        }
        assert!(refused_for_itself, "`{}` was never refused as a type with no form", ty.display_name());
    }
}

#[test]
fn a_type_with_a_form_is_read_from_some_json_and_never_refused_for_itself() {
    for ty in with_form() {
        assert!(has_json_form(&ty), "`{}` is judged to have no form", ty.display_name());
        let mut read = false;
        for json in every_kind() {
            match decoded(&json, &ty) {
                Ok(()) => read = true,
                Err(error) => assert!(
                    !names_no_form_of(&error, &ty),
                    "`{}` refused {json} for its own type: {}",
                    ty.display_name(),
                    error.message()
                ),
            }
        }
        // A tensor has a form, which only the interpreter's builder holds;
        // a record that must hold a search result has one, and no value.
        if !matches!(ty, Type::Tensor { .. }) && ty != Type::Struct(FOUND) {
            assert!(read, "`{}` read no JSON at all", ty.display_name());
        }
    }
}

#[test]
fn a_held_type_without_a_form_is_refused_at_the_item_that_is_there() {
    let list = Type::List(Box::new(ranked()));
    assert!(decoded(&json!([]), &list).is_ok(), "an empty list of search results decodes");
    let refused = decoded(&json!([{ "text": "a" }]), &list).expect_err("an item is refused");
    assert_eq!(refused.path, "[0]");
    assert!(refuses_the_type(&refused), "{}", refused.message());

    let option = Type::Option(Box::new(ranked()));
    assert!(decoded(&json!(null), &option).is_ok(), "no search result decodes");
    assert!(decoded(&json!({ "text": "a" }), &option).is_err_and(|error| refuses_the_type(&error)));

    let refused = decoded(&json!({ "best": { "text": "a" } }), &Type::Struct(FOUND)).expect_err("the field is refused");
    assert_eq!(refused.path, "best");
    assert!(refuses_the_type(&refused), "{}", refused.message());
}
