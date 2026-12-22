//! The native backend holds an `Upload<Format>` as an ordinary record.
//!
//! A route that takes `body Upload<Format>` receives the first file part
//! of a multipart request. `corvid serve` holds it as a record with the
//! fields `corvid_types::UPLOAD_FIELDS` names: the file's name, its media
//! type, its size and its content. Native code holds it as the record
//! those fields describe, under `corvid_types::UPLOAD_TYPE_ID`, one for
//! every format, since the format only decides which media types a server
//! accepts. Rewriting the type once, before ownership analysis, lets
//! every native record mechanism apply unchanged: field reads, reference
//! counting and the decode plan the route runner builds the record from.
//! The accessors `filename()`, `content_type()` and `size()` are field
//! reads. `bytes()` and `text()` ask the runtime, which reads a file the
//! run holds on disk only then (`ffi_bridge::upload_route_exports`), in
//! `lowering/expr`.

use corvid_ast::Span;
use corvid_ir::{IrField, IrFile, IrType};
use corvid_types::{Type, UPLOAD_FIELDS, UPLOAD_TYPE_ID};

/// Rewrite every `Upload<Format>` in `ir` as its record, and declare the
/// record when the program mentions one.
pub(crate) fn represent_uploads_as_records(ir: &mut IrFile) {
    let mut mentioned = false;
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        mentioned |= slot.replace_within(&mut |ty| {
            if matches!(ty, Type::Upload(_)) {
                *ty = Type::Struct(UPLOAD_TYPE_ID);
                true
            } else {
                false
            }
        });
    });
    if mentioned && !ir.types.iter().any(|ty| ty.id == UPLOAD_TYPE_ID) {
        ir.types.push(upload_record());
    }
}

/// The record declaration native code uses for `Upload<Format>`.
pub fn upload_record() -> IrType {
    let span = Span::new(0, 0);
    let types = [Type::String, Type::String, Type::Int, Type::Bytes];
    IrType {
        id: UPLOAD_TYPE_ID,
        name: "Upload".into(),
        fields: UPLOAD_FIELDS
            .iter()
            .zip(types)
            .map(|(name, ty)| IrField { name: (*name).into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_serve_s_fields_in_order() {
        let record = upload_record();
        let names: Vec<&str> = record.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, UPLOAD_FIELDS);
    }
}
