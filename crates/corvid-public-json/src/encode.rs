//! The encoder: a value of a Corvid type in, public JSON out.
//!
//! The walk follows the type, not the value, so a representation that
//! does not tag its values (native code) reads them the same way the
//! interpreter does, and an empty `Map<Int, V>` still encodes as an
//! array of pairs.

use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;
use serde_json::{json, Map, Value as J};
use std::collections::HashMap;

/// What every trace record writes in place of a secret's text.
pub const REDACTED_SECRET: &str = "<redacted>";

/// Reads values of one representation for the encoder. Each method
/// receives a value its type says has that shape; a representation
/// that finds otherwise reports it, and encoding fails with that reason.
pub trait ValueReader {
    type Value;

    fn int(&mut self, value: &Self::Value) -> Result<i64, String>;
    fn float(&mut self, value: &Self::Value) -> Result<f64, String>;
    fn bool(&mut self, value: &Self::Value) -> Result<bool, String>;
    fn string(&mut self, value: &Self::Value) -> Result<String, String>;
    /// The payload of an `Option`, or `None`.
    fn option(&mut self, option: &Type, value: &Self::Value) -> Result<Option<Self::Value>, String>;
    fn list(&mut self, list: &Type, value: &Self::Value) -> Result<Vec<Self::Value>, String>;
    fn map(&mut self, map: &Type, value: &Self::Value) -> Result<Vec<(Self::Value, Self::Value)>, String>;
    /// Whether a `Result` is `Ok`, and its payload.
    fn result(&mut self, result: &Type, value: &Self::Value) -> Result<(bool, Self::Value), String>;
    /// A record's fields in declaration order.
    fn record(&mut self, record: &IrType, value: &Self::Value) -> Result<Vec<Self::Value>, String>;
    /// The variant index of a sum-type value and that variant's fields.
    fn variant(&mut self, sum: &IrType, value: &Self::Value) -> Result<(usize, Vec<Self::Value>), String>;
    /// The inner value and the provenance entries of a `Grounded` value.
    fn grounded(&mut self, grounded: &Type, value: &Self::Value) -> Result<(Self::Value, Vec<J>), String>;
    /// How sure a model was of this value, from 0 to 1 (confidence on
    /// values CV-6): what an `Uncertain<T>` writes beside its value. A
    /// value that carries none is a sure one.
    fn confidence(&mut self, _value: &Self::Value) -> f64 {
        1.0
    }
    fn json(&mut self, value: &Self::Value) -> Result<J, String>;
    /// B06 — a `Decimal`, time or currency value of type `ty`.
    fn text_scalar(&mut self, ty: &Type, value: &Self::Value) -> Result<crate::text_scalar::TextScalar, String>;
    /// A `Secret`, which has no JSON form, so every reader refuses by
    /// default and `to_json` can never write one. Only the native runtime
    /// call's reader accepts one, for a tool argument: `<redacted>` in
    /// the form every record of the call holds, the text in the form the
    /// tool's implementation receives (native dispatch N3c).
    fn secret(&mut self, value: &Self::Value) -> Result<J, String> {
        let _ = value;
        Err(no_json_form(&Type::Secret))
    }
    /// A database handle, written as the one recorded form both engines
    /// print it in (`DbHandleInner::recorded` in `corvid-runtime`): a
    /// marker naming it, never a value that can be read back into a
    /// handle. Every reader refuses by default; only native code's reader
    /// writes one, for a run's printed result, as the interpreter prints it.
    fn db_handle(&mut self, value: &Self::Value) -> Result<J, String> {
        let _ = value;
        Err(no_json_form(&Type::DbHandle))
    }
    /// A JSON builder, written as the fields it holds now
    /// (`corvid_runtime::json::builder_fields`), never a value that can be
    /// read back into a builder. Every reader refuses by default; only
    /// native code's reader writes one, for a run's printed and recorded
    /// result, as the interpreter writes it.
    fn json_builder(&mut self, value: &Self::Value) -> Result<J, String> {
        let _ = value;
        Err(no_json_form(&Type::JsonBuilder))
    }
    /// The SHA-256 of an upload's content, for a reader that writes the
    /// form a trace records: an `Upload` is then written as its name, media
    /// type, size and this digest, never its content, as the interpreter
    /// records one. `None`, the default, writes the record as it is.
    fn upload_digest(&mut self, content: &Self::Value) -> Option<String> {
        let _ = content;
        None
    }
    /// A `Tensor`, written in its one JSON form (`TensorValue::to_json`).
    /// The interpreter and native code hold tensors; any other reader
    /// refuses.
    fn tensor(&mut self, value: &Self::Value) -> Result<corvid_models::TensorValue, String> {
        let _ = value;
        Err("a `Tensor` is held only by the interpreter".to_string())
    }
    /// An `Embedding<m>`'s vector, for a reader that writes a built
    /// program's table row, which the runtime stores with the column's
    /// model. An embedding has no public JSON, so every other reader
    /// refuses.
    fn embedding(&mut self, ty: &Type, value: &Self::Value) -> Result<corvid_models::TensorValue, String> {
        let _ = value;
        Err(no_json_form(ty))
    }
    /// Whether a record's embedding fields are written, through
    /// [`Self::embedding`]: only for a built program's table row. Every
    /// other reader leaves them out, as the application contract
    /// describes the record.
    fn writes_embeddings(&self) -> bool {
        false
    }
}

/// Encode `value`, of type `ty`, as public JSON.
pub fn encode<R: ValueReader>(
    value: &R::Value,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    reader: &mut R,
) -> Result<J, String> {
    Encoder { types_by_id, reader, shown_to_a_model: false }.encode(value, ty)
}

/// Encode `value` as a prompt shows it to a model: the public form, with
/// a `Grounded` or `Uncertain` value written as the value it holds, at
/// every depth. Where a value came from and how sure it is stay with the
/// runtime. A model has no use for a source list; it would be billed for
/// reading one; and a source's time of reading inside the question would
/// make it a different question on every run, which no recorded answer
/// could match.
///
/// The interpreter and compiled code both show a prompt's arguments
/// through this one function, so the two cannot differ.
pub fn encode_shown_to_a_model<R: ValueReader>(
    value: &R::Value,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    reader: &mut R,
) -> Result<J, String> {
    Encoder { types_by_id, reader, shown_to_a_model: true }.encode(value, ty)
}

/// Encode `value` as compact public JSON text with sorted object keys:
/// `value.to_json()`.
pub fn encode_text<R: ValueReader>(
    value: &R::Value,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    reader: &mut R,
) -> Result<String, String> {
    encode(value, ty, types_by_id, reader).map(|json| json.to_string())
}

struct Encoder<'a, R: ValueReader> {
    types_by_id: &'a HashMap<DefId, &'a IrType>,
    reader: &'a mut R,
    /// See [`encode_shown_to_a_model`].
    shown_to_a_model: bool,
}

impl<R: ValueReader> Encoder<'_, R> {
    fn encode(&mut self, value: &R::Value, ty: &Type) -> Result<J, String> {
        Ok(match ty {
            Type::Int => J::from(self.reader.int(value)?),
            Type::Float => {
                let f = self.reader.float(value)?;
                if !f.is_finite() {
                    return Err(format!("the Float {f} has no JSON form"));
                }
                J::from(f)
            }
            Type::String => J::String(self.reader.string(value)?),
            Type::Bool => J::Bool(self.reader.bool(value)?),
            Type::Nothing => J::Null,
            Type::Tainted(inner) => self.encode(value, inner)?,
            // `{"value": T, "confidence": 0.62}`: the shape a grounded
            // value has, with the confidence in place of the sources.
            Type::Uncertain(inner) if self.shown_to_a_model => self.encode(value, inner)?,
            Type::Uncertain(inner) => {
                let confidence = self.reader.confidence(value);
                json!({ "value": self.encode(value, inner)?, "confidence": confidence })
            }
            Type::Option(inner) => match self.reader.option(ty, value)? {
                Some(payload) => self.encode(&payload, inner)?,
                None => J::Null,
            },
            Type::List(element) => {
                let items = self.reader.list(ty, value)?;
                J::Array(items.iter().map(|item| self.encode(item, element)).collect::<Result<_, _>>()?)
            }
            Type::Map(key, item) => {
                let entries = self.reader.map(ty, value)?;
                if matches!(**key, Type::String) {
                    let mut object = Map::new();
                    for (k, v) in &entries {
                        let name = self.reader.string(k)?;
                        object.insert(name, self.encode(v, item)?);
                    }
                    J::Object(object)
                } else {
                    J::Array(
                        entries
                            .iter()
                            .map(|(k, v)| Ok(J::Array(vec![self.encode(k, key)?, self.encode(v, item)?])))
                            .collect::<Result<_, String>>()?,
                    )
                }
            }
            // `tag` repeats which key is present. The contract schema
            // allows it, and existing clients branch on it.
            Type::Result(ok, err) => match self.reader.result(ty, value)? {
                (true, payload) => json!({ "tag": "ok", "ok": self.encode(&payload, ok)? }),
                (false, payload) => json!({ "tag": "err", "err": self.encode(&payload, err)? }),
            },
            Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
                let decl = *self
                    .types_by_id
                    .get(id)
                    .ok_or_else(|| format!("the type `{}` has no declaration", ty.display_name()))?;
                if *id == corvid_types::UPLOAD_TYPE_ID {
                    self.upload(decl, value)?
                } else if decl.variants.is_empty() {
                    self.record(decl, value)?
                } else {
                    self.sum(decl, value)?
                }
            }
            Type::Conflict(row, _) => self.sum(&crate::conflict_decl(row), value)?,
            Type::JsonError => self.record(&crate::json_error_decl(), value)?,
            Type::Failure => self.record(&crate::failure_decl(), value)?,
            Type::FailureKind => self.sum(&crate::failure_kind_decl(), value)?,
            Type::Segment => self.record(&crate::segment_decl(), value)?,
            Type::TextChunk => self.record(&crate::text_chunk_decl(), value)?,
            Type::Refused => self.record(&crate::refused_decl(), value)?,
            Type::Ranked(item) => self.record(&crate::ranked_decl(item), value)?,
            Type::Tensor { .. } => self.reader.tensor(value)?.to_json(),
            Type::ModelOutputs(outputs) => self.record(&crate::model_outputs_decl(outputs), value)?,
            // The cursor-pagination envelope `{items, next_cursor, has_more}`.
            Type::Page(item) => {
                let span = corvid_ast::Span::new(0, 0);
                // Only the fields are read; the id is never looked up.
                let decl = IrType {
                    id: DefId(0),
                    name: "Page".into(),
                    fields: Type::page_fields(item)
                        .into_iter()
                        .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
                        .collect(),
                    variants: Vec::new(),
                    span,
                };
                self.record(&decl, value)?
            }
            Type::Grounded(inner) => {
                let (payload, sources) = self.reader.grounded(ty, value)?;
                let held = self.encode(&payload, inner)?;
                if self.shown_to_a_model {
                    held
                } else {
                    json!({ "value": held, "sources": sources })
                }
            }
            Type::JsonValue => self.reader.json(value)?,
            Type::Secret => self.reader.secret(value)?,
            Type::DbHandle => self.reader.db_handle(value)?,
            Type::JsonBuilder => self.reader.json_builder(value)?,
            Type::Embedding(_) => self.reader.embedding(ty, value)?.to_json(),
            // B06 — exact text, printed by the type's own crate.
            ty if crate::text_scalar::name(ty).is_some() => J::String(self.reader.text_scalar(ty, value)?.to_text()),
            other => return Err(no_json_form(other)),
        })
    }

    fn sum(&mut self, decl: &IrType, value: &R::Value) -> Result<J, String> {
        let (index, fields) = self.reader.variant(decl, value)?;
        let variant = decl.variants.get(index).ok_or_else(|| format!("`{}` has no variant {index}", decl.name))?;
        let encoded = variant
            .fields
            .iter()
            .zip(&fields)
            .map(|(field, field_value)| self.encode(field_value, &field.ty))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(variant_json(&decl.name, &variant.name, encoded))
    }

    /// An `Upload` held as its record: as it is, or, for a reader that
    /// records, its name, media type, size and digest, never its content.
    fn upload(&mut self, decl: &IrType, value: &R::Value) -> Result<J, String> {
        let fields = self.reader.record(decl, value)?;
        let [.., content] = fields.as_slice() else {
            return Err("an upload's record has no content".to_string());
        };
        let Some(digest) = self.reader.upload_digest(content) else {
            return self.record(decl, value);
        };
        let mut object = Map::new();
        for (field, field_value) in decl.fields.iter().zip(&fields).take(3) {
            object.insert(field.name.clone(), self.encode(field_value, &field.ty)?);
        }
        object.insert("sha256".to_string(), J::String(digest));
        Ok(J::Object(object))
    }

    fn record(&mut self, decl: &IrType, value: &R::Value) -> Result<J, String> {
        let fields = self.reader.record(decl, value)?;
        let mut object = Map::new();
        for (field, field_value) in decl.fields.iter().zip(&fields) {
            // An embedding never leaves the server, so its field is not
            // sent, as the application contract describes the record.
            if field.ty.mentions_embedding() && !self.reader.writes_embeddings() {
                continue;
            }
            object.insert(field.key().to_string(), self.encode(field_value, &field.ty)?);
        }
        Ok(J::Object(object))
    }
}

/// Why a value of `ty` cannot be written. Not [`crate::has_json_form`],
/// which is about reading one: some types are written and never read (a
/// `Secret`, written redacted; a grounded value, written as what it holds;
/// a search result, written as its record), so the two lists differ.
fn no_json_form(ty: &Type) -> String {
    match ty {
        Type::Weak(_, _) => "a weak reference has no JSON form".into(),
        Type::Function { .. } => "a function has no JSON form".into(),
        Type::DbHandle => "a database handle has no JSON form".into(),
        Type::JsonBuilder => "a JSON builder has no JSON form; call json_object_finish".into(),
        Type::Stream(_) => "a stream has no single JSON form".into(),
        Type::Partial(_) => "a partial value has no JSON form".into(),
        Type::ResumeToken(_) => "a resume token has no JSON form".into(),
        other => format!("`{}` has no JSON form", other.display_name()),
    }
}

/// The public JSON of one variant of the sum type `type_name`, its fields
/// already encoded in declaration order. The encoder writes every variant
/// through this, and a runtime that builds a variant's JSON itself (a
/// caught failure's kind) calls it too, so the shape has one definition.
pub fn variant_json(type_name: &str, variant: &str, fields: Vec<J>) -> J {
    json!({ "tag": "variant", "type": type_name, "variant": variant, "fields": fields })
}
