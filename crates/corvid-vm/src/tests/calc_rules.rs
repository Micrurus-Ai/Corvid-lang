//! A decoded value held to its calc rules (calc refinements, slice 2):
//! the decoders cannot run a calc, so they refuse a calc-refined field
//! unless the caller decodes through `decode_holding_rules`, which runs
//! the rules on the result before handing it on.

use super::*;
use crate::conv::json_to_value;
use std::collections::HashMap;

const SHOP: &str = "
calc valid_sku(s: String) -> Bool:
    return s.starts_with(\"SKU-\") and s.length() == 10

calc even(n: Int) -> Bool:
    return n % 2 == 0

type Line:
    sku: String where valid_sku else \"Use the format SKU-123456\"
    pairs: Int where even

type Basket:
    lines: List<Line>
    gift: Option<Line>

type Shipment:
    | Boxed(sku: String where valid_sku, weight: Int)
    | Loose

agent main() -> Int:
    return 0
";

/// Decode `json` as the type named `name`, in the public JSON form a
/// request body has, through `decode_holding_rules`.
fn decoded(ir: &corvid_ir::IrFile, name: &str, json: serde_json::Value) -> Result<Result<Value, String>, RulesRefused> {
    let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let ty = corvid_types::Type::Struct(ir.types.iter().find(|ty| ty.name == name).expect("declared").id);
    decode_holding_rules(ir, &empty_runtime(), || {
        crate::public_json::decode_public_json(&json, &ty, &types, corvid_public_json::UnknownFields::Reject).map_err(|e| format!("{e:?}"))
    })
}

#[test]
fn a_decoded_value_is_held_to_every_rule_inside_it() {
    let ir = ir_of(SHOP);
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    assert!(decoded(&ir, "Line", good.clone()).unwrap().is_ok());

    // Refused with the author's message, the field and the value.
    let refused = decoded(&ir, "Line", json!({"sku": "sku 1", "pairs": 2})).unwrap_err().to_string();
    assert!(refused.contains("`Line.sku`: Use the format SKU-123456") && refused.contains("\"sku 1\""), "{refused}");
    // A rule with no message is named.
    let refused = decoded(&ir, "Line", json!({"sku": "SKU-123456", "pairs": 3})).unwrap_err().to_string();
    assert!(refused.contains("`Line.pairs` must satisfy `even`"), "{refused}");

    // Inside a list, and inside an option.
    decoded(&ir, "Basket", json!({"lines": [good.clone(), good.clone()], "gift": good.clone()})).unwrap().unwrap_or_else(|e| panic!("{e}"));
    let second = decoded(&ir, "Basket", json!({"lines": [good.clone(), {"sku": "nope", "pairs": 2}], "gift": null})).unwrap_err().to_string();
    assert!(second.contains("`Line.sku`: Use the format SKU-123456") && second.contains("\"nope\""), "{second}");
    let gift = decoded(&ir, "Basket", json!({"lines": [], "gift": {"sku": "SKU-123456", "pairs": 5}})).unwrap_err().to_string();
    assert!(gift.contains("`Line.pairs` must satisfy `even`"), "{gift}");
}

/// A decode error is the decoder's own, reported as before; the rules
/// are not reached.
#[test]
fn a_value_that_does_not_decode_keeps_the_decoders_error() {
    let ir = ir_of(SHOP);
    let wrong_shape = decoded(&ir, "Line", json!({"sku": 7, "pairs": 2})).unwrap();
    assert!(wrong_shape.is_err(), "{wrong_shape:?}");
}

/// With nobody promising to run the rules, both decoders still refuse a
/// calc-refined field whatever its value: never decoded unchecked.
#[test]
fn decoding_without_the_check_is_still_refused() {
    let ir = ir_of(SHOP);
    let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let line = corvid_types::Type::Struct(ir.types.iter().find(|ty| ty.name == "Line").unwrap().id);
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let refused = json_to_value(good.clone(), &line, &types).unwrap_err().to_string();
    assert!(refused.contains("valid_sku"), "{refused}");
    let refused = format!("{:?}", crate::public_json::decode_public_json(&good, &line, &types, corvid_public_json::UnknownFields::Reject).unwrap_err());
    assert!(refused.contains("valid_sku") && refused.contains("cannot check yet"), "{refused}");
    // The interpreter's own form decodes through the same step.
    let held = decode_holding_rules(&ir, &empty_runtime(), || json_to_value(good, &line, &types).map_err(|e| e.to_string()));
    assert!(held.unwrap().is_ok());
}

/// A value the program built is checked the same way by the walk.
#[test]
fn a_variants_payload_is_held_too() {
    let ir = ir_of(SHOP);
    let shipment = ir.types.iter().find(|ty| ty.name == "Shipment").unwrap();
    let boxed = |sku: &str| Value::Enum(crate::value::EnumValue::new(shipment.id, "Shipment", 0, "Boxed", vec![Value::String(sku.into()), Value::Int(3)]));
    assert!(hold_decoded(&ir, &empty_runtime(), &boxed("SKU-123456")).is_ok());
    let refused = hold_decoded(&ir, &empty_runtime(), &boxed("bad")).unwrap_err().to_string();
    assert!(refused.contains("`Boxed.sku` must satisfy `valid_sku`"), "{refused}");
    // A program with no calc rule has nothing to walk.
    assert!(!has_calc_rules(&ir_of("agent main() -> Int:\n    return 0\n")));
}

/// Every value a rule refuses is reported, each where it sits in what was
/// sent, so a form can mark every field at once and a caller fixes them
/// all in one more request (docs/proposals/one-answer-for-every-refused-value.md).
#[test]
fn every_value_a_rule_refuses_is_reported_where_it_was_sent() {
    let ir = ir_of(SHOP);
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let refused = decoded(&ir, "Basket", json!({"lines": [good.clone(), {"sku": "nope", "pairs": 3}], "gift": {"sku": "SKU-123456", "pairs": 5}}))
        .unwrap_err();
    let where_and_what: Vec<(String, String)> = refused.every.iter().map(|one| (one.path.clone(), one.entry()["message"].as_str().unwrap().to_string())).collect();
    assert_eq!(
        where_and_what,
        [
            ("lines[1].sku".to_string(), "Use the format SKU-123456".to_string()),
            ("lines[1].pairs".to_string(), "must satisfy `even`".to_string()),
            ("gift.pairs".to_string(), "must satisfy `even`".to_string()),
        ]
    );
    // The first is the error it always was, so every key read today stays.
    assert!(refused.to_string().contains("`Line.sku`: Use the format SKU-123456"), "{refused}");
    let entry = refused.every[0].entry();
    assert_eq!((entry["found"].as_str(), entry["rule"].as_str()), (Some("\"nope\""), Some("valid_sku")));

    // A variant's field is named as the decoder names it, under its root.
    let shipment = ir.types.iter().find(|ty| ty.name == "Shipment").unwrap();
    let boxed = Value::Enum(crate::value::EnumValue::new(shipment.id, "Shipment", 0, "Boxed", vec![Value::String("bad".into()), Value::Int(3)]));
    let refused = hold_decoded_every(&ir, &empty_runtime(), &boxed, "shipment").unwrap();
    assert_eq!(refused.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["shipment.fields[0]"]);
}

/// At most `MOST_REFUSED` refusals are reported, however many fields of
/// one record a rule refuses, and no rule runs past that: a record whose
/// two fields are both refused does not carry the count one over.
#[test]
fn no_more_refusals_are_reported_than_the_limit() {
    let ir = ir_of(SHOP);
    let bad = json!({"sku": "nope", "pairs": 3});
    let lines: Vec<_> = (0..corvid_public_json::MOST_REFUSED).map(|_| bad.clone()).collect();
    let refused = decoded(&ir, "Basket", json!({"lines": lines, "gift": null})).unwrap_err();
    assert_eq!(refused.every.len(), corvid_public_json::MOST_REFUSED);
    // One refusal first, so a line's first refusal reaches the limit and
    // its second would pass it.
    let mut odd: Vec<_> = (0..corvid_public_json::MOST_REFUSED).map(|_| bad.clone()).collect();
    odd.insert(0, json!({"sku": "SKU-123456", "pairs": 3}));
    let refused = decoded(&ir, "Basket", json!({"lines": odd, "gift": null})).unwrap_err();
    assert_eq!(refused.every.len(), corvid_public_json::MOST_REFUSED);
}

/// The walk names a field exactly as the decoder does: the same value
/// refused for its kind by the decoder and by a rule is at one path.
#[test]
fn a_rule_and_the_decoder_name_a_field_alike() {
    let ir = ir_of(SHOP);
    let good = json!({"sku": "SKU-123456", "pairs": 2});
    let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let basket = corvid_types::Type::Struct(ir.types.iter().find(|ty| ty.name == "Basket").unwrap().id);
    let wrong_kind = json!({"lines": [good.clone(), {"sku": "SKU-123456", "pairs": "two"}], "gift": null});
    let by_decoder = corvid_public_json::leaving_calc_rules_to_the_caller(|| {
        crate::public_json::decode_public_json(&wrong_kind, &basket, &types, corvid_public_json::UnknownFields::Reject)
    })
    .unwrap_err();
    let by_rule = decoded(&ir, "Basket", json!({"lines": [good, {"sku": "SKU-123456", "pairs": 3}], "gift": null})).unwrap_err();
    assert_eq!(by_decoder.path, by_rule.every[0].path);
}

/// Native code walks a decoded value by its type
/// (`corvid_public_json::for_each_calc_field`); the interpreter walks its
/// values without their types. The two must find the same fields at the
/// same places in the same order: here every rule refuses, so the
/// interpreter reports every field it found.
#[test]
fn the_shared_walk_finds_the_fields_the_interpreter_finds() {
    let ir = ir_of(&format!(
        "{SHOP}\ntype Depot:\n    baskets: Map<String, Basket>\n    by_count: Map<Int, Line>\n    last: Result<Line, Line>\n    shipped: List<Shipment>\n"
    ));
    let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let depot = corvid_types::Type::Struct(ir.types.iter().find(|ty| ty.name == "Depot").unwrap().id);
    let bad = json!({"sku": "no", "pairs": 1});
    let sent = json!({
        "baskets": {"front": {"lines": [bad.clone(), bad.clone()], "gift": bad.clone()}, "odd key": {"lines": [], "gift": null}},
        "by_count": [[2, bad.clone()]],
        "last": {"err": bad.clone()},
        "shipped": [{"variant": "Boxed", "fields": ["no", 1]}, {"variant": "Loose", "fields": []}],
    });
    let value = corvid_public_json::leaving_calc_rules_to_the_caller(|| {
        crate::public_json::decode_public_json(&sent, &depot, &types, corvid_public_json::UnknownFields::Reject)
    })
    .unwrap_or_else(|e| panic!("{e:?}"));
    let by_interpreter: Vec<String> = hold_decoded_every(&ir, &empty_runtime(), &value, "depot").unwrap().into_iter().map(|one| one.path).collect();
    let shared = crate::public_json::calc_field_places(&value, &depot, &types, "depot").unwrap();
    assert_eq!(shared, by_interpreter);
    assert_eq!(by_interpreter.len(), 11, "{by_interpreter:#?}");
}
