use crate::schema::{
    AbiGroundedType, AbiListType, AbiOptionType, AbiPartialType, AbiResultType, AbiResumeTokenType,
    AbiTensorDim, AbiTensorType, AbiWeakType, ScalarTypeName, TypeDescription,
};
use corvid_ast::WeakEffect;
use corvid_resolve::{DefId, Resolved};
use corvid_types::Type;
use std::collections::HashMap;

/// Authoritative `DefId -> struct name` map built from the lowered IR's
/// type table. Because `lower_with_modules` appends imported module
/// types under their remapped (cross-module) `DefId`s, this map carries
/// the names of imported structs that are *not* present in the root
/// file's symbol table — so it is consulted before the symbol table.
pub type StructNames = HashMap<DefId, String>;

pub fn emit_type_description(
    ty: &Type,
    resolved: &Resolved,
    names: &StructNames,
) -> TypeDescription {
    match ty {
        Type::Int => TypeDescription::Scalar {
            scalar: ScalarTypeName::Int,
        },
        Type::Float => TypeDescription::Scalar {
            scalar: ScalarTypeName::Float,
        },
        Type::String => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        Type::Bool => TypeDescription::Scalar {
            scalar: ScalarTypeName::Bool,
        },
        Type::Nothing => TypeDescription::Scalar {
            scalar: ScalarTypeName::Nothing,
        },
        Type::TraceId => TypeDescription::Scalar {
            scalar: ScalarTypeName::TraceId,
        },
        Type::Tensor { element, shape } => TypeDescription::Tensor {
            tensor: AbiTensorType {
                element: element.name().to_string(),
                shape: shape
                    .iter()
                    .map(|dim| match dim {
                        corvid_models::Dim::Fixed(size) => AbiTensorDim::Size { size: *size },
                        corvid_models::Dim::Named(name) => AbiTensorDim::Name { name: name.clone() },
                    })
                    .collect(),
            },
        },
        Type::Struct(def_id) => TypeDescription::Struct {
            name: lookup_name(resolved, names, *def_id),
        },
        Type::ImportedStruct(imported) => TypeDescription::Struct {
            name: imported.name.clone(),
        },
        // Map<K,V> has no dedicated ABI shape yet (45g is
        // interpreter-first); describe as a named opaque struct so
        // signed manifests stay total. Codegen tiers reject Map
        // separately.
        Type::Map(_, _) => TypeDescription::Struct {
            name: "Map".to_string(),
        },
        Type::List(inner) | Type::Stream(inner) => TypeDescription::List {
            list: AbiListType {
                element: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
        Type::Result(ok, err) => TypeDescription::Result {
            result: AbiResultType {
                ok: Box::new(emit_type_description(ok, resolved, names)),
                err: Box::new(emit_type_description(err, resolved, names)),
            },
        },
        Type::Option(inner) => TypeDescription::Option {
            option: AbiOptionType {
                inner: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
        // Taint is compile-time only — the ABI sees the inner type.
        Type::Tainted(inner) | Type::Uncertain(inner) => emit_type_description(inner, resolved, names),
        Type::Grounded(inner) => TypeDescription::Grounded {
            grounded: AbiGroundedType {
                inner: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
        Type::Partial(inner) => TypeDescription::Partial {
            partial: AbiPartialType {
                inner: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
        Type::ResumeToken(inner) => TypeDescription::ResumeToken {
            resume_token: AbiResumeTokenType {
                inner: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
        Type::Weak(inner, effects) => TypeDescription::Weak {
            weak: AbiWeakType {
                inner: Box::new(emit_type_description(inner, resolved, names)),
                effects: effects
                    .effects()
                    .into_iter()
                    .map(|effect| match effect {
                        WeakEffect::ToolCall => "tool_call".to_string(),
                        WeakEffect::Llm => "llm_call".to_string(),
                        WeakEffect::Approve => "approve".to_string(),
                        WeakEffect::Human => "human".to_string(),
                    })
                    .collect(),
            },
        },
        Type::Function { .. } | Type::RouteParams(_) | Type::Unknown => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        // Phase 33S3a — `DbHandle` has no ABI descriptor variant
        // because the cdylib backend doesn't yet support the
        // opaque `Arc<rusqlite::Connection>` payload it carries
        // at the VM layer. Emitting `String` here lets the ABI
        // descriptor surface stay schema-stable; the cdylib
        // runtime would reject any actual call against such a
        // descriptor when it tries to marshal a handle. A future
        // slice that lands C-ABI opaque-pointer support for the
        // SQLite surface will add a dedicated `ScalarTypeName`
        // (or `TypeDescription::DbHandle` if richer metadata is
        // needed) and route this arm there.
        Type::DbHandle => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        // Phase 33R5b-a — JsonValue and JsonBuilder route through
        // the same future-slice extension point as DbHandle.
        // The cdylib C-ABI for JSON is fully implemented in
        // ffi_bridge::json_exports (handle-based), but the
        // descriptor schema variant lands when the cdylib
        // bridging slice ships.
        Type::JsonValue => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        Type::JsonBuilder => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        // B01 — named by its compiler-known name; the OpenAPI and
        // TypeScript projections describe its fields inline.
        Type::JsonError => TypeDescription::Struct {
            name: "JsonError".to_string(),
        },
        // B03 — a `RegexMatch` has no JSON form, so no projection
        // describes its fields; like `Map`, it is a named opaque
        // struct so signed manifests stay total.
        Type::RegexMatch => TypeDescription::Struct {
            name: "RegexMatch".to_string(),
        },
        // A transcript's segment, named by its compiler-known name like
        // `JsonError`; the contract's projections describe its fields.
        Type::Segment => TypeDescription::Struct {
            name: "Segment".to_string(),
        },
        // A text's chunk, named by its compiler-known name; the contract
        // describes its fields.
        Type::TextChunk => TypeDescription::Struct {
            name: "TextChunk".to_string(),
        },
        // A value a field's rule refused, named by its compiler-known
        // name; the contract describes its fields.
        Type::Refused => TypeDescription::Struct {
            name: "Refused".to_string(),
        },
        // A caught failure and its kind, named opaque like `RegexMatch`
        // until the contract publishes their fields (failure values FV-3).
        Type::Failure => TypeDescription::Struct {
            name: "Failure".to_string(),
        },
        Type::FailureKind => TypeDescription::Struct {
            name: "FailureKind".to_string(),
        },
        // A model's outputs, by the name a program writes, `detector.Outputs`;
        // the contract declares its fields.
        Type::ModelOutputs(outputs) => TypeDescription::Struct {
            name: outputs.type_name(),
        },
        // Named opaque, as `Secret` is: an embedding never crosses a public
        // boundary, and the contract leaves its fields out.
        Type::Embedding(of) => TypeDescription::Struct {
            name: format!("Embedding<{}>", of.model),
        },
        // B06 — `Decimal` has no C ABI form: native code holds it as
        // its exact text internally, and extern-c boundaries refuse it.
        // Named opaque, like `RegexMatch`, so signed manifests stay
        // total.
        Type::Decimal => TypeDescription::Struct {
            name: "Decimal".to_string(),
        },
        // B06 — the same for durations and instants until their JSON slice.
        Type::Duration => TypeDescription::Struct {
            name: "Duration".to_string(),
        },
        Type::Instant => TypeDescription::Struct {
            name: "Instant".to_string(),
        },
        Type::TimeZone => TypeDescription::Struct {
            name: "TimeZone".to_string(),
        },
        Type::ZonedTime => TypeDescription::Struct {
            name: "ZonedTime".to_string(),
        },
        Type::Currency => TypeDescription::Struct {
            name: "Currency".to_string(),
        },
        Type::Locale => TypeDescription::Struct {
            name: "Locale".to_string(),
        },
        // `Bytes` is named the same way: the contract's projections read
        // its base64url JSON form from `corvid_public_json::text_scalar`.
        Type::Bytes => TypeDescription::Struct {
            name: "Bytes".to_string(),
        },
        // The ABI descriptor names a `Secret` parameter's type so a
        // host sees the declaration; no value of it ever crosses the
        // boundary: a secret reaches a tool only through the runtime's
        // revealed argument form, and it has no JSON form of its own.
        Type::Secret => TypeDescription::Struct {
            name: "Secret".to_string(),
        },
        // Slice 51f — `Upload<Format>` and `Page<Item>` are
        // HTTP-boundary types described by the application contract
        // and its OpenAPI projection, not by the native cdylib ABI
        // descriptor (the cdylib backend refuses to lower them, the
        // same interpreter/serve-tier stance as `DbHandle`). An
        // upload marshals as its bytes; a page as its element type.
        Type::Upload(_) => TypeDescription::Scalar {
            scalar: ScalarTypeName::String,
        },
        // The checker keeps a connector `Response` off every exported
        // signature; were one described, its body is the data it carries.
        Type::Response(inner) => emit_type_description(inner, resolved, names),
        // B09 — a table write's conflict is named, like `JsonError`;
        // tables and their conflicts run on the interpreter, so no
        // native signature carries one.
        Type::Conflict(_, _) => TypeDescription::Struct {
            name: "Conflict".to_string(),
        },
        // A search result is named, like a conflict; searches run on the
        // interpreter, so no native signature carries one.
        Type::Ranked(_) => TypeDescription::Struct {
            name: "Ranked".to_string(),
        },
        Type::Page(inner) => TypeDescription::List {
            list: AbiListType {
                element: Box::new(emit_type_description(inner, resolved, names)),
            },
        },
    }
}

/// Resolve a struct `DefId` to its declared name.
///
/// The IR-derived `names` map is authoritative: it covers both the
/// root file's own types and the imported module types that
/// `lower_with_modules` appended under remapped (cross-module)
/// `DefId`s. Those remapped ids are out of range for the root file's
/// symbol table, so consulting the table first would panic — hence the
/// map takes precedence, with the symbol table as a same-module
/// fallback and a synthetic name as the last resort.
fn lookup_name(resolved: &Resolved, names: &StructNames, def_id: DefId) -> String {
    if let Some(name) = names.get(&def_id) {
        return name.clone();
    }
    if (def_id.0 as usize) < resolved.symbols.entries().len() {
        return resolved.symbols.get(def_id).name.clone();
    }
    format!("Struct#{}", def_id.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_resolve::resolve;
    use corvid_syntax::{lex, parse_file};

    fn tiny_resolved() -> Resolved {
        let src = "agent main() -> Int:\n    return 1\n";
        let tokens = lex(src).expect("lex");
        let (file, errs) = parse_file(&tokens);
        assert!(errs.is_empty(), "parse errors: {errs:?}");
        resolve(&file)
    }

    /// Regression: an app struct field of an imported type lowers to
    /// `Type::Struct(<remapped cross-module DefId>)`, which is out of
    /// range for the root file's symbol table. The IR-derived name map
    /// must resolve it — previously this indexed the symbol table out
    /// of bounds and panicked during cdylib ABI emission.
    #[test]
    fn out_of_range_struct_resolves_from_ir_name_map() {
        let resolved = tiny_resolved();
        let out_of_range = DefId(resolved.symbols.entries().len() as u32 + 100);
        let mut names = StructNames::new();
        names.insert(out_of_range, "Actor".to_string());
        match emit_type_description(&Type::Struct(out_of_range), &resolved, &names) {
            TypeDescription::Struct { name } => assert_eq!(name, "Actor"),
            other => panic!("expected struct description, got {other:?}"),
        }
    }

    /// An out-of-range struct id with no IR name degrades to a synthetic
    /// name rather than panicking, so a missing entry never crashes
    /// descriptor emission.
    #[test]
    fn out_of_range_struct_without_name_degrades_gracefully() {
        let resolved = tiny_resolved();
        let id = DefId(resolved.symbols.entries().len() as u32 + 7);
        match emit_type_description(&Type::Struct(id), &resolved, &StructNames::new()) {
            TypeDescription::Struct { name } => assert_eq!(name, format!("Struct#{}", id.0)),
            other => panic!("expected struct description, got {other:?}"),
        }
    }
}
