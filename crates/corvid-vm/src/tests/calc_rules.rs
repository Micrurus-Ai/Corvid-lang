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
fn decoded(ir: &corvid_ir::IrFile, name: &str, json: serde_json::Value) -> Result<Result<Value, String>, InterpError> {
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
