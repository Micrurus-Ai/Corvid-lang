//! A decode plan: everything a builder outside the compiler needs to
//! decode one target type, written as text at compile time and read
//! back at run time.
//!
//! The native backend embeds one plan per `T.from_json` site. The plan
//! carries the target type, the declarations it reaches, and an index
//! into a table of allocation metadata for every shape the builder
//! allocates, so the runtime never decides a native layout itself.

use corvid_ast::{Refinement, Span};
use corvid_ir::{IrEnumVariant, IrField, IrType};
use corvid_resolve::DefId;
use corvid_types::types::ImportedStructType;
use corvid_types::Type;
use serde_json::{json, Value as J};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A shape a builder allocates while decoding.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Shape {
    /// An `Option`, `List`, `Map` or `Result` type, exactly as the
    /// decoder passes it to the builder.
    Type(Type),
    /// A record declaration.
    Record(DefId),
    /// One variant of a sum-type declaration.
    Variant(DefId, u32),
}

/// One target type with what is needed to build it.
#[derive(Debug, Clone)]
pub struct DecodePlan {
    pub root: Type,
    /// Every declaration the root reaches, in first-reached order.
    pub types: Vec<IrType>,
    /// The allocation-table index of each shape that has metadata.
    pub shapes: BTreeMap<Shape, u32>,
    /// The `Map` types whose values are reference counted.
    pub owning_maps: Vec<Type>,
}

impl DecodePlan {
    pub fn types_by_id(&self) -> HashMap<DefId, &IrType> {
        self.types.iter().map(|ty| (ty.id, ty)).collect()
    }

    pub fn to_text(&self) -> Result<String, String> {
        let types = self.types.iter().map(write_decl).collect::<Result<Vec<_>, _>>()?;
        let shapes = self
            .shapes
            .iter()
            .map(|(shape, index)| Ok(json!({ "shape": write_shape(shape)?, "index": index })))
            .collect::<Result<Vec<_>, String>>()?;
        let maps = self.owning_maps.iter().map(write_type).collect::<Result<Vec<_>, _>>()?;
        Ok(json!({ "root": write_type(&self.root)?, "types": types, "shapes": shapes, "owning_maps": maps })
            .to_string())
    }

    pub fn from_text(text: &str) -> Result<Self, String> {
        let json: J = serde_json::from_str(text).map_err(|e| format!("decode plan is not JSON: {e}"))?;
        let root = read_type(member(&json, "root")?)?;
        let types = array(&json, "types")?.iter().map(read_decl).collect::<Result<_, _>>()?;
        let shapes = array(&json, "shapes")?
            .iter()
            .map(|entry| {
                let index = member(entry, "index")?.as_u64().ok_or("shape index is not a number")?;
                Ok((read_shape(member(entry, "shape")?)?, index as u32))
            })
            .collect::<Result<_, String>>()?;
        let owning_maps = array(&json, "owning_maps")?.iter().map(read_type).collect::<Result<_, _>>()?;
        Ok(Self { root, types, shapes, owning_maps })
    }
}

/// The declarations `root` reaches, in first-reached order.
pub fn reachable_types<'a>(root: &Type, types_by_id: &HashMap<DefId, &'a IrType>) -> Vec<&'a IrType> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    collect_decls(root, types_by_id, &mut seen, &mut out);
    out
}

fn collect_decls<'a>(
    ty: &Type,
    types_by_id: &HashMap<DefId, &'a IrType>,
    seen: &mut HashSet<DefId>,
    out: &mut Vec<&'a IrType>,
) {
    match ty {
        Type::Struct(id) | Type::ImportedStruct(ImportedStructType { def_id: id, .. }) => {
            let Some(decl) = types_by_id.get(id).copied() else { return };
            if !seen.insert(*id) {
                return;
            }
            out.push(decl);
            for field in decl.fields.iter().chain(decl.variants.iter().flat_map(|v| &v.fields)) {
                collect_decls(&field.ty, types_by_id, seen, out);
            }
        }
        // The type in `Upload<Pdf>` names a format, which no value holds.
        Type::Upload(_) => {}
        other => {
            for part in other.parts() {
                collect_decls(part, types_by_id, seen, out);
            }
        }
    }
}

/// Every shape the decoder may ask a builder to allocate for `root`,
/// following the decoder's own recursion: `Tainted<T>` is decoded as
/// `T`, and records and variants are reached through their fields.
pub fn builder_shapes(root: &Type, types_by_id: &HashMap<DefId, &IrType>) -> Vec<Shape> {
    let mut seen = HashSet::new();
    let mut decls = HashSet::new();
    let mut out = Vec::new();
    collect_shapes(root, types_by_id, &mut seen, &mut decls, &mut out);
    out
}

fn collect_shapes(
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    seen: &mut HashSet<Shape>,
    decls: &mut HashSet<DefId>,
    out: &mut Vec<Shape>,
) {
    fn push(shape: Shape, seen: &mut HashSet<Shape>, out: &mut Vec<Shape>) {
        if seen.insert(shape.clone()) {
            out.push(shape);
        }
    }
    match ty {
        // A grounded value is encoded only, and allocates nothing of its
        // own; what it holds may.
        Type::Tainted(inner) | Type::Uncertain(inner) | Type::Grounded(inner) => collect_shapes(inner, types_by_id, seen, decls, out),
        Type::Option(inner) | Type::List(inner) => {
            push(Shape::Type(ty.clone()), seen, out);
            collect_shapes(inner, types_by_id, seen, decls, out);
        }
        Type::Map(key, value) | Type::Result(key, value) => {
            push(Shape::Type(ty.clone()), seen, out);
            collect_shapes(key, types_by_id, seen, decls, out);
            collect_shapes(value, types_by_id, seen, decls, out);
        }
        Type::Struct(id) | Type::ImportedStruct(ImportedStructType { def_id: id, .. }) => {
            let Some(decl) = types_by_id.get(id).copied() else { return };
            if !decls.insert(*id) {
                return;
            }
            if decl.variants.is_empty() {
                push(Shape::Record(*id), seen, out);
                for field in &decl.fields {
                    collect_shapes(&field.ty, types_by_id, seen, decls, out);
                }
            } else {
                for (index, variant) in decl.variants.iter().enumerate() {
                    push(Shape::Variant(*id, index as u32), seen, out);
                    for field in &variant.fields {
                        collect_shapes(&field.ty, types_by_id, seen, decls, out);
                    }
                }
            }
        }
        // Held as themselves, with nothing allocated for a part.
        Type::Int
        | Type::Float
        | Type::Decimal
        | Type::Duration
        | Type::Instant
        | Type::TimeZone
        | Type::ZonedTime
        | Type::Currency
        | Type::Locale
        | Type::Bytes
        | Type::Secret
        | Type::String
        | Type::Bool
        | Type::Nothing
        | Type::Tensor { .. }
        | Type::Embedding(_)
        | Type::JsonValue
        | Type::JsonBuilder
        | Type::DbHandle => {}
        // No plan can carry these (`write_type` refuses each by name), so no
        // decoder is asked to build one. Native code reads a `Conflict` and
        // a `JsonError` as the records it makes of them.
        Type::Conflict(..)
        | Type::Response(_)
        | Type::Page(_)
        | Type::Ranked(_)
        | Type::Upload(_)
        | Type::Stream(_)
        | Type::Partial(_)
        | Type::ResumeToken(_)
        | Type::Weak(..)
        | Type::Function { .. }
        | Type::RouteParams(_)
        | Type::ModelOutputs(_)
        | Type::TraceId
        | Type::JsonError
        | Type::Failure
        | Type::FailureKind
        | Type::RegexMatch
        | Type::Segment
        | Type::TextChunk
        | Type::Refused
        | Type::Unknown => {}
    }
}

fn member<'a>(json: &'a J, key: &str) -> Result<&'a J, String> {
    json.get(key).ok_or_else(|| format!("decode plan has no `{key}`"))
}

fn array<'a>(json: &'a J, key: &str) -> Result<&'a Vec<J>, String> {
    member(json, key)?.as_array().ok_or_else(|| format!("decode plan `{key}` is not an array"))
}

fn text<'a>(json: &'a J, key: &str) -> Result<&'a str, String> {
    member(json, key)?.as_str().ok_or_else(|| format!("decode plan `{key}` is not text"))
}

fn id(json: &J, key: &str) -> Result<DefId, String> {
    let n = member(json, key)?.as_u64().ok_or_else(|| format!("decode plan `{key}` is not an id"))?;
    u32::try_from(n).map(DefId).map_err(|_| format!("decode plan `{key}` is out of range"))
}

fn write_type(ty: &Type) -> Result<J, String> {
    Ok(match ty {
        Type::Int => json!("Int"),
        Type::Float => json!("Float"),
        Type::String => json!("String"),
        Type::Bool => json!("Bool"),
        Type::Nothing => json!("Nothing"),
        Type::JsonValue => json!("JsonValue"),
        // B06 — native code holds every text-scalar type as its
        // canonical text.
        Type::Decimal => json!("Decimal"),
        Type::Duration => json!("Duration"),
        Type::Instant => json!("Instant"),
        Type::TimeZone => json!("TimeZone"),
        Type::ZonedTime => json!("ZonedTime"),
        Type::Currency => json!("Currency"),
        Type::Locale => json!("Locale"),
        Type::Bytes => json!("Bytes"),
        // Only the native runtime call's plans name it; see
        // `ValueBuilder::secret`.
        Type::Secret => json!("Secret"),
        // Only `std:db`'s native calls name it, for `db_open`'s answer,
        // which the runtime builds around the connection it opened. No
        // JSON decodes into one, so no answer can forge a handle.
        Type::DbHandle => json!("DbHandle"),
        // Only a built program's printed and recorded result names it; no
        // JSON decodes into one (`ValueReader::json_builder`).
        Type::JsonBuilder => json!("JsonBuilder"),
        // Native local models NL-1 — the element and the shape as
        // written, so a decoded tensor is checked against its type as the
        // interpreter checks it: a fixed size is a number, a named one
        // its name.
        Type::Tensor { element, shape } => json!({ "Tensor": {
            "element": element.name(),
            "shape": shape.iter().map(|dim| match dim {
                corvid_models::Dim::Fixed(size) => json!(size),
                corvid_models::Dim::Named(name) => json!(name),
            }).collect::<Vec<_>>(),
        } }),
        // Only a built program's table row carries one, its model named so
        // the decoder holds the vector to the model's length; see
        // `ValueBuilder::embedding`.
        Type::Embedding(of) => json!({ "Embedding": { "model": of.model, "dimension": of.dimension, "identity": of.identity } }),
        Type::Option(inner) => json!({ "Option": write_type(inner)? }),
        Type::List(inner) => json!({ "List": write_type(inner)? }),
        Type::Tainted(inner) => json!({ "Tainted": write_type(inner)? }),
        Type::Uncertain(inner) => json!({ "Uncertain": write_type(inner)? }),
        Type::Grounded(inner) => json!({ "Grounded": write_type(inner)? }),
        // A search result has no JSON form, so the decoder refuses one
        // wherever it meets it, at its own place and by its own name. A
        // plan carries it so a built job runner can be held to that
        // refusal by the one decoder, before it reads the argument as the
        // record native code makes of it.
        Type::Ranked(item) => json!({ "Ranked": write_type(item)? }),
        Type::Map(key, value) => json!({ "Map": [write_type(key)?, write_type(value)?] }),
        Type::Result(ok, err) => json!({ "Result": [write_type(ok)?, write_type(err)?] }),
        Type::Struct(id) => json!({ "Struct": id.0 }),
        Type::ImportedStruct(imported) => json!({
            "Imported": { "module": imported.module_path, "id": imported.def_id.0, "name": imported.name }
        }),
        other => return Err(format!("`{}` has no decode plan form", other.display_name())),
    })
}

fn read_type(json: &J) -> Result<Type, String> {
    if let Some(name) = json.as_str() {
        return Ok(match name {
            "Int" => Type::Int,
            "Float" => Type::Float,
            "String" => Type::String,
            "Bool" => Type::Bool,
            "Nothing" => Type::Nothing,
            "JsonValue" => Type::JsonValue,
            "Decimal" => Type::Decimal,
            "Duration" => Type::Duration,
            "Instant" => Type::Instant,
            "TimeZone" => Type::TimeZone,
            "ZonedTime" => Type::ZonedTime,
            "Currency" => Type::Currency,
            "Locale" => Type::Locale,
            "Bytes" => Type::Bytes,
            "Secret" => Type::Secret,
            "DbHandle" => Type::DbHandle,
            "JsonBuilder" => Type::JsonBuilder,
            other => return Err(format!("decode plan names an unknown type `{other}`")),
        });
    }
    let J::Object(object) = json else { return Err(format!("decode plan type `{json}` is malformed")) };
    let (kind, body) = object.iter().next().ok_or("decode plan has an empty type")?;
    let pair = |body: &J| -> Result<(Type, Type), String> {
        match body.as_array().map(Vec::as_slice) {
            Some([a, b]) => Ok((read_type(a)?, read_type(b)?)),
            _ => Err(format!("decode plan `{kind}` needs two types")),
        }
    };
    Ok(match kind.as_str() {
        "Option" => Type::Option(Box::new(read_type(body)?)),
        "List" => Type::List(Box::new(read_type(body)?)),
        "Tainted" => Type::Tainted(Box::new(read_type(body)?)),
        "Uncertain" => Type::Uncertain(Box::new(read_type(body)?)),
        "Grounded" => Type::Grounded(Box::new(read_type(body)?)),
        "Ranked" => Type::Ranked(Box::new(read_type(body)?)),
        "Map" => {
            let (key, value) = pair(body)?;
            Type::Map(Box::new(key), Box::new(value))
        }
        "Result" => {
            let (ok, err) = pair(body)?;
            Type::Result(Box::new(ok), Box::new(err))
        }
        "Tensor" => Type::Tensor {
            element: corvid_models::ElementType::named(text(body, "element")?).ok_or("decode plan names an unknown tensor element")?,
            shape: array(body, "shape")?
                .iter()
                .map(|dim| match dim {
                    J::Number(size) => size.as_u64().map(corvid_models::Dim::Fixed).ok_or_else(|| "decode plan tensor size is not a size".to_string()),
                    J::String(name) => Ok(corvid_models::Dim::Named(name.clone())),
                    _ => Err("decode plan tensor dimension is malformed".to_string()),
                })
                .collect::<Result<_, _>>()?,
        },
        "Embedding" => Type::Embedding(corvid_types::EmbeddingOf {
            model: text(body, "model")?.to_string(),
            dimension: body.get("dimension").and_then(J::as_u64).and_then(|n| u32::try_from(n).ok()).ok_or("decode plan embedding has no dimension")?,
            identity: text(body, "identity")?.to_string(),
        }),
        "Struct" => Type::Struct(DefId(body.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("bad struct id")?)),
        "Imported" => Type::ImportedStruct(ImportedStructType {
            module_path: text(body, "module")?.to_string(),
            def_id: id(body, "id")?,
            name: text(body, "name")?.to_string(),
        }),
        other => return Err(format!("decode plan names an unknown type kind `{other}`")),
    })
}

fn write_shape(shape: &Shape) -> Result<J, String> {
    Ok(match shape {
        Shape::Type(ty) => json!({ "type": write_type(ty)? }),
        Shape::Record(id) => json!({ "record": id.0 }),
        Shape::Variant(id, index) => json!({ "variant": [id.0, index] }),
    })
}

fn read_shape(json: &J) -> Result<Shape, String> {
    if let Some(ty) = json.get("type") {
        return Ok(Shape::Type(read_type(ty)?));
    }
    if json.get("record").is_some() {
        return Ok(Shape::Record(id(json, "record")?));
    }
    match json.get("variant").and_then(J::as_array).map(Vec::as_slice) {
        Some([owner, index]) => {
            let owner = owner.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("bad variant owner")?;
            let index = index.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("bad variant index")?;
            Ok(Shape::Variant(DefId(owner), index))
        }
        _ => Err(format!("decode plan shape `{json}` is malformed")),
    }
}

fn write_fields(fields: &[IrField]) -> Result<J, String> {
    fields
        .iter()
        .map(|field| {
            let refinement = match &field.refinement {
                None => J::Null,
                Some(Refinement::Between { min, max, .. }) => json!({ "between": [min, max] }),
                // Each bound as its exact text, scale included: a JSON
                // number would pass through a float.
                Some(Refinement::DecimalBetween { min, max, .. }) => json!({ "decimal_between": [min.to_string(), max.to_string()] }),
                // The places, and the range they are joined to when there
                // is one, written as a range of decimals is.
                Some(Refinement::AtMostPlaces { places, range: None, .. }) => json!({ "at_most_places": places }),
                Some(Refinement::AtMostPlaces { places, range: Some(range), .. }) => {
                    json!({ "at_most_places": places, "decimal_between": [range.min.to_string(), range.max.to_string()] })
                }
                Some(Refinement::LenBetween { min, max, .. }) => json!({ "len_between": [min, max] }),
                Some(Refinement::NotBlank { length: None, .. }) => json!({ "not_blank": true }),
                Some(Refinement::NotBlank { length: Some((min, max)), .. }) => json!({ "not_blank": true, "len_between": [min, max] }),
                // A plan is data, and a calc has to be run: the plan names
                // the rule, and a decoder that cannot run it refuses every
                // value of the field (`refinement_violation`), so none is
                // decoded unchecked. Encoding needs no rule.
                Some(Refinement::Calc(rule)) => json!({
                    "calc": rule.name,
                    "def": rule.def_id,
                    "refuses_empty_text": rule.refuses_empty_text,
                }),
            };
            // The author's words, on any rule, a calc's included: a built
            // program tells a person what the interpreter does.
            let mut refinement = refinement;
            if let (Some(words), J::Object(rule)) = (field.refinement.as_ref().and_then(Refinement::message), &mut refinement) {
                rule.insert("message".into(), json!(words));
            }
            let mut written = json!({ "name": field.name, "type": write_type(&field.ty)?, "refinement": refinement });
            if let Some(label) = &field.label {
                written["label"] = json!(label);
            }
            if let Some(key) = &field.json_key {
                written["key"] = json!(key);
            }
            Ok(written)
        })
        .collect::<Result<Vec<_>, String>>()
        .map(J::Array)
}

fn read_fields(json: &J) -> Result<Vec<IrField>, String> {
    let span = Span::new(0, 0);
    json.as_array()
        .ok_or("decode plan fields are not an array")?
        .iter()
        .map(|field| {
            let range = |key: &str| -> Option<(i64, i64)> {
                match field.get("refinement")?.get(key)?.as_array()?.as_slice() {
                    [min, max] => Some((min.as_i64()?, max.as_i64()?)),
                    _ => None,
                }
            };
            let length = range("len_between").map(|(min, max)| (min as u64, max as u64));
            let not_blank = field.get("refinement").and_then(|rule| rule.get("not_blank")).and_then(J::as_bool) == Some(true);
            let calc = field.get("refinement").and_then(|rule| Some((rule, rule.get("calc")?.as_str()?)));
            // A range of decimals that does not read is an error, never
            // a field with no rule.
            let decimal_range = match field.get("refinement").and_then(|rule| rule.get("decimal_between")) {
                None => None,
                Some(bounds) => {
                    let bound = |at: usize| bounds.get(at).and_then(J::as_str).and_then(|text| corvid_decimal::Decimal::parse(text).ok());
                    match (bounds.as_array().map(Vec::len), bound(0), bound(1)) {
                        (Some(2), Some(min), Some(max)) => Some((min, max)),
                        _ => return Err(format!("decode plan range `{bounds}` is not two decimals")),
                    }
                }
            };
            // A number of places that does not read is an error too.
            let places = match field.get("refinement").and_then(|rule| rule.get("at_most_places")) {
                None => None,
                Some(written) => match written.as_u64().and_then(|places| u8::try_from(places).ok()).filter(|places| *places <= corvid_decimal::MAX_SCALE) {
                    Some(places) => Some(places),
                    None => return Err(format!("decode plan places `{written}` is not a number of decimal places")),
                },
            };
            let refinement = if let Some(places) = places {
                Some(Refinement::AtMostPlaces { places, range: decimal_range.map(|(min, max)| corvid_ast::DecimalRange { min, max }), message: None })
            } else if let Some((min, max)) = decimal_range {
                Some(Refinement::DecimalBetween { min, max, message: None })
            } else if let Some((rule, name)) = calc {
                Some(Refinement::Calc(corvid_ast::CalcRule {
                    name: name.to_string(),
                    span,
                    // Read below, as every rule's words are.
                    message: None,
                    def_id: rule.get("def").and_then(J::as_u64).and_then(|id| u32::try_from(id).ok()),
                    refuses_empty_text: rule.get("refuses_empty_text").and_then(J::as_bool) == Some(true),
                }))
            } else if let Some((min, max)) = range("between") {
                Some(Refinement::Between { min, max, message: None })
            } else if not_blank {
                Some(Refinement::NotBlank { length, message: None })
            } else {
                length.map(|(min, max)| Refinement::LenBetween { min, max, message: None })
            };
            // The author's words, read back onto whichever rule it is.
            let words = field.get("refinement").and_then(|rule| rule.get("message")).and_then(J::as_str).map(str::to_string);
            let refinement = refinement.map(|rule| rule.with_message(words));
            let json_key = field.get("key").and_then(J::as_str).map(str::to_string);
            let label = field.get("label").and_then(J::as_str).map(str::to_string);
            Ok(IrField { label, name: text(field, "name")?.to_string(), ty: read_type(member(field, "type")?)?, refinement, json_key, span })
        })
        .collect()
}

fn write_decl(decl: &IrType) -> Result<J, String> {
    let variants = decl
        .variants
        .iter()
        .map(|variant| {
            let mut written = json!({ "name": variant.name, "fields": write_fields(&variant.fields)? });
            // Written only when a case names a status, so a program that
            // marks none writes the plan it wrote before.
            if let Some(status) = variant.status {
                written["status"] = json!(status);
            }
            Ok(written)
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({ "id": decl.id.0, "name": decl.name, "fields": write_fields(&decl.fields)?, "variants": variants }))
}

fn read_decl(json: &J) -> Result<IrType, String> {
    let span = Span::new(0, 0);
    let variants = array(json, "variants")?
        .iter()
        .map(|variant| {
            Ok(IrEnumVariant {
                name: text(variant, "name")?.to_string(),
                fields: read_fields(member(variant, "fields")?)?,
                status: match variant.get("status") {
                    None => None,
                    Some(status) => Some(
                        status.as_u64().and_then(|status| u16::try_from(status).ok()).ok_or("a case's `status` is not a status")?,
                    ),
                },
                span,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(IrType {
        id: id(json, "id")?,
        name: text(json, "name")?.to_string(),
        fields: read_fields(member(json, "fields")?)?,
        variants,
        span,
    })
}

#[cfg(test)]
mod tests;
