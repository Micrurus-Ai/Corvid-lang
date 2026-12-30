//! `T.from_json(text)`, `T.from_json_strict(text)` and `value.to_json()`
//! in native code.
//!
//! Both directions are the shared public JSON mapping, run by the
//! runtime's `corvid_json_decode_typed` and `corvid_json_encode_typed`.
//! This module embeds, once per type, the plan the runtime follows (the
//! type, the declarations it reaches, and which typeinfo each shape
//! uses, which also tells the encoder which options are boxed). A
//! decode allocates the `Result<T, JsonError>` wrapper and lets the
//! runtime fill its payload; an encode passes the value and receives
//! the text.

use super::*;
use corvid_public_json::{builder_shapes, reachable_types, DecodePlan, Shape};
use std::collections::{BTreeMap, HashSet};

/// Whether native code can decode JSON into `target` and encode it:
/// every shape the mapping builds or reads for it has a native
/// representation. `Grounded` is excluded because decoding never
/// fabricates provenance, on either tier; encoding one is
/// [`native_json_encodable_type`]. A `JsonValue` crosses only for the
/// standard tools that make and read one ([`native_runtime_call_types`]).
pub fn native_public_json_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: false, embeddings: false, handles: false, json_values: false }.check(target, &mut HashSet::new())
}

/// Whether native code can encode `target` as JSON: everything it can
/// decode, and a `Grounded<T>` of those, alone or inside a record, a list
/// or an option, written `{"value": T, "sources": [...]}` as the
/// interpreter writes it (grounded methods GM-4c-2). A native grounded
/// value is a heap value whose sources are found from its address.
pub fn native_json_encodable_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: true, embeddings: false, handles: false, json_values: false }.check(target, &mut HashSet::new())
}

/// Whether native code can run `value.to_json()` on `target`: what
/// [`native_json_encodable_type`] writes, and a `JsonValue`, alone or
/// inside a record, a list or an option, written as the JSON it holds,
/// as the interpreter writes one (`corvid-vm`'s `value_to_json`).
pub fn native_to_json_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: true, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether a prompt's answer of type `target` can be read by native code:
/// what [`native_public_json_type`] decodes, and a `JsonValue`, whose form
/// is the JSON itself, as the interpreter reads a model's answer into one.
pub fn native_prompt_reply_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: false, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether a prompt's argument of type `target` can be shown to a model by
/// native code: what [`native_json_encodable_type`] writes, and a
/// `JsonValue`, written as the JSON it holds, as the interpreter shows it.
pub fn native_prompt_argument_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: true, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether a built program can send `target` across its edge as JSON: a
/// route's answer, stream items or body, a job's result. What
/// [`native_json_encodable_type`] writes, and a `JsonValue`, written as
/// the JSON it holds, as `corvid serve` and the interpreter's job
/// executor write one.
pub(crate) fn native_edge_answer_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: true, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether a built program can read `target` from JSON at its edge: a
/// job's arguments. What [`native_public_json_type`] decodes, and a
/// `JsonValue`, read as the JSON itself, as the interpreter's job executor
/// reads one.
pub(crate) fn native_edge_input_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: false, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether a run's result of type `target` can be printed by native code:
/// what [`native_json_encodable_type`] writes, a database handle in
/// the form the interpreter prints it in (`DbHandleInner::recorded`), and
/// an untyped `JsonValue` as the JSON it holds and a `JsonBuilder` as the
/// fields it holds, as the interpreter prints each (`corvid-vm`'s
/// `value_to_json`).
pub fn native_printed_result_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: false, grounded: true, embeddings: false, handles: true, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether `target`, a table call's argument or answer, crosses to the
/// runtime: public JSON, where each `Secret` is its text for the runtime
/// to seal or has opened, and each `Embedding` its vector, which the
/// runtime stores with the column's model or has read back for it
/// (`tables::row_bridge`).
pub fn native_table_row_form(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: true, grounded: false, embeddings: true, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether `target` has a native JSON form once `Secret` positions are
/// allowed: the answer of a tool the runtime holds as a secret
/// (`secret(name)`, `random_token(bytes)`), which only the runtime call's
/// decoder builds, and a runtime call's arguments, which it writes as
/// `<redacted>` or reveals to the tool (native dispatch N3).
pub fn native_form_with_secrets(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: true, grounded: false, embeddings: false, handles: false, json_values: false }.check(target, &mut HashSet::new())
}

/// Whether a value of type `target` can be recorded in a trace by native
/// code (a run's arguments, an `approve`'s): what
/// [`native_form_with_secrets`] writes, each `Secret` as `<redacted>`, and
/// a `JsonValue` as the JSON it holds, as the interpreter records one.
pub(crate) fn native_recorded_value_type(target: &Type, types: &[corvid_ir::IrType]) -> bool {
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    Decodable { types: &by_id, secrets: true, grounded: false, embeddings: false, handles: false, json_values: true }.check(target, &mut HashSet::new())
}

/// Whether native code can make `tool`'s runtime call: every parameter
/// has a native JSON form and so does the result, where a tool whose
/// result the runtime holds as a secret may return one. The code
/// generator and the driver's tier picker both ask this.
pub fn native_runtime_call_types(tool: &corvid_ir::IrTool, types: &[corvid_ir::IrType]) -> bool {
    runtime_call_types(tool, types, false)
}

/// [`native_runtime_call_types`] for a call the program declares: a tool
/// of its own, which a host implements, or a connector operation, which
/// the runtime sends. Its arguments and answer may also hold a
/// `JsonValue`, sent and read as the JSON itself, as the interpreter sends
/// and reads it. The runtime's own tools and a Python call keep
/// [`native_runtime_call_types`].
pub fn native_declared_call_types(tool: &corvid_ir::IrTool, types: &[corvid_ir::IrType]) -> bool {
    runtime_call_types(tool, types, true)
}

fn runtime_call_types(tool: &corvid_ir::IrTool, types: &[corvid_ir::IrType], declared: bool) -> bool {
    // A `std:db` call passes its handle as the runtime's own object, and
    // `db_open` answers one the runtime builds; no JSON carries either.
    let db_call = corvid_runtime::ffi_bridge::db_exports::is_native_db_tool(&tool.name);
    // A `JsonValue` crosses as the JSON it holds only for the standard
    // tools that make and read one (std:json's reads, `db_query_rows`),
    // which the runtime answers by the interpreter's own code, and for a
    // call the program declares (its own tool, a connector operation).
    let json_values = db_call || corvid_runtime::json::is_read_tool(&tool.name) || declared;
    // A std:json builder call passes its builder as the runtime's own
    // object, and `json_object_new` and each `json_object_set_*` answer
    // one; no JSON carries a builder.
    let builder_call = corvid_runtime::json::is_builder_tool(&tool.name);
    let by_id: HashMap<DefId, &corvid_ir::IrType> = types.iter().map(|ty| (ty.id, ty)).collect();
    let result_is_native = if db_call && tool.return_ty == Type::Result(Box::new(Type::DbHandle), Box::new(Type::String)) {
        true
    } else if builder_call && tool.return_ty == Type::JsonBuilder {
        true
    } else if corvid_runtime::runtime::is_stdlib_secret_value_tool(&tool.name) {
        native_form_with_secrets(&tool.return_ty, types)
    } else {
        Decodable { types: &by_id, secrets: false, grounded: false, embeddings: false, handles: false, json_values }.check(&tool.return_ty, &mut HashSet::new())
    };
    // A parameter may hold a secret: the runtime call writes it as
    // `<redacted>` in every record and reveals it only to the tool. It is
    // encoded only, so it may be a grounded value, written with its
    // sources as the interpreter writes it (grounded methods GM-4c-3).
    let sent = Decodable { types: &by_id, secrets: true, grounded: true, embeddings: false, handles: false, json_values };
    result_is_native
        && tool.params.iter().all(|p| {
            (db_call && p.ty == Type::DbHandle) || (builder_call && p.ty == Type::JsonBuilder) || sent.check(&p.ty, &mut HashSet::new())
        })
}

struct Decodable<'a, 'types> {
    types: &'a HashMap<DefId, &'types corvid_ir::IrType>,
    secrets: bool,
    /// Whether a `Grounded<T>` is accepted: for encoding only.
    grounded: bool,
    /// Whether an `Embedding` is accepted: only in a table row.
    embeddings: bool,
    /// Whether a `DbHandle` is accepted: only in a run's printed result,
    /// written in the form the interpreter prints it in.
    handles: bool,
    /// Whether a `JsonValue` is accepted: only for the standard tools that
    /// make and read one (`native_runtime_call_types`).
    json_values: bool,
}

impl Decodable<'_, '_> {
    fn check(&self, ty: &Type, seen: &mut HashSet<DefId>) -> bool {
        decodable(ty, self, seen)
    }
}

fn decodable(ty: &Type, rules: &Decodable<'_, '_>, seen: &mut HashSet<DefId>) -> bool {
    let types = rules.types;
    match ty {
        Type::Secret => rules.secrets,
        Type::Grounded(inner) => rules.grounded && decodable(inner, rules, seen),
        // Native local models NL-1 — a tensor travels in its one JSON form.
        Type::Tensor { .. } => true,
        Type::Embedding(_) => rules.embeddings,
        Type::DbHandle => rules.handles,
        // std:json — a builder is written as its fields only where a
        // handle is: in a run's printed result, as the interpreter prints it.
        Type::JsonBuilder => rules.handles,
        // std:json — a JSON value's public form is the JSON itself, which
        // the runtime's codec reads into a value object and writes back.
        Type::JsonValue => rules.json_values,
        // NL-2c — a model's `Outputs`, before its rewrite into a record,
        // has a JSON form when each output does.
        Type::ModelOutputs(outputs) => outputs.fields.iter().all(|(_, ty)| decodable(ty, rules, seen)),
        // Native dispatch N4 — before the rewrite into its record, a
        // `Response<Body>` decodes wherever its body does.
        Type::Response(body) => decodable(body, rules, seen),
        // Before the rewrite into its sum type (see `conflict_record`), a
        // conflict has a JSON form wherever its row does.
        Type::Conflict(row, _) => decodable(row, rules, seen),
        // Before the rewrite into its record (see `text_chunk_record`), a
        // `TextChunk` has the record's JSON form: two whole numbers and
        // its text.
        Type::TextChunk => true,
        // ... and a `Refused` (see `refused_record`): four texts.
        Type::Refused => true,
        // B06 — a `Decimal`, time, currency or locale value travels as
        // its canonical text.
        Type::Int | Type::Float | Type::String | Type::Bool => true,
        // JSON `null`, which the decoder and the native builder already
        // read; a `HEAD` request's `Response<Nothing>` has this body.
        Type::Nothing => true,
        ty if crate::text_scalar::is_text_scalar(ty) => true,
        Type::Tainted(inner) | Type::Uncertain(inner) | Type::List(inner) => decodable(inner, rules, seen),
        Type::Option(inner) => is_native_option_type(ty) && decodable(inner, rules, seen),
        // A JSON object's keys are text, so decoding builds String-keyed
        // maps; a map keyed by any other type native maps hold is an array
        // of pairs, its keys built with the map's own key kind.
        Type::Map(_, value) => crate::native_string_map(ty) && decodable(value, rules, seen),
        // The program question, which refuses a `TraceId` inside; every
        // caller asks after `rewrite_types`, so a `Response` here is
        // already its record.
        Type::Result(ok, err) => {
            is_native_value_type_for(ok, NativeTypeQuestion::Program)
                && is_native_value_type_for(err, NativeTypeQuestion::Program)
                && decodable(ok, rules, seen)
                && decodable(err, rules, seen)
        }
        // The driver checks programs before `JsonError` becomes a record
        // and this backend after, so the record is excluded here too:
        // both see it as a type with no native JSON mapping.
        Type::Struct(id) if *id == corvid_types::JSON_ERROR_TYPE_ID => false,
        Type::Struct(id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id: id, .. }) => {
            let Some(decl) = types.get(id) else { return false };
            if !seen.insert(*id) {
                return true;
            }
            decl.fields
                .iter()
                .chain(decl.variants.iter().flat_map(|variant| &variant.fields))
                .all(|field| decodable(&field.ty, rules, seen))
        }
        _ => false,
    }
}

/// Lower a decode whose JSON text is `text`; `expr` is the
/// `from_json` call, typed `Result<T, JsonError>`.
pub(super) fn lower_json_decode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    expr: &IrExpr,
    text: ClValue,
    strict: bool,
) -> Result<ClValue, CodegenError> {
    let Type::Result(target, _) = &expr.ty else {
        return Err(CodegenError::cranelift(
            format!("`from_json` is typed `{}`, not a Result", runtime.type_name(&expr.ty)),
            expr.span,
        ));
    };
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if !native_public_json_type(target, &types) {
        return Err(CodegenError::not_supported(
            format!(
                "decoding JSON into `{}` - a type in it has no native form; use the interpreter tier (`corvid run --target interpreter`)",
                runtime.type_name(&target)
            ),
            expr.span,
        ));
    }
    let (plan, plan_len, table) = json_plan(module, runtime, target, expr.span)?;

    let empty = builder.ins().iconst(I64, 0);
    let result = emit_result_wrapper_value(builder, module, runtime, &expr.ty, empty, target, RESULT_TAG_OK, expr.span)?;
    let payload = builder.ins().iadd_imm(result, i64::from(RESULT_PAYLOAD_OFFSET));
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let strict = builder.ins().iconst(I64, i64::from(strict));
    let decode = module.declare_func_in_func(runtime.json_decode_typed, builder.func);
    let call = builder.ins().call(decode, &[text, plan, plan_len, table, strict, payload]);
    let tag = builder.inst_results(call)[0];
    builder.ins().store(MemFlags::trusted(), tag, result, RESULT_TAG_OFFSET);
    Ok(result)
}

/// Decode `text` (public JSON) into a value of `target` through the
/// embedded plan, trapping when it is not one: an `extern "c"` agent's
/// record argument, which has no `Result` to carry the failure back to
/// its C caller. Strict, as `from_json_strict` and as the generated C
/// header's schema says (`additionalProperties: false`): an unknown key
/// is refused rather than ignored.
pub(super) fn lower_json_decode_or_trap(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    target: &Type,
    text: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if !native_public_json_type(target, &types) {
        return Err(CodegenError::not_supported(
            format!("decoding JSON into `{}` - a type in it has no native form", runtime.type_name(&target)),
            span,
        ));
    }
    let (plan, plan_len, table) = json_plan(module, runtime, target, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let strict = builder.ins().iconst(I64, 1);
    let slot = builder.create_sized_stack_slot(clir::StackSlotData::new(clir::StackSlotKind::ExplicitSlot, 8, 3));
    let payload = builder.ins().stack_addr(I64, slot, 0);
    let decode = module.declare_func_in_func(runtime.json_decode_typed, builder.func);
    let call = builder.ins().call(decode, &[text, plan, plan_len, table, strict, payload]);
    let tag = builder.inst_results(call)[0];
    let ok = builder.ins().icmp_imm(IntCC::Equal, tag, i64::from(RESULT_TAG_OK));
    let ok_b = builder.create_block();
    let fail_b = builder.create_block();
    builder.ins().brif(ok, ok_b, &[], fail_b, &[]);
    builder.switch_to_block(fail_b);
    builder.seal_block(fail_b);
    builder.ins().trap(cranelift_codegen::ir::TrapCode::INTEGER_OVERFLOW);
    builder.switch_to_block(ok_b);
    builder.seal_block(ok_b);
    Ok(builder.ins().stack_load(I64, slot, 0))
}

/// Lower `value.to_json()`; `value` is the receiver, lowered as a slot.
/// A `JsonValue` in it is written as the JSON it holds
/// ([`native_to_json_type`]).
pub(super) fn lower_to_json(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    receiver_ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if !native_to_json_type(receiver_ty, &types) {
        return Err(CodegenError::not_supported(
            format!(
                "encoding `{}` as JSON - a type in it has no native form; use the interpreter tier (`corvid run --target interpreter`)",
                runtime.type_name(&receiver_ty)
            ),
            span,
        ));
    }
    lower_encode_by_plan(builder, module, runtime, receiver_ty, value, span)
}

/// Encode `value` of type `receiver_ty` as its public JSON, refusing a
/// type with no native form ([`native_json_encodable_type`]).
pub(super) fn lower_json_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    receiver_ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if !native_json_encodable_type(receiver_ty, &types) {
        return Err(CodegenError::not_supported(
            format!(
                "encoding `{}` as JSON - a type in it has no native form; use the interpreter tier (`corvid run --target interpreter`)",
                runtime.type_name(&receiver_ty)
            ),
            span,
        ));
    }
    lower_encode_by_plan(builder, module, runtime, receiver_ty, value, span)
}

/// Lower the printing of a run's result of type `result_ty` as the
/// interpreter prints it: [`lower_json_encode`]'s form, where a database
/// handle is written in its recorded form ([`native_printed_result_type`]).
pub(super) fn lower_printed_result_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    result_ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let types: Vec<corvid_ir::IrType> = runtime.ir_types.values().cloned().collect();
    if !native_printed_result_type(result_ty, &types) {
        return Err(CodegenError::not_supported(
            format!("printing a result of type `{}` - a type in it has no native form; use the interpreter tier (`corvid run --target interpreter`)", runtime.type_name(result_ty)),
            span,
        ));
    }
    lower_encode_by_plan(builder, module, runtime, result_ty, value, span)
}

/// Encode `value` of type `receiver_ty` through its embedded plan, once
/// the caller has judged that the type has a form to write (a runtime
/// call's arguments are judged with the call, by
/// [`native_runtime_call_types`]).
pub(super) fn lower_encode_by_plan(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    receiver_ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let slot = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };
    let (plan, plan_len, table) = json_plan(module, runtime, receiver_ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let encode = module.declare_func_in_func(runtime.json_encode_typed, builder.func);
    let call = builder.ins().call(encode, &[slot, plan, plan_len, table]);
    Ok(builder.inst_results(call)[0])
}

/// Lower one argument of a prompt as the model is shown it: the public
/// form with each grounded or uncertain value written as the value it
/// holds, by the encoder the interpreter uses.
pub(super) fn lower_shown_to_a_model_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let slot = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };
    let (plan, plan_len, table) = json_plan(module, runtime, ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let encode = module.declare_func_in_func(runtime.json_encode_shown_to_a_model, builder.func);
    let call = builder.ins().call(encode, &[slot, plan, plan_len, table]);
    Ok(builder.inst_results(call)[0])
}

/// Lower one argument of a runtime call whose tool takes a secret: its
/// recorded form (`<redacted>` at every secret position) or its revealed
/// form, as public JSON text (native dispatch N3c).
#[allow(clippy::too_many_arguments)]
pub(super) fn lower_tool_argument_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    name: ClValue,
    param_ty: &Type,
    value: ClValue,
    revealed: bool,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let slot = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };
    let (plan, plan_len, table) = json_plan(module, runtime, param_ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let form = builder.ins().iconst(I64, i64::from(revealed));
    let encode = module.declare_func_in_func(runtime.json_encode_tool_argument, builder.func);
    let call = builder.ins().call(encode, &[name, slot, plan, plan_len, table, form]);
    Ok(builder.inst_results(call)[0])
}

/// Lower a value a trace records (a run's arguments and result, an
/// `approve`'s arguments) as public JSON text: secrets redacted, and a
/// value the form cannot write recorded as `null`, never stopping the run.
pub(super) fn lower_recorded_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    call_encoder(builder, module, runtime, runtime.json_encode_recorded, ty, value, span)
}

/// Lower one value a table write stores whose type holds a `Secret`: its
/// public JSON with each secret as its text, which the runtime seals to
/// its table, column and row before anything stores or records it.
pub(super) fn lower_stored_encode(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    call_encoder(builder, module, runtime, runtime.json_encode_stored, ty, value, span)
}

/// Call `encoder(value, plan, plan_len, typeinfos)` with `ty`'s plan.
fn call_encoder(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    encoder: FuncId,
    ty: &Type,
    value: ClValue,
    span: Span,
) -> Result<ClValue, CodegenError> {
    let slot = match builder.func.dfg.value_type(value) {
        I8 => builder.ins().uextend(I64, value),
        F64 => builder.ins().bitcast(I64, MemFlags::new(), value),
        _ => value,
    };
    let (plan, plan_len, table) = json_plan(module, runtime, ty, span)?;
    let plan = module.declare_data_in_func(plan, builder.func);
    let plan = builder.ins().symbol_value(I64, plan);
    let plan_len = builder.ins().iconst(I64, plan_len);
    let table = module.declare_data_in_func(table, builder.func);
    let table = builder.ins().symbol_value(I64, table);
    let encode = module.declare_func_in_func(encoder, builder.func);
    let call = builder.ins().call(encode, &[slot, plan, plan_len, table]);
    Ok(builder.inst_results(call)[0])
}

/// The embedded plan for `target`: its data, length and typeinfo table.
pub(super) fn json_plan(
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    target: &Type,
    span: Span,
) -> Result<(cranelift_module::DataId, i64, cranelift_module::DataId), CodegenError> {
    if let Some(cached) = runtime.json_decode_plans.borrow().get(target) {
        return Ok(*cached);
    }
    let types_by_id: HashMap<DefId, &corvid_ir::IrType> = runtime.ir_types.iter().map(|(id, ty)| (*id, ty)).collect();
    let mut table = Vec::new();
    let mut shapes = BTreeMap::new();
    let mut owning_maps = Vec::new();
    // A decode failure allocates a `JsonError` record. Every program that
    // decodes mentions `JsonError` in its `Result`, so the record is
    // declared; a program that only encodes needs none.
    let error_record = Some(Shape::Record(corvid_types::JSON_ERROR_TYPE_ID))
        .filter(|_| runtime.struct_typeinfos.contains_key(&corvid_types::JSON_ERROR_TYPE_ID));
    for shape in builder_shapes(target, &types_by_id).into_iter().chain(error_record) {
        let typeinfo = match &shape {
            // A nullable-pointer option has no allocation of its own.
            Shape::Type(option @ Type::Option(_)) if !option_uses_wrapper(option) => continue,
            Shape::Type(option @ Type::Option(_)) => runtime.option_typeinfos.get(option).copied(),
            Shape::Type(Type::List(element)) => runtime.list_typeinfos.get(&**element).copied(),
            Shape::Type(result @ Type::Result(_, _)) => runtime.result_typeinfos.get(result).copied(),
            // Maps carry no per-type metadata, only whether they own
            // their values.
            Shape::Type(map @ Type::Map(_, value)) => {
                if is_refcounted_type(value) {
                    owning_maps.push(map.clone());
                }
                continue;
            }
            Shape::Type(_) => None,
            Shape::Record(id) => runtime.struct_typeinfos.get(id).copied(),
            Shape::Variant(id, index) => runtime.variant_typeinfos.get(&(*id, *index)).copied(),
        };
        let typeinfo = typeinfo.ok_or_else(|| {
            CodegenError::cranelift(
                format!(
                    "internal compiler error: no typeinfo was emitted for {shape:?}, which decoding `{}` allocates",
                    runtime.type_name(&target)
                ),
                span,
            )
        })?;
        shapes.insert(shape, table.len() as u32);
        table.push(typeinfo);
    }
    let plan = DecodePlan {
        root: target.clone(),
        types: reachable_types(target, &types_by_id).into_iter().cloned().collect(),
        shapes,
        owning_maps,
    };
    let text = plan.to_text().map_err(|reason| CodegenError::not_supported(reason, span))?;
    let error = |e: cranelift_module::ModuleError| CodegenError::cranelift(e.to_string(), span);

    let mut plan_data = DataDescription::new();
    plan_data.define(text.clone().into_bytes().into_boxed_slice());
    let plan_id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(plan_id, &plan_data).map_err(error)?;

    let mut table_data = DataDescription::new();
    table_data.set_align(8);
    table_data.define(vec![0u8; table.len() * 8].into_boxed_slice());
    for (index, typeinfo) in table.iter().enumerate() {
        let address = module.declare_data_in_data(*typeinfo, &mut table_data);
        table_data.write_data_addr((index * 8) as u32, address, 0);
    }
    let table_id = module.declare_anonymous_data(false, false).map_err(error)?;
    module.define_data(table_id, &table_data).map_err(error)?;

    let entry = (plan_id, text.len() as i64, table_id);
    runtime.json_decode_plans.borrow_mut().insert(target.clone(), entry);
    Ok(entry)
}
