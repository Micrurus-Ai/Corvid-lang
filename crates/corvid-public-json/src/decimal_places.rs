//! Where a value's public JSON holds a `Decimal`.
//!
//! A `Decimal` is text in JSON, so that no digit is lost, and nothing in
//! the JSON tells it from any other text. A reader outside Corvid with an
//! exact number type of its own, as Python has, is told the places: each
//! as a JSON pointer (RFC 6901), such as `/lines/3/price`.
//!
//! The walk follows the type through the shapes [`crate::encode`] writes,
//! and a test encodes a value of each shape and finds its amounts.

use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;
use serde_json::Value as J;
use std::collections::{HashMap, HashSet};

/// The places in `json`, the public JSON of a value of type `ty`, that
/// hold a `Decimal`. `at` is the pointer to `json` itself, put before each.
pub fn decimal_places(json: &J, ty: &Type, types_by_id: &HashMap<DefId, &IrType>, at: &str) -> Vec<String> {
    let mut found = Vec::new();
    walk(json, ty, types_by_id, at, &mut found);
    found
}

/// Whether a value of type `ty` can hold a `Decimal` at any depth.
pub fn can_hold_a_decimal(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> bool {
    fn reaches(ty: &Type, types: &HashMap<DefId, &IrType>, seen: &mut HashSet<DefId>) -> bool {
        match ty {
            Type::Decimal => true,
            Type::Tainted(inner) | Type::Uncertain(inner) | Type::Grounded(inner) | Type::Option(inner) | Type::List(inner) | Type::Page(inner) | Type::Ranked(inner) => reaches(inner, types, seen),
            Type::Conflict(row, _) => reaches(row, types, seen),
            Type::Map(first, second) | Type::Result(first, second) => reaches(first, types, seen) || reaches(second, types, seen),
            Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
                seen.insert(*id)
                    && types.get(id).is_some_and(|decl| {
                        decl.fields.iter().chain(decl.variants.iter().flat_map(|variant| &variant.fields)).any(|field| reaches(&field.ty, types, seen))
                    })
            }
            _ => false,
        }
    }
    reaches(ty, types_by_id, &mut HashSet::new())
}

fn walk(json: &J, ty: &Type, types: &HashMap<DefId, &IrType>, at: &str, found: &mut Vec<String>) {
    let mut under = |key: &str, held: &Type, found: &mut Vec<String>| {
        if let Some(value) = json.get(key) {
            walk(value, held, types, &format!("{at}/{}", escaped(key)), found);
        }
    };
    match ty {
        Type::Decimal if json.is_string() => found.push(at.to_string()),
        Type::Tainted(inner) => walk(json, inner, types, at, found),
        Type::Option(inner) if !json.is_null() => walk(json, inner, types, at, found),
        Type::Grounded(inner) | Type::Uncertain(inner) => under("value", inner, found),
        Type::Result(ok, err) => {
            under("ok", ok, found);
            under("err", err, found);
        }
        Type::Page(item) => under("items", &Type::List(item.clone()), found),
        Type::List(item) => {
            for (index, value) in json.as_array().into_iter().flatten().enumerate() {
                walk(value, item, types, &format!("{at}/{index}"), found);
            }
        }
        Type::Map(key, item) => {
            for (name, value) in json.as_object().into_iter().flatten() {
                walk(value, item, types, &format!("{at}/{}", escaped(name)), found);
            }
            // A map whose keys are not text is a list of pairs.
            for (index, pair) in json.as_array().into_iter().flatten().enumerate() {
                for (side, held) in [(0, key), (1, item)] {
                    if let Some(value) = pair.get(side) {
                        walk(value, held, types, &format!("{at}/{index}/{side}"), found);
                    }
                }
            }
        }
        Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
            if let Some(decl) = types.get(id).copied() {
                declared(json, decl, types, at, found);
            }
        }
        Type::Conflict(row, _) => declared(json, &crate::conflict_decl(row), types, at, found),
        Type::Ranked(item) => declared(json, &crate::ranked_decl(item), types, at, found),
        _ => {}
    }
}

fn declared(json: &J, decl: &IrType, types: &HashMap<DefId, &IrType>, at: &str, found: &mut Vec<String>) {
    if decl.variants.is_empty() {
        for field in &decl.fields {
            if let Some(value) = json.get(field.key()) {
                walk(value, &field.ty, types, &format!("{at}/{}", escaped(field.key())), found);
            }
        }
        return;
    }
    let Some(variant) = decl.variants.iter().find(|variant| json["variant"] == variant.name.as_str()) else { return };
    for (index, (field, value)) in variant.fields.iter().zip(json["fields"].as_array().into_iter().flatten()).enumerate() {
        walk(value, &field.ty, types, &format!("{at}/fields/{index}"), found);
    }
}

/// A key as a JSON pointer writes it.
fn escaped(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::Span;
    use corvid_ir::{IrEnumVariant, IrField};
    use serde_json::json;

    fn field(name: &str, ty: Type, json_key: Option<&str>) -> IrField {
        IrField { name: name.into(), ty, refinement: None, label: None, json_key: json_key.map(str::to_string), span: Span::new(0, 0) }
    }

    fn types() -> Vec<IrType> {
        let span = Span::new(0, 0);
        let line = Type::Struct(DefId(1));
        vec![
            IrType { id: DefId(1), name: "Line".into(), fields: vec![field("price", Type::Decimal, Some("unit/price")), field("name", Type::String, None)], variants: vec![], span },
            IrType {
                id: DefId(2),
                name: "Paid".into(),
                fields: vec![],
                variants: vec![
                    IrEnumVariant { name: "Free".into(), fields: vec![], status: None, span },
                    IrEnumVariant { name: "By".into(), fields: vec![field("who", Type::String, None), field("line", line.clone(), None)], status: None, span },
                ],
                span,
            },
            // A record that holds itself.
            IrType { id: DefId(3), name: "Tree".into(), fields: vec![field("under", Type::List(Box::new(Type::Struct(DefId(3)))), None), field("name", Type::String, None)], variants: vec![], span },
        ]
    }

    fn places(json: J, ty: &Type) -> Vec<String> {
        let types = types();
        decimal_places(&json, ty, &types.iter().map(|ty| (ty.id, ty)).collect(), "/0")
    }

    #[test]
    fn an_amount_is_found_in_every_shape_and_text_never_is() {
        let boxed = Box::new;
        let line = || Type::Struct(DefId(1));
        assert_eq!(places(json!("12.50"), &Type::Decimal), ["/0"]);
        assert!(places(json!("12.50"), &Type::String).is_empty(), "text that looks like an amount is text");
        assert_eq!(places(json!({"unit/price": "1", "name": "2"}), &line()), ["/0/unit~1price"]);
        assert_eq!(places(json!([{"unit/price": "1", "name": "2"}, {"unit/price": "3", "name": "4"}]), &Type::List(boxed(line()))), ["/0/0/unit~1price", "/0/1/unit~1price"]);
        assert!(places(json!(null), &Type::Option(boxed(Type::Decimal))).is_empty());
        assert_eq!(places(json!("1"), &Type::Option(boxed(Type::Decimal))), ["/0"]);
        assert_eq!(places(json!({"a/b": "1"}), &Type::Map(boxed(Type::String), boxed(Type::Decimal))), ["/0/a~1b"]);
        assert_eq!(places(json!([["1", "2"]]), &Type::Map(boxed(Type::Decimal), boxed(Type::Decimal))), ["/0/0/0", "/0/0/1"]);
        assert_eq!(places(json!({"tag": "ok", "ok": "1"}), &Type::Result(boxed(Type::Decimal), boxed(Type::String))), ["/0/ok"]);
        assert_eq!(places(json!({"value": "1", "sources": []}), &Type::Grounded(boxed(Type::Decimal))), ["/0/value"]);
        let by = crate::variant_json("Paid", "By", vec![json!("ann"), json!({"unit/price": "1", "name": "2"})]);
        assert_eq!(places(by, &Type::Struct(DefId(2))), ["/0/fields/1/unit~1price"]);
        assert!(places(crate::variant_json("Paid", "Free", vec![]), &Type::Struct(DefId(2))).is_empty());
    }

    #[test]
    fn a_type_says_whether_it_can_hold_an_amount() {
        let types = types();
        let by_id = types.iter().map(|ty| (ty.id, ty)).collect();
        assert!(can_hold_a_decimal(&Type::List(Box::new(Type::Struct(DefId(2)))), &by_id));
        assert!(!can_hold_a_decimal(&Type::Struct(DefId(3)), &by_id), "a record that holds itself ends");
        assert!(!can_hold_a_decimal(&Type::String, &by_id));
    }
}
