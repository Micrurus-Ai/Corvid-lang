//! Every field of a decoded value that a calc rule holds, found by the
//! value's type (calc refinements, `docs/proposals/calc-refinements.md`).
//!
//! A decoder cannot run a calc, so a caller that can decodes first and then
//! runs each rule on the value it got. This walk finds the fields: each
//! record and variant field refined by a calc, however deep, through lists,
//! maps, options, results and grounded values, outermost first, each with
//! its place named as the decoder names places (`lines[1].sku`,
//! `fields[0]`, `ok`). It reads the value through [`ValueReader`], so any
//! engine that encodes values can walk them.
//!
//! The interpreter's own walk (`corvid_vm::hold_decoded_every`) reads its
//! values without their types, so it is a second walk for now; a test in
//! `corvid-vm` runs both on the same values and holds their places and
//! order equal.

use crate::{push_path_key, ValueReader};
use corvid_ast::CalcRule;
use corvid_ir::{IrField, IrType};
use corvid_resolve::DefId;
use corvid_types::Type;
use std::collections::HashMap;

/// One field a calc rule holds, as the walk meets it.
pub struct CalcField<'a, V> {
    /// Where the value sits, named as the decoder names a place.
    pub path: &'a str,
    /// The record or variant that declares the field.
    pub owner: &'a str,
    pub field: &'a IrField,
    pub rule: &'a CalcRule,
    pub value: &'a V,
}

/// Call `visit` on each calc-refined field inside `value`, of type `ty`,
/// placed under `root`. `visit` answers whether to go on; the walk stops
/// at the first `false`, or the first error, which it returns.
pub fn for_each_calc_field<R: ValueReader>(
    value: &R::Value,
    ty: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    reader: &mut R,
    root: &str,
    visit: &mut dyn FnMut(CalcField<'_, R::Value>) -> Result<bool, String>,
) -> Result<(), String> {
    let mut path = root.to_string();
    Walk { types_by_id, reader, visit }.walk(value, ty, &mut path).map(|_| ())
}

struct Walk<'a, 'v, R: ValueReader> {
    types_by_id: &'a HashMap<DefId, &'a IrType>,
    reader: &'a mut R,
    visit: &'v mut dyn FnMut(CalcField<'_, R::Value>) -> Result<bool, String>,
}

impl<R: ValueReader> Walk<'_, '_, R> {
    /// Walk `value`; `Ok(false)` once `visit` asked to stop. `path` is left
    /// as it was found.
    fn walk(&mut self, value: &R::Value, ty: &Type, path: &mut String) -> Result<bool, String> {
        let mark = path.len();
        let going = match ty {
            // A taint is a mark the checker keeps; the value is the plain one.
            Type::Tainted(inner) => self.walk(value, inner, path)?,
            Type::Option(inner) => match self.reader.option(ty, value)? {
                Some(payload) => self.walk(&payload, inner, path)?,
                None => true,
            },
            Type::Grounded(inner) => {
                let (payload, _) = self.reader.grounded(ty, value)?;
                self.walk(&payload, inner, path)?
            }
            Type::List(element) => {
                for (index, item) in self.reader.list(ty, value)?.iter().enumerate() {
                    path.push_str(&format!("[{index}]"));
                    let going = self.walk(item, element, path)?;
                    path.truncate(mark);
                    if !going {
                        return Ok(false);
                    }
                }
                true
            }
            // As the decoder reads a map: an object by its text keys, or a
            // list of `[key, value]` pairs.
            Type::Map(key, item) => {
                for (index, (k, v)) in self.reader.map(ty, value)?.iter().enumerate() {
                    if matches!(**key, Type::String) {
                        let name = self.reader.string(k)?;
                        push_path_key(path, &name);
                    } else {
                        path.push_str(&format!("[{index}][0]"));
                        let going = self.walk(k, key, path)?;
                        path.truncate(mark);
                        if !going {
                            return Ok(false);
                        }
                        path.push_str(&format!("[{index}][1]"));
                    }
                    let going = self.walk(v, item, path)?;
                    path.truncate(mark);
                    if !going {
                        return Ok(false);
                    }
                }
                true
            }
            Type::Result(ok, err) => {
                let (is_ok, payload) = self.reader.result(ty, value)?;
                push_path_key(path, if is_ok { "ok" } else { "err" });
                let going = self.walk(&payload, if is_ok { ok } else { err }, path)?;
                path.truncate(mark);
                going
            }
            Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
                let decl = *self.types_by_id.get(id).ok_or_else(|| format!("the type `{}` has no declaration", ty.display_name()))?;
                if decl.variants.is_empty() {
                    self.record(decl, value, path)?
                } else {
                    self.variant(decl, value, path)?
                }
            }
            Type::Ranked(item) => self.record(&crate::ranked_decl(item), value, path)?,
            Type::Conflict(row, _) => self.variant(&crate::conflict_decl(row), value, path)?,
            // Anything else holds no record a program declares, so no rule.
            _ => true,
        };
        path.truncate(mark);
        Ok(going)
    }

    fn record(&mut self, decl: &IrType, value: &R::Value, path: &mut String) -> Result<bool, String> {
        let mark = path.len();
        let fields = self.reader.record(decl, value)?;
        for (field, inner) in decl.fields.iter().zip(&fields) {
            push_path_key(path, field.key());
            let going = self.field(&decl.name, field, inner, path)?;
            path.truncate(mark);
            if !going {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn variant(&mut self, decl: &IrType, value: &R::Value, path: &mut String) -> Result<bool, String> {
        let mark = path.len();
        let (index, fields) = self.reader.variant(decl, value)?;
        let shape = decl.variants.get(index).ok_or_else(|| format!("`{}` has no variant {index}", decl.name))?;
        push_path_key(path, "fields");
        let fields_mark = path.len();
        for (position, (field, inner)) in shape.fields.iter().zip(&fields).enumerate() {
            path.push_str(&format!("[{position}]"));
            let going = self.field(&shape.name, field, inner, path)?;
            path.truncate(fields_mark);
            if !going {
                path.truncate(mark);
                return Ok(false);
            }
        }
        path.truncate(mark);
        Ok(true)
    }

    /// The field's own rule first, then the rules inside its value.
    fn field(&mut self, owner: &str, field: &IrField, value: &R::Value, path: &mut String) -> Result<bool, String> {
        if let Some(rule) = field.refinement.as_ref().and_then(|refinement| refinement.calc()) {
            if !(self.visit)(CalcField { path, owner, field, rule, value })? {
                return Ok(false);
            }
        }
        self.walk(value, &field.ty, path)
    }
}
