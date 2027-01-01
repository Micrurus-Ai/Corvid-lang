//! The program as native code lowers it: the checked program with the
//! language's own types rewritten into ordinary records and sum types,
//! and the facts read from it before those rewrites.

use std::collections::HashMap;

use corvid_ir::IrFile;
use corvid_resolve::DefId;

use crate::errors::CodegenError;
use crate::native_tables::NativeTables;
use crate::written_types::WrittenTypes;

/// A checked program rewritten for lowering, with what was read from it
/// before the rewrites changed its types.
pub struct NativeProgram {
    /// The rewritten program.
    pub file: IrFile,
    /// The connectors' dispatch specs, read before `Response` became a
    /// record.
    pub(crate) connector_specs: Option<String>,
    /// What each Python call makes of Python's answer, read from the
    /// declared return types.
    pub(crate) python_calls: Option<String>,
    /// Which parameters are callers, read before a `Caller` became a record.
    pub(crate) caller_params: HashMap<DefId, Vec<usize>>,
    /// The tables the program reaches, as the interpreter describes them.
    pub(crate) tables: NativeTables,
}

/// Rewrite `ir` as native code lowers it.
pub fn rewritten_for_native(ir: &IrFile) -> Result<NativeProgram, CodegenError> {
    // A program with connectors embeds their dispatch specs, the
    // projection the interpreter's runtime gets (native dispatch N1). It
    // reads the program as checked, before the rewrites below: a spec
    // says whether its operation returns a `Response`, which the rewrite
    // turns into a record.
    let connector_specs = corvid_runtime::connectors::connector_calls_json(ir);
    // A program that imports Python embeds its calls the same way, read
    // from the program as checked: what a declared return type makes of
    // Python's answer. Each project file is named from the project, with
    // its checksum, so the binary holds no machine's path and refuses a
    // file changed after the build.
    let python_calls = match ir.sources.as_ref() {
        Some(sources) => corvid_runtime::python_calls::python_calls_json(ir, &sources.project),
        None => corvid_runtime::python_calls::python_calls_json(ir, ir.root_dir.as_deref().unwrap_or(std::path::Path::new("."))),
    }
    .map_err(|reason| CodegenError::not_supported(reason, crate::span_zero()))?;
    // Which parameters are callers is read from the program as checked: the
    // passes below give a `Caller` a record of its own, which no longer
    // reads as one.
    let caller_params = crate::route_parameter_record::caller_parameters(ir);
    // The tables the program reaches, described as the interpreter
    // describes them, before a pass below changes a record's field types.
    let tables = NativeTables::of(ir);
    let mut ir = ir.clone();
    // Lowering's own refusals do not name a rewritten type yet; the check
    // of what native code runs does, through what this returns.
    let _ = rewrite_types(&mut ir);
    // A local bound again with a value native code holds differently
    // becomes a local of its own, so every pass below sees one type per
    // local.
    crate::retyped_locals::rename(&mut ir).map_err(|refused| CodegenError::not_supported(refused.message(), refused.span))?;
    Ok(NativeProgram { file: ir, connector_specs, python_calls, caller_params, tables })
}

/// Rewrite the language's own types in `ir` into the ordinary records and
/// sum types native code lowers, and the statements lowering does not take
/// into ones it does. The check of what native code runs judges the
/// program after this, so it and lowering read one program. The answer
/// says which record stands for which type as the author wrote it, for a
/// message that names one.
pub fn rewrite_types(ir: &mut IrFile) -> WrittenTypes {
    let mut written = WrittenTypes::default();
    // A record named from an imported file becomes the record it is in the
    // merged program, first, so every pass and every lowering below reads
    // one spelling of a record.
    crate::imported_record::represent_imported_records_as_records(ir);
    crate::json_error_record::represent_json_error_as_record(ir);
    // `Response<Body>` becomes a record per body type, after `JsonError`
    // so a body holding one already names its record (native dispatch N4).
    crate::response_record::represent_responses_as_records(ir, &mut written);
    // An `Upload<Format>` becomes one record for every format.
    crate::upload_record::represent_uploads_as_records(ir);
    crate::regex_match_record::represent_regex_match_as_record(ir);
    // A model's `Outputs` becomes a record per model (native local models
    // NL-2c).
    crate::model_outputs_record::represent_model_outputs_as_records(ir);
    crate::text_chunk_record::represent_text_chunk_as_record(ir);
    // A `Refused` answered by asking a field's rule.
    crate::refused_record::represent_refused_as_record(ir);
    // A caught `Failure` and its `FailureKind` (failure values FV-2).
    crate::failure_record::represent_failure_as_record(ir);
    // A `Conflict<Row>` becomes a sum type per row type.
    crate::conflict_record::represent_conflicts_as_sum_types(ir, &mut written);
    // A search result `Ranked<Row>` becomes a record per row type.
    crate::ranked_record::represent_ranked_as_records(ir, &mut written);
    crate::route_parameter_record::represent_route_parameters_as_records(ir);
    // `total += price` on a `Decimal` or time local becomes the rebinding
    // `total = total + price`, and `bill.amount += price` on such a field
    // becomes `bill.amount = bill.amount + price`; ownership and lowering
    // already handle both.
    // A destructuring statement becomes the value bound once and a `let`
    // per name it binds, read from it with the checker's types, before
    // the renaming below and ownership see it.
    crate::destructure_lets::expand(ir);
    // `bill.rows[0] = 4` in steps, before a compound one is read: its last
    // step may be a field of a text-held type.
    crate::mixed_place::rewrite_mixed_places(ir);
    crate::scalar_compound::rewrite_scalar_compound_assignments(ir);
    written
}
