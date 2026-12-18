//! The native backend holds a `TextChunk` as an ordinary record.
//!
//! `text.chunks(size)` answers with the compiler-known `TextChunk`, which
//! the interpreter holds as a record with the fields
//! `corvid_types::text_chunk_fields` declares, in that order, under the
//! reserved `TEXT_CHUNK_TYPE_ID`. Rewriting the type into that record once,
//! before ownership analysis, as `RegexMatch` is, lets every native record
//! mechanism apply unchanged: field reads, reference counting, list slots,
//! JSON encoding and the decode plan the runtime builds the chunks from.

use corvid_ast::Span;
use corvid_ir::{IrField, IrFile, IrType};
use corvid_types::{Type, TEXT_CHUNK_TYPE_ID};

/// Rewrite every `TextChunk` in `ir` as its record, and declare the record
/// when the program mentions one.
pub(crate) fn represent_text_chunk_as_record(ir: &mut IrFile) {
    let mut mentioned = false;
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        mentioned |= slot.replace_within(&mut |ty| {
            if matches!(ty, Type::TextChunk) {
                *ty = Type::Struct(TEXT_CHUNK_TYPE_ID);
                true
            } else {
                false
            }
        });
    });
    if mentioned && !ir.types.iter().any(|ty| ty.id == TEXT_CHUNK_TYPE_ID) {
        ir.types.push(text_chunk_record());
    }
}

/// The record declaration native code uses for `TextChunk`.
pub fn text_chunk_record() -> IrType {
    let span = Span::new(0, 0);
    IrType {
        id: TEXT_CHUNK_TYPE_ID,
        name: "TextChunk".into(),
        fields: corvid_types::text_chunk_fields()
            .into_iter()
            .map(|(name, ty)| IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_record_has_the_interpreter_s_fields_in_order() {
        let names: Vec<String> = text_chunk_record().fields.iter().map(|f| f.name.clone()).collect();
        let expected: Vec<String> = corvid_types::text_chunk_fields().iter().map(|(name, _)| name.to_string()).collect();
        assert_eq!(names, expected);
    }
}
