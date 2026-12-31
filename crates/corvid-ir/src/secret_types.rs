//! Whether a type can hold a value of some kind, through type arguments
//! and the fields of declared records and variants.
//!
//! `Type::mentions` walks a type's own parts and stops at a declared
//! record. A tool whose parameter is a record with a `Secret` or an
//! `Upload` field takes one all the same, so the interpreter (deciding
//! which calls need revealed arguments, and which values cross as the
//! runtime's own) and the native tier picker ask this.

use crate::types::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::HashMap;

/// Whether a value of type `ty` can hold a `Secret`.
pub fn holds_secret(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> bool {
    holds(ty, types_by_id, &|ty| matches!(ty, Type::Secret))
}

/// Whether a value of type `ty` can hold a part `found` matches, looking
/// through records and variants. An imported record is judged by its
/// declaration; a record, local or imported, whose declaration is not in
/// hand counts as holding one.
pub fn holds(ty: &Type, types_by_id: &HashMap<DefId, &IrType>, found: &dyn Fn(&Type) -> bool) -> bool {
    walk(ty, types_by_id, found, &mut Vec::new())
}

fn walk(ty: &Type, types_by_id: &HashMap<DefId, &IrType>, found: &dyn Fn(&Type) -> bool, seen: &mut Vec<DefId>) -> bool {
    if found(ty) {
        return true;
    }
    match ty {
        Type::Struct(id) => {
            if seen.contains(id) {
                return false;
            }
            // A record whose declaration is not in hand counts as holding
            // one, as an imported one does: this check fails closed, so a
            // pass that asks before declarations are complete, or an IR
            // built by a tool, never shows a secret's text.
            let Some(decl) = types_by_id.get(id) else { return true };
            seen.push(*id);
            let held = decl
                .fields
                .iter()
                .chain(decl.variants.iter().flat_map(|variant| &variant.fields))
                .any(|field| walk(&field.ty, types_by_id, found, seen));
            seen.pop();
            held
        }
        // An imported record is judged by its declaration, as the decoder
        // reads it (by the id it carries), so a record imported with `use`
        // holds a part exactly when the same record declared here would.
        // Judged as holding one only when its declaration is not in hand.
        // Before, every imported record counted as holding one, so
        // `corvid serve` withheld a refused value native code showed back.
        Type::ImportedStruct(imported) => match types_by_id.get(&imported.def_id) {
            Some(_) => walk(&Type::Struct(imported.def_id), types_by_id, found, seen),
            None => true,
        },
        // The type in `Upload<Pdf>` names a format. A file holds no value of
        // it, and it has no declaration to judge it by.
        Type::Upload(_) => false,
        other => other.parts().into_iter().any(|part| walk(part, types_by_id, found, seen)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::IrField;
    use corvid_ast::Span;
    use corvid_types::types::ImportedStructType;

    fn record(id: u32, field: Type) -> IrType {
        IrType {
            id: DefId(id),
            name: format!("Record{id}"),
            fields: vec![IrField { name: "only".into(), ty: field, refinement: None, json_key: None, label: None, span: Span::default() }],
            variants: Vec::new(),
            span: Span::default(),
        }
    }

    fn imported(id: u32) -> Type {
        Type::ImportedStruct(ImportedStructType { module_path: "./club".into(), def_id: DefId(id), name: format!("Record{id}") })
    }

    /// A record imported with `use` holds a `Secret` exactly when the same
    /// record declared in the file would. Before, every imported record
    /// counted as holding one, and `corvid serve` withheld a refused value
    /// that native code showed back.
    #[test]
    fn an_imported_record_is_judged_by_its_declaration() {
        let plain = record(1, Type::String);
        let secret = record(2, Type::Secret);
        let holding = record(3, Type::Struct(DefId(2)));
        let types: HashMap<DefId, &IrType> = [&plain, &secret, &holding].into_iter().map(|ty| (ty.id, ty)).collect();
        assert!(!holds_secret(&imported(1), &types), "a record of text holds no secret");
        assert!(holds_secret(&imported(2), &types), "a record with a secret field holds one");
        assert!(holds_secret(&imported(3), &types), "a record holding such a record holds one");
        assert_eq!(holds_secret(&imported(1), &types), holds_secret(&Type::Struct(DefId(1)), &types));
        assert!(!holds_secret(&Type::List(Box::new(imported(1))), &types));
    }

    /// One whose declaration is not in hand, such as a type from a module
    /// or package that could not be loaded, still counts as holding one,
    /// so nothing that might be a secret is shown back.
    #[test]
    fn an_imported_record_not_in_hand_counts_as_holding_one() {
        assert!(holds_secret(&imported(9), &HashMap::new()));
        let plain = record(1, imported(9));
        let types: HashMap<DefId, &IrType> = [(plain.id, &plain)].into_iter().collect();
        assert!(holds_secret(&imported(1), &types), "a known record whose field is an unknown import");
    }

    /// A record that holds a `Secret` holds one in every type that can hold
    /// the record. `Conflict<Login>` did not count, so a refused value of
    /// one was shown back with the secret in it.
    #[test]
    fn a_record_with_a_secret_holds_one_inside_every_wrapper() {
        use corvid_types::ConflictCases;
        let (secret, plain) = (record(2, Type::Secret), record(1, Type::String));
        let types: HashMap<DefId, &IrType> = [&secret, &plain].into_iter().map(|ty| (ty.id, ty)).collect();
        let wrappers: Vec<fn(Box<Type>) -> Type> = vec![
            Type::List,
            Type::Option,
            Type::Tainted,
            Type::Uncertain,
            Type::Grounded,
            Type::Stream,
            Type::Partial,
            Type::ResumeToken,
            Type::Page,
            Type::Response,
            Type::Ranked,
            |row| Type::Conflict(row, ConflictCases::ALL),
            |ok| Type::Result(ok, Box::new(Type::String)),
            |err| Type::Result(Box::new(Type::String), err),
            |value| Type::Map(Box::new(Type::String), value),
            |param| Type::RouteParams(vec![("only".into(), *param)]),
        ];
        for wrap in wrappers {
            let (holding, not) = (wrap(Box::new(Type::Struct(DefId(2)))), wrap(Box::new(Type::Struct(DefId(1)))));
            assert!(holds_secret(&holding, &types), "{holding:?}");
            assert!(!holds_secret(&not, &types), "{not:?}");
        }
        // `Pdf` names a format and is no value a file holds.
        assert!(!holds_secret(&Type::Upload(Box::new(Type::Struct(DefId(9)))), &types));
    }

    /// A local record whose declaration is missing counts as holding one,
    /// as an imported one does, and the same record in hand is judged by
    /// its fields.
    #[test]
    fn a_local_record_not_in_hand_counts_as_holding_one() {
        assert!(holds_secret(&Type::Struct(DefId(7)), &HashMap::new()));
        assert!(holds_secret(&Type::List(Box::new(Type::Struct(DefId(7)))), &HashMap::new()));
        let plain = record(7, Type::Int);
        let types: HashMap<DefId, &IrType> = [(plain.id, &plain)].into_iter().collect();
        assert!(!holds_secret(&Type::Struct(DefId(7)), &types));
    }

    /// Two files deep: an imported record whose field is another imported
    /// record that holds a `Secret`.
    #[test]
    fn a_secret_two_imported_records_down_is_found() {
        let card = record(1, Type::Secret);
        let wallet = record(2, imported(1));
        let plain_inner = record(3, Type::Int);
        let plain_outer = record(4, imported(3));
        let types: HashMap<DefId, &IrType> = [&card, &wallet, &plain_inner, &plain_outer].into_iter().map(|ty| (ty.id, ty)).collect();
        assert!(holds_secret(&imported(2), &types));
        assert!(!holds_secret(&imported(4), &types));
    }

    /// A `Secret` in an `Option`, a `List` or a `Map`'s value inside an
    /// imported record, and in a variant's field of an imported choice.
    #[test]
    fn a_secret_inside_an_option_a_list_a_map_or_a_variant_is_found() {
        let wrapped = [
            Type::Option(Box::new(Type::Secret)),
            Type::List(Box::new(Type::Secret)),
            Type::Map(Box::new(Type::String), Box::new(Type::Secret)),
            Type::Option(Box::new(Type::List(Box::new(Type::Secret)))),
        ];
        for (n, ty) in wrapped.into_iter().enumerate() {
            let one = record(n as u32 + 1, ty.clone());
            let types: HashMap<DefId, &IrType> = [(one.id, &one)].into_iter().collect();
            assert!(holds_secret(&imported(one.id.0), &types), "{ty:?}");
        }
        let choice = |held: Type| IrType {
            id: DefId(20),
            name: "Payment".into(),
            fields: Vec::new(),
            variants: vec![
                crate::types::IrEnumVariant { name: "Cash".into(), fields: Vec::new(), status: None, span: Span::default() },
                crate::types::IrEnumVariant {
                    name: "Card".into(),
                    fields: vec![IrField { name: "number".into(), ty: held, refinement: None, json_key: None, label: None, span: Span::default() }],
                    status: None,
                    span: Span::default(),
                },
            ],
            span: Span::default(),
        };
        let with_secret = choice(Type::Secret);
        let types: HashMap<DefId, &IrType> = [(with_secret.id, &with_secret)].into_iter().collect();
        assert!(holds_secret(&imported(20), &types), "a variant carrying a secret");
        let without = choice(Type::String);
        let types: HashMap<DefId, &IrType> = [(without.id, &without)].into_iter().collect();
        assert!(!holds_secret(&imported(20), &types), "a choice with no secret");
    }

    /// A record that refers to itself ends, and a `Secret` below the cycle
    /// is still found, imported or not.
    #[test]
    fn a_record_that_refers_to_itself_ends_and_finds_a_secret_below() {
        let node = |id: u32, extra: Type| IrType {
            id: DefId(id),
            name: "Node".into(),
            fields: vec![
                IrField { name: "next".into(), ty: Type::Option(Box::new(imported(id))), refinement: None, json_key: None, label: None, span: Span::default() },
                IrField { name: "children".into(), ty: Type::List(Box::new(Type::Struct(DefId(id)))), refinement: None, json_key: None, label: None, span: Span::default() },
                IrField { name: "value".into(), ty: extra, refinement: None, json_key: None, label: None, span: Span::default() },
            ],
            variants: Vec::new(),
            span: Span::default(),
        };
        let plain = node(1, Type::Int);
        let types: HashMap<DefId, &IrType> = [(plain.id, &plain)].into_iter().collect();
        assert!(!holds_secret(&imported(1), &types));
        assert!(!holds_secret(&Type::Struct(DefId(1)), &types));
        let leaf = record(3, Type::Secret);
        let holding = node(2, Type::Option(Box::new(imported(3))));
        let types: HashMap<DefId, &IrType> = [&leaf, &holding].into_iter().map(|ty| (ty.id, ty)).collect();
        assert!(holds_secret(&imported(2), &types));
        assert!(holds_secret(&Type::Struct(DefId(2)), &types));
    }
}
