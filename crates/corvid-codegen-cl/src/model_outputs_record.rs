//! The native backend holds a `model.Outputs` as an ordinary record
//! (native local models NL-2c).
//!
//! A call of a model with several outputs returns `detector.Outputs`, a
//! record with one tensor field per output, in the file's order. The
//! interpreter holds every model's under `MODEL_OUTPUTS_TYPE_ID`, but
//! native records have fixed field types, so each model's outputs get a
//! record of their own, with an id from
//! `corvid_types::MODEL_OUTPUTS_RECORD_IDS` and the name `detector.Outputs`.
//! Rewriting the type once, before ownership analysis, as `Response` is,
//! lets every native record mechanism apply unchanged: field reads,
//! reference counting, slots, `==`, and the decode plan the runtime builds
//! the record from.

use corvid_ast::Span;
use corvid_ir::{IrField, IrFile, IrType};
use corvid_resolve::DefId;
use corvid_types::{ModelOutputs, Type, MODEL_OUTPUTS_RECORD_IDS};

/// Rewrite every `model.Outputs` in `ir` as its record, and declare one
/// record per model.
pub(crate) fn represent_model_outputs_as_records(ir: &mut IrFile) {
    let mut seen: Vec<ModelOutputs> = Vec::new();
    corvid_ir::for_each_compiled_type_mut(ir, &mut |slot| {
        slot.replace_within(&mut |ty| {
            let Type::ModelOutputs(outputs) = ty else { return false };
            let index = seen.iter().position(|known| known == outputs).unwrap_or_else(|| {
                seen.push(outputs.clone());
                seen.len() - 1
            });
            *ty = Type::Struct(record_id(index));
            true
        });
    });
    for (index, outputs) in seen.into_iter().enumerate() {
        ir.types.push(outputs_record(record_id(index), outputs));
    }
}

/// Whether `id` is a record this pass declared.
pub(crate) fn is_model_outputs_record(id: DefId) -> bool {
    MODEL_OUTPUTS_RECORD_IDS.contains(&id.0)
}

fn record_id(index: usize) -> DefId {
    let id = MODEL_OUTPUTS_RECORD_IDS.start + u32::try_from(index).expect("fewer models than the band holds");
    assert!(MODEL_OUTPUTS_RECORD_IDS.contains(&id), "more models with several outputs than the reserved band holds");
    DefId(id)
}

fn outputs_record(id: DefId, outputs: ModelOutputs) -> IrType {
    let span = Span::new(0, 0);
    IrType {
        id,
        name: outputs.type_name(),
        fields: outputs
            .fields
            .into_iter()
            .map(|(name, ty)| IrField { name, ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_model_gets_one_record_named_for_it_with_its_outputs_in_order() {
        let tensor = Type::Tensor { element: corvid_models::ElementType::Float32, shape: vec![corvid_models::Dim::Fixed(2)] };
        let outputs = ModelOutputs { model: "pair".into(), sha256: "ab".into(), fields: vec![("doubled".into(), tensor.clone()), ("sum".into(), tensor)] };
        let record = outputs_record(record_id(0), outputs);
        assert_eq!(record.name, "pair.Outputs");
        assert_eq!(record.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["doubled", "sum"]);
        assert!(is_model_outputs_record(record.id));
        assert!(!is_model_outputs_record(DefId(7)));
    }
}
