use super::*;

pub(in crate::lowering) fn declare_runtime_funcs(
    module: &mut ObjectModule,
    overflow_func_id: FuncId,
) -> Result<RuntimeFuncs, CodegenError> {
    let mut retain_sig = module.make_signature();
    retain_sig.params.push(AbiParam::new(I64));
    let retain_id = module
        .declare_function(RETAIN_SYMBOL, Linkage::Import, &retain_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare retain: {e}"), Span::new(0, 0)))?;

    let mut release_sig = module.make_signature();
    release_sig.params.push(AbiParam::new(I64));
    let release_id = module
        .declare_function(RELEASE_SYMBOL, Linkage::Import, &release_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare release: {e}"), Span::new(0, 0)))?;

    let mut concat_sig = module.make_signature();
    concat_sig.params.push(AbiParam::new(I64));
    concat_sig.params.push(AbiParam::new(I64));
    concat_sig.returns.push(AbiParam::new(I64));
    let concat_id = module
        .declare_function(STRING_CONCAT_SYMBOL, Linkage::Import, &concat_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_concat: {e}"), Span::new(0, 0))
        })?;

    let mut grounded_concat_sig = concat_sig.clone();
    grounded_concat_sig.params.push(AbiParam::new(I8));
    let grounded_string_concat = module
        .declare_function("corvid_grounded_string_concat", Linkage::Import, &grounded_concat_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare grounded string concat: {e}"), Span::new(0, 0)))?;

    let mut declare = |name: &str, params: usize, returns_value: bool| {
        let mut sig = module.make_signature();
        sig.params.resize(params, AbiParam::new(I64));
        if returns_value { sig.returns.push(AbiParam::new(I64)); }
        module.declare_function(name, Linkage::Import, &sig)
            .map_err(|error| CodegenError::cranelift(format!("declare {name}: {error}"), Span::new(0, 0)))
    };
    // The handle an exported function stores for its host, for a grounded
    // record or a grounded number, from its pointer.
    let grounded_capture_pointer_handle = declare("corvid_grounded_capture_struct_handle", 1, true)?;
    let grounded_sources_begin = declare("corvid_grounded_sources_begin", 0, false)?;
    let grounded_sources_add = declare("corvid_grounded_sources_add", 1, false)?;
    let grounded_sources_derive = declare("corvid_grounded_sources_derive", 1, false)?;
    let grounded_sources_attach = declare("corvid_grounded_sources_attach", 2, true)?;
    let list_snapshot = declare("corvid_list_snapshot", 2, true)?;
    let list_concat = declare("corvid_list_concat", 3, true)?;
    let list_slice = declare("corvid_list_slice", 4, true)?;
    // start, end, typeinfo, line.
    let list_range = declare("corvid_list_range", 4, true)?;
    // `range`'s count, checked before the list is built: start, end, line.
    let range_length = declare("corvid_range_length", 3, true)?;
    // `abs` and `pow` on an Int, which can stop: the operands, then the line.
    let int_abs = declare("corvid_int_abs", 2, true)?;
    let int_pow = declare("corvid_int_pow", 3, true)?;
    let list_truncate = declare("corvid_list_truncate", 3, false)?;
    let list_reverse = declare("corvid_list_reverse", 1, false)?;
    let list_sort = declare("corvid_list_sort", 2, false)?;
    let list_new = declare("corvid_list_new", 2, true)?;
    let list_bounds_error = declare("corvid_list_bounds_error", 3, false)?;
    let list_append = declare("corvid_list_append", 2, false)?;
    let map_new = declare("corvid_ordered_map_new_keyed", 3, true)?;
    let map_set = declare("corvid_ordered_map_set", 3, false)?;
    let map_require_int = declare("corvid_ordered_map_require_int", 2, true)?;
    let map_find = declare("corvid_ordered_map_find", 2, true)?;
    let map_remove_at = declare("corvid_ordered_map_remove_at", 2, false)?;
    let map_snapshot = declare("corvid_ordered_map_snapshot", 3, true)?;
    let mut structural_sig = module.make_signature();
    structural_sig.params.resize(3, AbiParam::new(I64));
    structural_sig.returns.push(AbiParam::new(I8));
    let structural_eq = module.declare_function("corvid_structural_eq", Linkage::Import, &structural_sig)
        .map_err(|e| CodegenError::cranelift(e.to_string(), Span::new(0, 0)))?;
    // `list.contains(value)`: the element's equality layout, the list and
    // the value, as `==` compares two values.
    let list_contains = module.declare_function("corvid_list_contains", Linkage::Import, &structural_sig)
        .map_err(|e| CodegenError::cranelift(e.to_string(), Span::new(0, 0)))?;
    let mut eq_sig = module.make_signature();
    eq_sig.params.push(AbiParam::new(I64));
    eq_sig.params.push(AbiParam::new(I64));
    eq_sig.returns.push(AbiParam::new(I64));
    let eq_id = module
        .declare_function(STRING_EQ_SYMBOL, Linkage::Import, &eq_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare string_eq: {e}"), Span::new(0, 0)))?;

    let mut cmp_sig = module.make_signature();
    cmp_sig.params.push(AbiParam::new(I64));
    cmp_sig.params.push(AbiParam::new(I64));
    cmp_sig.returns.push(AbiParam::new(I64));
    let cmp_id = module
        .declare_function(STRING_CMP_SYMBOL, Linkage::Import, &cmp_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_cmp: {e}"), Span::new(0, 0))
        })?;

    let mut char_len_sig = module.make_signature();
    char_len_sig.params.push(AbiParam::new(I64));
    char_len_sig.returns.push(AbiParam::new(I64));
    let string_char_len_id = module
        .declare_function(STRING_CHAR_LEN_SYMBOL, Linkage::Import, &char_len_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_char_len: {e}"), Span::new(0, 0))
        })?;

    let text_is_blank_id = module
        .declare_function(TEXT_IS_BLANK_SYMBOL, Linkage::Import, &char_len_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare text_is_blank: {e}"), Span::new(0, 0)))?;

    let mut substring_sig = char_len_sig.clone();
    substring_sig.params.extend([AbiParam::new(I64), AbiParam::new(I64)]);
    let mut declare_string_method = |name: &str, sig: &cranelift_codegen::ir::Signature| {
        module.declare_function(name, Linkage::Import, sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    let string_to_upper = declare_string_method("corvid_string_to_upper", &char_len_sig)?;
    let string_to_lower = declare_string_method("corvid_string_to_lower", &char_len_sig)?;
    let string_substring = declare_string_method("corvid_string_substring", &substring_sig)?;
    let string_trim = declare_string_method("corvid_string_trim", &char_len_sig)?;
    let mut search_sig = concat_sig.clone();
    search_sig.returns[0] = AbiParam::new(I8);
    let string_contains = declare_string_method("corvid_string_contains", &search_sig)?;
    let string_starts_with = declare_string_method("corvid_string_starts_with", &search_sig)?;
    let string_ends_with = declare_string_method("corvid_string_ends_with", &search_sig)?;
    let string_replace = declare_string_method("corvid_string_replace", &substring_sig)?;
    let string_split = declare_string_method("corvid_string_split", &substring_sig)?;
    let list_join_strings = declare_string_method("corvid_list_join_strings", &concat_sig)?;
    let mut char_at_sig = module.make_signature();
    char_at_sig.params.push(AbiParam::new(I64));
    char_at_sig.params.push(AbiParam::new(I64));
    char_at_sig.returns.push(AbiParam::new(I64));
    let string_parse_int_id = module
        .declare_function("corvid_string_parse_int", Linkage::Import, &char_at_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare string_parse_int: {e}"), Span::new(0, 0)))?;
    let string_parse_float_id = module
        .declare_function("corvid_string_parse_float", Linkage::Import, &char_at_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare string_parse_float: {e}"), Span::new(0, 0)))?;
    // B03 text methods: encoders take the text and return a String;
    // decoders also take a Result payload slot and return its tag,
    // the `corvid_string_parse_int` shape.
    let mut regex_find_sig = module.make_signature();
    for _ in 0..5 {
        regex_find_sig.params.push(AbiParam::new(I64));
    }
    regex_find_sig.returns.push(AbiParam::new(I64));
    let mut text_methods = Vec::new();
    for kind in crate::text_methods::NATIVE_TEXT_METHODS {
        let Some((symbol, shape)) = crate::text_methods::native_text_symbol(kind) else { continue };
        use crate::text_methods::NativeTextShape;
        let sig = match shape {
            NativeTextShape::Encoder => &char_len_sig,
            NativeTextShape::Decoder => &char_at_sig,
            NativeTextShape::RegexSearch => &search_sig,
            NativeTextShape::RegexReplace | NativeTextShape::RegexSplit => &substring_sig,
            // Both take two words, then the result type's decode plan.
            NativeTextShape::RegexFind | NativeTextShape::Chunks => &regex_find_sig,
        };
        let id = module
            .declare_function(symbol, Linkage::Import, sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))?;
        text_methods.push((kind, id));
    }
    // B06 `Decimal`: one import per operation, shaped by its table entry.
    let mut decimal_operations = HashMap::new();
    for operation in crate::decimal_methods::DecimalOperation::all() {
        use crate::decimal_methods::DecimalSlot;
        let width = |slot: DecimalSlot| match slot {
            DecimalSlot::Word => I64,
            DecimalSlot::Float => F64,
        };
        let (params, returns) = operation.signature();
        let mut sig = module.make_signature();
        sig.params.extend(params.iter().map(|slot| AbiParam::new(width(*slot))));
        sig.returns.push(AbiParam::new(width(returns)));
        let symbol = operation.symbol();
        let id = module
            .declare_function(&symbol, Linkage::Import, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))?;
        decimal_operations.insert(operation, id);
    }
    // B06 time and currency types: one import per operation, every
    // parameter and the return one word.
    let mut declare_word_import = |symbol: &str, arity: usize| {
        let mut sig = module.make_signature();
        sig.params.extend((0..arity).map(|_| AbiParam::new(I64)));
        sig.returns.push(AbiParam::new(I64));
        module
            .declare_function(symbol, Linkage::Import, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))
    };
    let mut time_operations = HashMap::new();
    for operation in crate::time_methods::TimeOperation::all() {
        time_operations.insert(operation, declare_word_import(&operation.symbol(), operation.arity())?);
    }
    let mut currency_operations = HashMap::new();
    for operation in crate::currency_methods::CurrencyOperation::all() {
        currency_operations.insert(operation, declare_word_import(operation.symbol(), operation.arity())?);
    }
    // B04 `Bytes`: the same one-word shape.
    // Native local models NL-1 `Tensor`: the same one-word shape.
    let mut tensor_operations = HashMap::new();
    for operation in crate::tensor_methods::TensorOperation::all() {
        tensor_operations.insert(operation, declare_word_import(operation.symbol(), operation.arity())?);
    }
    // std:json — a `JsonValue` or `JsonBuilder` printed as a run's result
    // on its own, in the interpreter's words.
    let json_value_display = declare_word_import("corvid_json_value_display", 1)?;
    let json_builder_display = declare_word_import("corvid_json_builder_display", 1)?;
    let mut bytes_operations = HashMap::new();
    for operation in crate::bytes_methods::BytesOperation::all() {
        bytes_operations.insert(operation, declare_word_import(operation.symbol(), operation.arity())?);
    }
    // A compiled job runner's calls (native durable jobs ND-2):
    // corvid_job_select(table) -> agent index; corvid_job_argument(index,
    // plan, plan_len, typeinfos) -> value; corvid_job_succeeded(value,
    // plan, plan_len, typeinfos) -> 0.
    let job_select = declare_word_import("corvid_job_select", 1)?;
    // A built program's start: corvid_entry_check_tables(tables) ends the
    // process when its database's tables do not match the program.
    let entry_check_tables = declare_word_import("corvid_entry_check_tables", 1)?;
    // A library's: corvid_library_start_tables(tables) keeps them for the
    // check its first call makes.
    let library_start_tables = declare_word_import("corvid_library_start_tables", 1)?;
    let job_argument = declare_word_import("corvid_job_argument", 4)?;
    let job_succeeded = declare_word_import("corvid_job_succeeded", 4)?;
    // corvid_job_argument_without_form(index, type name) -> never returns.
    let job_argument_without_form = declare_word_import("corvid_job_argument_without_form", 2)?;
    // corvid_job_argument_by_written_type(index, check, check_len, plan,
    // plan_len, typeinfos) -> value bits.
    let job_argument_by_written_type = declare_word_import("corvid_job_argument_by_written_type", 6)?;
    // A streaming agent's stream (NS-6b): corvid_stream_generate(entry,
    // args, argc, counted) -> stream; corvid_stream_yield(item) -> 0.
    let stream_generate = declare_word_import("corvid_stream_generate", 4)?;
    let stream_yield = declare_word_import("corvid_stream_yield", 1)?;
    // Stream fan-out: corvid_stream_split_by(stream, field_offset,
    // key_layout, items_info, groups_info) -> list;
    // corvid_stream_merge(streams, order, sort_kind, items_info, counted)
    // -> stream; corvid_stream_sorted(stream, sort_kind, items_info,
    // counted) -> stream. Each answers null when a source failed.
    let stream_split_by = declare_word_import("corvid_stream_split_by", 5)?;
    let stream_merge = declare_word_import("corvid_stream_merge", 5)?;
    let stream_sorted = declare_word_import("corvid_stream_sorted", 4)?;
    // A built server's route runner:
    // corvid_route_select(table) -> route; corvid_route_path(plan, len,
    // typeinfos) -> value; corvid_route_query(...) -> value;
    // corvid_route_body(...) -> value;
    // corvid_route_streamed(stream, plan, len, typeinfos, counted) -> 0;
    // corvid_route_answered(value, plan, len, typeinfos, page, page_status)
    // -> 0.
    let route_select = declare_word_import("corvid_route_select", 1)?;
    let route_path = declare_word_import("corvid_route_path", 3)?;
    let route_query = declare_word_import("corvid_route_query", 3)?;
    let route_body = declare_word_import("corvid_route_body", 3)?;
    let route_streamed = declare_word_import("corvid_route_streamed", 5)?;
    // corvid_route_actor(plan, len, typeinfos) -> the verified caller.
    let route_actor = declare_word_import("corvid_route_actor", 3)?;
    // corvid_action_check_caller(caller, plan, len, typeinfos, policy) -> 0.
    let action_check_caller = declare_word_import("corvid_action_check_caller", 5)?;
    let route_answered = declare_word_import("corvid_route_answered", 6)?;
    // An action served by the route runner:
    // corvid_action_input(index, plan, len, typeinfos) -> value;
    // corvid_action_begin() -> 0;
    // corvid_action_answered(value, plan, len, typeinfos) -> 0.
    let action_input = declare_word_import("corvid_action_input", 4)?;
    let action_begin = declare_word_import("corvid_action_begin", 0)?;
    // corvid_route_hold_argument(value, plan, len, typeinfos) -> 0.
    let route_hold_argument = declare_word_import("corvid_route_hold_argument", 4)?;
    // corvid_route_join_waiting() -> 0, or answers and ends the run.
    let route_join_waiting = declare_word_import("corvid_route_join_waiting", 0)?;
    let action_answered = declare_word_import("corvid_action_answered", 4)?;
    // corvid_rule_check(value, plan, plan_len, typeinfos, field, refused)
    // -> 1 when the field's rule refuses the value, with the four texts of
    // its `Refused` written at `refused`, else 0.
    let rule_check = declare_word_import("corvid_rule_check", 6)?;
    // corvid_json_decode_typed(text, plan, plan_len, typeinfos, strict, payload) -> tag
    let mut json_decode_sig = module.make_signature();
    for _ in 0..6 {
        json_decode_sig.params.push(AbiParam::new(I64));
    }
    json_decode_sig.returns.push(AbiParam::new(I64));
    let json_decode_typed_id = module
        .declare_function("corvid_json_decode_typed", Linkage::Import, &json_decode_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_decode_typed: {e}"), Span::new(0, 0)))?;
    // corvid_runtime_call(name, args, count, plan, plan_len, typeinfos,
    // payload, revealed, reversible, place, place_len) -> tag; `revealed`
    // is null unless the tool takes a secret (native dispatch N3c);
    // `reversible` is 1 when the tool's effects can all be undone, for a
    // parallel arm's gate (NP-3b); `place` is the lines that show where the
    // call is written, or null.
    let mut runtime_call_sig = module.make_signature();
    for _ in 0..11 {
        runtime_call_sig.params.push(AbiParam::new(I64));
    }
    runtime_call_sig.returns.push(AbiParam::new(I64));
    let runtime_call_id = module
        .declare_function("corvid_runtime_call", Linkage::Import, &runtime_call_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare runtime_call: {e}"), Span::new(0, 0)))?;
    // corvid_db_call(name, args, count, plan, plan_len, typeinfos, payload,
    // handle, reversible, place, place_len) -> tag: a `std:db` call, with
    // `corvid_runtime_call`'s contract and the handle object passed apart
    // (null for `db_open`), never as JSON.
    let db_call_id = module
        .declare_function("corvid_db_call", Linkage::Import, &runtime_call_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare db_call: {e}"), Span::new(0, 0)))?;
    // corvid_json_builder_call: std:json's builder calls, with the same
    // contract and the builder object passed apart (null for
    // `json_object_new`), never as JSON.
    let json_builder_call_id = module
        .declare_function("corvid_json_builder_call", Linkage::Import, &runtime_call_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_builder_call: {e}"), Span::new(0, 0)))?;
    // corvid_table_get(table, args, arg_count, plan, plan_len, typeinfos,
    // payload) -> tag: one row read by its key, decoded by the runtime.
    let mut table_get_sig = module.make_signature();
    for _ in 0..7 {
        table_get_sig.params.push(AbiParam::new(I64));
    }
    table_get_sig.returns.push(AbiParam::new(I64));
    // The four writes take the same arguments, the row or its values.
    let declare_table_op = |module: &mut ObjectModule, name: &str| {
        module
            .declare_function(name, Linkage::Import, &table_get_sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    let table_get_id = declare_table_op(module, "corvid_table_get")?;
    let table_insert_id = declare_table_op(module, "corvid_table_insert")?;
    let table_add_id = declare_table_op(module, "corvid_table_add")?;
    let table_save_id = declare_table_op(module, "corvid_table_save")?;
    let table_delete_id = declare_table_op(module, "corvid_table_delete")?;
    // corvid_table_query(table, query, args, arg_count, plan, plan_len,
    // typeinfos, payload) -> tag: a query's rows, its condition the
    // `DeclaredQuery` text the compiler wrote.
    let mut table_query_sig = module.make_signature();
    for _ in 0..8 {
        table_query_sig.params.push(AbiParam::new(I64));
    }
    table_query_sig.returns.push(AbiParam::new(I64));
    let table_query_id = module
        .declare_function("corvid_table_query", Linkage::Import, &table_query_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_table_query: {e}"), Span::new(0, 0)))?;
    // corvid_atomic_begin(database), corvid_atomic_commit() and
    // corvid_atomic_rollback(): an `atomic:` block's transaction.
    let mut table_begin_sig = module.make_signature();
    table_begin_sig.params.push(AbiParam::new(I64));
    let table_begin_id = module
        .declare_function("corvid_atomic_begin", Linkage::Import, &table_begin_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_atomic_begin: {e}"), Span::new(0, 0)))?;
    let table_end_sig = module.make_signature();
    let table_commit_id = module
        .declare_function("corvid_atomic_commit", Linkage::Import, &table_end_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_atomic_commit: {e}"), Span::new(0, 0)))?;
    let table_rollback_id = module
        .declare_function("corvid_atomic_rollback", Linkage::Import, &table_end_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_atomic_rollback: {e}"), Span::new(0, 0)))?;
    // corvid_json_encode_tool_argument(name, value, plan, plan_len,
    // typeinfos, revealed) -> String (native dispatch N3c).
    let mut tool_argument_sig = module.make_signature();
    for _ in 0..6 {
        tool_argument_sig.params.push(AbiParam::new(I64));
    }
    tool_argument_sig.returns.push(AbiParam::new(I64));
    let json_encode_tool_argument = module
        .declare_function("corvid_json_encode_tool_argument", Linkage::Import, &tool_argument_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_encode_tool_argument: {e}"), Span::new(0, 0)))?;
    // corvid_json_encode_recorded(value, plan, plan_len, typeinfos) ->
    // String: a value a trace records, secrets redacted, never failing.
    let mut recorded_sig = module.make_signature();
    for _ in 0..4 {
        recorded_sig.params.push(AbiParam::new(I64));
    }
    recorded_sig.returns.push(AbiParam::new(I64));
    let json_encode_recorded = module
        .declare_function("corvid_json_encode_recorded", Linkage::Import, &recorded_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_encode_recorded: {e}"), Span::new(0, 0)))?;
    // corvid_json_encode_stored(value, plan, plan_len, typeinfos) ->
    // String: a value a table write stores, each secret as its text for
    // the runtime to seal.
    let json_encode_stored = module
        .declare_function("corvid_json_encode_stored", Linkage::Import, &recorded_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_encode_stored: {e}"), Span::new(0, 0)))?;
    // corvid_json_encode_typed(value, plan, plan_len, typeinfos) -> String
    let mut json_encode_sig = module.make_signature();
    for _ in 0..4 {
        json_encode_sig.params.push(AbiParam::new(I64));
    }
    json_encode_sig.returns.push(AbiParam::new(I64));
    let json_encode_typed_id = module
        .declare_function("corvid_json_encode_typed", Linkage::Import, &json_encode_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_encode_typed: {e}"), Span::new(0, 0)))?;
    // corvid_json_encode_shown_to_a_model: the same shape, for a prompt's
    // arguments.
    let json_encode_shown_to_a_model = module
        .declare_function("corvid_json_encode_shown_to_a_model", Linkage::Import, &json_encode_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_encode_shown_to_a_model: {e}"), Span::new(0, 0)))?;
    let string_char_at_id = module
        .declare_function(STRING_CHAR_AT_SYMBOL, Linkage::Import, &char_at_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_char_at: {e}"), Span::new(0, 0))
        })?;

    // corvid_alloc_typed(size: i64, typeinfo: i64) -> i64
    let mut alloc_typed_sig = module.make_signature();
    alloc_typed_sig.params.push(AbiParam::new(I64));
    alloc_typed_sig.params.push(AbiParam::new(I64));
    alloc_typed_sig.returns.push(AbiParam::new(I64));
    let alloc_typed_id = module
        .declare_function(ALLOC_TYPED_SYMBOL, Linkage::Import, &alloc_typed_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare alloc_typed: {e}"), Span::new(0, 0))
        })?;

    // corvid_destroy_list(payload) -> void — installed in every
    // refcounted-element list's typeinfo, referenced from the data
    // emission via write_function_addr.
    let mut list_destroy_sig = module.make_signature();
    list_destroy_sig.params.push(AbiParam::new(I64));
    let list_destroy_id = module
        .declare_function(LIST_DESTROY_SYMBOL, Linkage::Import, &list_destroy_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare list destroy: {e}"), Span::new(0, 0))
        })?;

    // corvid_trace_list(payload, marker, ctx) -> void — installed in
    // every list's typeinfo (primitive-element included; the fn
    // no-ops when elem_typeinfo is NULL).
    let mut list_trace_sig = module.make_signature();
    list_trace_sig.params.push(AbiParam::new(I64));
    list_trace_sig.params.push(AbiParam::new(I64));
    list_trace_sig.params.push(AbiParam::new(I64));
    let list_trace_id = module
        .declare_function(LIST_TRACE_SYMBOL, Linkage::Import, &list_trace_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare list trace: {e}"), Span::new(0, 0))
        })?;

    let mut weak_unary_sig = module.make_signature();
    weak_unary_sig.params.push(AbiParam::new(I64));
    weak_unary_sig.returns.push(AbiParam::new(I64));
    let weak_new_id = module
        .declare_function(WEAK_NEW_SYMBOL, Linkage::Import, &weak_unary_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare weak_new: {e}"), Span::new(0, 0)))?;
    let weak_upgrade_id = module
        .declare_function(WEAK_UPGRADE_SYMBOL, Linkage::Import, &weak_unary_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare weak_upgrade: {e}"), Span::new(0, 0))
        })?;

    let mut weak_clear_sig = module.make_signature();
    weak_clear_sig.params.push(AbiParam::new(I64));
    let weak_clear_self_id = module
        .declare_function(WEAK_CLEAR_SELF_SYMBOL, Linkage::Import, &weak_clear_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare weak_clear_self: {e}"), Span::new(0, 0))
        })?;

    // corvid_typeinfo_String — runtime-provided data symbol. Declared
    // here so codegen can reference it from static string literal
    // descriptors and from List<String>'s elem_typeinfo slot.
    let string_typeinfo_id = module
        .declare_data(STRING_TYPEINFO_SYMBOL, Linkage::Import, false, false)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare String typeinfo: {e}"), Span::new(0, 0))
        })?;
    // Native dispatch N3 — the runtime's `Secret` object, for a list or
    // record slot that holds one.
    let secret_typeinfo = module
        .declare_data("corvid_typeinfo_Secret", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare Secret typeinfo: {e}"), Span::new(0, 0)))?;
    // The runtime's grounded number, for a list or record slot that
    // holds one (grounded methods GM-4c-1).
    let grounded_number_typeinfo = module
        .declare_data("corvid_typeinfo_GroundedNumber", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare GroundedNumber typeinfo: {e}"), Span::new(0, 0)))?;
    let rules = declare_rule_funcs(module)?;
    let outage_flag = module
        .declare_data("corvid_outage_flag", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare outage flag: {e}"), Span::new(0, 0)))?;
    let runtime_may_hold = module
        .declare_data("corvid_runtime_may_hold", Linkage::Import, true, false)
        .map_err(|e| CodegenError::cranelift(format!("declare may-hold flag: {e}"), Span::new(0, 0)))?;
    // Native local models NL-1 — the runtime's `Tensor` object.
    let tensor_typeinfo = module
        .declare_data("corvid_typeinfo_Tensor", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare Tensor typeinfo: {e}"), Span::new(0, 0)))?;
    // std:db in a built program — the runtime's `DbHandle` object.
    let db_handle_typeinfo = module
        .declare_data("corvid_typeinfo_DbHandle", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare DbHandle typeinfo: {e}"), Span::new(0, 0)))?;
    // std:json in a built program — the runtime's `JsonValue` object.
    let json_value_typeinfo = module
        .declare_data("corvid_typeinfo_JsonValue", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare JsonValue typeinfo: {e}"), Span::new(0, 0)))?;
    // std:json in a built program — the runtime's `JsonBuilder` object.
    let json_builder_typeinfo = module
        .declare_data("corvid_typeinfo_JsonBuilder", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare JsonBuilder typeinfo: {e}"), Span::new(0, 0)))?;
    // Native streamed prompts NS-2 — the runtime's `Stream` object.
    let stream_typeinfo = module
        .declare_data("corvid_typeinfo_Stream", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare Stream typeinfo: {e}"), Span::new(0, 0)))?;
    let map_typeinfo = module
        .declare_data("corvid_typeinfo_OrderedMap", Linkage::Import, false, false)
        .map_err(|e| CodegenError::cranelift(format!("declare Map typeinfo: {e}"), Span::new(0, 0)))?;
    let weak_box_typeinfo_id = module
        .declare_data(WEAK_BOX_TYPEINFO_SYMBOL, Linkage::Import, false, false)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare WeakBox typeinfo: {e}"), Span::new(0, 0))
        })?;

    // ---- native entry helpers ----
    let void_void_sig = module.make_signature();
    let entry_init_id = module
        .declare_function(ENTRY_INIT_SYMBOL, Linkage::Import, &void_void_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare corvid_init: {e}"), Span::new(0, 0))
        })?;

    // The command line's arguments, read as the interpreter reads them:
    // corvid_entry_argument_count(table, given) and
    // corvid_entry_argument(table, index, raw, plan, plan_len, typeinfos).
    let mut argument_count_sig = module.make_signature();
    argument_count_sig.params.push(AbiParam::new(I64));
    argument_count_sig.params.push(AbiParam::new(I64));
    let entry_argument_count_id = module
        .declare_function("corvid_entry_argument_count", Linkage::Import, &argument_count_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare entry_argument_count: {e}"), Span::new(0, 0)))?;
    let mut argument_sig = module.make_signature();
    for _ in 0..6 {
        argument_sig.params.push(AbiParam::new(I64));
    }
    argument_sig.returns.push(AbiParam::new(I64));
    let entry_argument_id = module
        .declare_function("corvid_entry_argument", Linkage::Import, &argument_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare entry_argument: {e}"), Span::new(0, 0)))?;

    let mut grounded_value_confidence_sig = module.make_signature();
    grounded_value_confidence_sig.params.push(AbiParam::new(I64));
    grounded_value_confidence_sig.returns.push(AbiParam::new(F64));
    let grounded_value_confidence = module
        .declare_function("corvid_grounded_value_confidence", Linkage::Import, &grounded_value_confidence_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare grounded_value_confidence: {e}"), Span::new(0, 0)))?;

    // corvid_string_from_cstr(cstr_ptr) -> descriptor
    let mut from_cstr_sig = module.make_signature();
    from_cstr_sig.params.push(AbiParam::new(I64));
    from_cstr_sig.returns.push(AbiParam::new(I64));
    let from_cstr_id = module
        .declare_function(STRING_FROM_CSTR_SYMBOL, Linkage::Import, &from_cstr_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_from_cstr: {e}"), Span::new(0, 0))
        })?;

    // print helpers
    let mut print_i64_sig = module.make_signature();
    print_i64_sig.params.push(AbiParam::new(I64));
    let print_i64_id = module
        .declare_function(PRINT_I64_SYMBOL, Linkage::Import, &print_i64_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare print_i64: {e}"), Span::new(0, 0)))?;

    let mut print_bool_sig = module.make_signature();
    print_bool_sig.params.push(AbiParam::new(I64));
    let print_bool_id = module
        .declare_function(PRINT_BOOL_SYMBOL, Linkage::Import, &print_bool_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare print_bool: {e}"), Span::new(0, 0))
        })?;

    let mut print_f64_sig = module.make_signature();
    print_f64_sig.params.push(AbiParam::new(F64));
    let print_f64_id = module
        .declare_function(PRINT_F64_SYMBOL, Linkage::Import, &print_f64_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare print_f64: {e}"), Span::new(0, 0)))?;

    let mut print_string_sig = module.make_signature();
    print_string_sig.params.push(AbiParam::new(I64));
    let print_string_id = module
        .declare_function(PRINT_STRING_SYMBOL, Linkage::Import, &print_string_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare print_string: {e}"), Span::new(0, 0))
        })?;
    let mut bench_enabled_sig = module.make_signature();
    bench_enabled_sig.returns.push(AbiParam::new(I64));
    let bench_server_enabled_id = module
        .declare_function(
            BENCH_SERVER_ENABLED_SYMBOL,
            Linkage::Import,
            &bench_enabled_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare bench_server_enabled: {e}"),
                Span::new(0, 0),
            )
        })?;

    let mut bench_next_sig = module.make_signature();
    bench_next_sig.returns.push(AbiParam::new(I64));
    let bench_next_trial_id = module
        .declare_function(BENCH_NEXT_TRIAL_SYMBOL, Linkage::Import, &bench_next_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare bench_next_trial: {e}"), Span::new(0, 0))
        })?;

    let mut bench_finish_sig = module.make_signature();
    bench_finish_sig.params.push(AbiParam::new(I64));
    let bench_finish_trial_id = module
        .declare_function(
            BENCH_FINISH_TRIAL_SYMBOL,
            Linkage::Import,
            &bench_finish_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare bench_finish_trial: {e}"), Span::new(0, 0))
        })?;

    let mut runtime_init_sig = module.make_signature();
    runtime_init_sig.returns.push(AbiParam::new(I32));
    let runtime_init_id = module
        .declare_function(RUNTIME_INIT_SYMBOL, Linkage::Import, &runtime_init_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare runtime_init: {e}"), Span::new(0, 0))
        })?;

    let mut register_connectors_sig = module.make_signature();
    register_connectors_sig.params.push(AbiParam::new(I64));
    let register_connectors_id = module
        .declare_function("corvid_register_connectors", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_connectors: {e}"), Span::new(0, 0)))?;
    let agent_enter_id = module
        .declare_function("corvid_agent_enter", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare agent_enter: {e}"), Span::new(0, 0)))?;
    let agent_leave_id = module
        .declare_function("corvid_agent_leave", Linkage::Import, &module.make_signature())
        .map_err(|e| CodegenError::cranelift(format!("declare agent_leave: {e}"), Span::new(0, 0)))?;
    // A row `show_each` draws (`shown_rows`): opened with its place, the
    // list's length and the calc's name, closed as its function returns.
    let mut row_scope_begin_sig = module.make_signature();
    for _ in 0..3 {
        row_scope_begin_sig.params.push(AbiParam::new(I64));
    }
    let row_scope_begin_id = module
        .declare_function("corvid_row_scope_begin", Linkage::Import, &row_scope_begin_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare row_scope_begin: {e}"), Span::new(0, 0)))?;
    let row_scope_end_id = module
        .declare_function("corvid_row_scope_end", Linkage::Import, &module.make_signature())
        .map_err(|e| CodegenError::cranelift(format!("declare row_scope_end: {e}"), Span::new(0, 0)))?;
    let declared_risk_enter_id = module
        .declare_function("corvid_declared_risk_enter", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare declared_risk_enter: {e}"), Span::new(0, 0)))?;
    let declared_risk_leave_id = module
        .declare_function("corvid_declared_risk_leave", Linkage::Import, &module.make_signature())
        .map_err(|e| CodegenError::cranelift(format!("declare declared_risk_leave: {e}"), Span::new(0, 0)))?;
    let register_tables_id = module
        .declare_function("corvid_register_tables", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_tables: {e}"), Span::new(0, 0)))?;
    // corvid_register_python_calls(specs, program, check_at_start)
    let mut register_python_calls_sig = module.make_signature();
    for _ in 0..3 {
        register_python_calls_sig.params.push(AbiParam::new(I64));
    }
    let register_python_calls_id = module
        .declare_function("corvid_register_python_calls", Linkage::Import, &register_python_calls_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_python_calls: {e}"), Span::new(0, 0)))?;
    let register_models_id = module
        .declare_function("corvid_register_models", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_models: {e}"), Span::new(0, 0)))?;
    let register_traces_id = module
        .declare_function("corvid_register_traces", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_traces: {e}"), Span::new(0, 0)))?;
    let register_local_models_id = module
        .declare_function("corvid_register_local_models", Linkage::Import, &register_connectors_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare register_local_models: {e}"), Span::new(0, 0)))?;
    // corvid_model_call(alias, declared_in, inputs, count) -> tensor (NL-2b)
    let mut model_call_sig = module.make_signature();
    for _ in 0..4 {
        model_call_sig.params.push(AbiParam::new(I64));
    }
    model_call_sig.returns.push(AbiParam::new(I64));
    let model_call_id = module
        .declare_function("corvid_model_call", Linkage::Import, &model_call_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare model_call: {e}"), Span::new(0, 0)))?;
    // corvid_embed(model, text) -> tensor (NL-3b)
    let mut embed_sig = module.make_signature();
    embed_sig.params.push(AbiParam::new(I64));
    embed_sig.params.push(AbiParam::new(I64));
    embed_sig.returns.push(AbiParam::new(I64));
    let embed_id = module
        .declare_function("corvid_embed", Linkage::Import, &embed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare embed: {e}"), Span::new(0, 0)))?;
    // corvid_speak(model, text) and corvid_draw(model, prompt) -> Bytes (NL-3c)
    let speak_id = module
        .declare_function("corvid_speak", Linkage::Import, &embed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare speak: {e}"), Span::new(0, 0)))?;
    let draw_id = module
        .declare_function("corvid_draw", Linkage::Import, &embed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare draw: {e}"), Span::new(0, 0)))?;
    // corvid_tokenizer_{encode,decode,count}(alias, declared_in, input) (NL-3a)
    let mut tokenizer_sig = module.make_signature();
    for _ in 0..3 {
        tokenizer_sig.params.push(AbiParam::new(I64));
    }
    tokenizer_sig.returns.push(AbiParam::new(I64));
    let mut declare_tokenizer = |symbol: &str| {
        module
            .declare_function(symbol, Linkage::Import, &tokenizer_sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))
    };
    let tokenizer_calls = [
        declare_tokenizer("corvid_tokenizer_encode")?,
        declare_tokenizer("corvid_tokenizer_decode")?,
        declare_tokenizer("corvid_tokenizer_count")?,
    ];
    // corvid_model_call_record(alias, declared_in, inputs, count, plan,
    // plan_len, typeinfos) -> record (NL-2c)
    let mut model_call_record_sig = module.make_signature();
    for _ in 0..7 {
        model_call_record_sig.params.push(AbiParam::new(I64));
    }
    model_call_record_sig.returns.push(AbiParam::new(I64));
    let model_call_record_id = module
        .declare_function("corvid_model_call_record", Linkage::Import, &model_call_record_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare model_call_record: {e}"), Span::new(0, 0)))?;

    // `int.to_string()`, `float.to_string()`, `bool.to_string()`, in the
    // interpreter's text.
    let mut int_text_sig = module.make_signature();
    int_text_sig.params.push(AbiParam::new(I64));
    int_text_sig.returns.push(AbiParam::new(I64));
    let int_to_string = module
        .declare_function("corvid_int_to_string", Linkage::Import, &int_text_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare int_to_string: {e}"), Span::new(0, 0)))?;
    let bool_to_string = module
        .declare_function("corvid_bool_to_string", Linkage::Import, &int_text_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare bool_to_string: {e}"), Span::new(0, 0)))?;
    let mut float_text_sig = module.make_signature();
    float_text_sig.params.push(AbiParam::new(F64));
    float_text_sig.returns.push(AbiParam::new(I64));
    let float_to_string = module
        .declare_function("corvid_float_to_string", Linkage::Import, &float_text_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare float_to_string: {e}"), Span::new(0, 0)))?;

    // `min`, `max` and `pow` on a `Float`, two Floats in and one out.
    let mut float_pair_sig = module.make_signature();
    float_pair_sig.params.push(AbiParam::new(F64));
    float_pair_sig.params.push(AbiParam::new(F64));
    float_pair_sig.returns.push(AbiParam::new(F64));
    let mut float_pair = |name: &str| {
        module
            .declare_function(name, Linkage::Import, &float_pair_sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    let float_min = float_pair("corvid_float_min")?;
    let float_max = float_pair("corvid_float_max")?;
    let float_rem = float_pair("corvid_float_rem")?;
    // `sqrt`, which can stop: the number, then the line.
    let mut sqrt_sig = module.make_signature();
    sqrt_sig.params.push(AbiParam::new(F64));
    sqrt_sig.params.push(AbiParam::new(I64));
    sqrt_sig.returns.push(AbiParam::new(F64));
    let float_sqrt = module
        .declare_function("corvid_float_sqrt", Linkage::Import, &sqrt_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_float_sqrt: {e}"), Span::new(0, 0)))?;
    // `pow` on a `Float`, which can stop: the base, the exponent, the line.
    let mut pow_sig = module.make_signature();
    pow_sig.params.push(AbiParam::new(F64));
    pow_sig.params.push(AbiParam::new(F64));
    pow_sig.params.push(AbiParam::new(I64));
    pow_sig.returns.push(AbiParam::new(F64));
    let float_pow = module
        .declare_function("corvid_float_pow", Linkage::Import, &pow_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_float_pow: {e}"), Span::new(0, 0)))?;
    // A `Float` operation whose answer is not a finite number: the
    // operator's number, the two operands, the line, and whether a library
    // holds the failure.
    let mut float_failed_sig = module.make_signature();
    float_failed_sig.params.push(AbiParam::new(I64));
    float_failed_sig.params.push(AbiParam::new(F64));
    float_failed_sig.params.push(AbiParam::new(F64));
    float_failed_sig.params.push(AbiParam::new(I64));
    float_failed_sig.params.push(AbiParam::new(I64));
    let float_arith_failed = module
        .declare_function("corvid_float_arith_failed", Linkage::Import, &float_failed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_float_arith_failed: {e}"), Span::new(0, 0)))?;
    // A `Float` a method cannot make an `Int`: the method, the value, the
    // line, and whether a library holds it.
    let mut float_to_int_sig = module.make_signature();
    float_to_int_sig.params.push(AbiParam::new(I64));
    float_to_int_sig.params.push(AbiParam::new(F64));
    float_to_int_sig.params.push(AbiParam::new(I64));
    float_to_int_sig.params.push(AbiParam::new(I64));
    let float_to_int_failed = module
        .declare_function("corvid_float_to_int_failed", Linkage::Import, &float_to_int_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_float_to_int_failed: {e}"), Span::new(0, 0)))?;
    // A tree of `Float` arithmetic whose one test failed: the tree as a
    // program, its leaves, how many there are, and each operation's place.
    let mut float_tree_sig = module.make_signature();
    float_tree_sig.params.push(AbiParam::new(I64));
    float_tree_sig.params.push(AbiParam::new(I64));
    float_tree_sig.params.push(AbiParam::new(I64));
    float_tree_sig.params.push(AbiParam::new(I64));
    let float_tree_failed = module
        .declare_function("corvid_float_tree_failed", Linkage::Import, &float_tree_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_float_tree_failed: {e}"), Span::new(0, 0)))?;

    // Native dispatch N4 — `response.header(name)` as an Option<String>.
    let mut upload_text_sig = module.make_signature();
    upload_text_sig.params.push(AbiParam::new(I64));
    upload_text_sig.returns.push(AbiParam::new(I64));
    let upload_text = module
        .declare_function("corvid_upload_text", Linkage::Import, &upload_text_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare upload_text: {e}"), Span::new(0, 0)))?;
    let upload_bytes = module
        .declare_function("corvid_upload_bytes", Linkage::Import, &upload_text_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare upload_bytes: {e}"), Span::new(0, 0)))?;
    let mut response_header_sig = module.make_signature();
    response_header_sig.params.push(AbiParam::new(I64));
    response_header_sig.params.push(AbiParam::new(I64));
    response_header_sig.returns.push(AbiParam::new(I64));
    let response_header = module
        .declare_function("corvid_response_header", Linkage::Import, &response_header_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare response_header: {e}"), Span::new(0, 0)))?;

    // Native dispatch N3 — `a == b` on two secrets, in constant time.
    let mut secret_eq_sig = module.make_signature();
    secret_eq_sig.params.push(AbiParam::new(I64));
    secret_eq_sig.params.push(AbiParam::new(I64));
    secret_eq_sig.returns.push(AbiParam::new(I64));
    let secret_eq = module
        .declare_function("corvid_secret_eq", Linkage::Import, &secret_eq_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare secret_eq: {e}"), Span::new(0, 0)))?;
    // `a == b` on two database handles: whether they hold one connection.
    let db_handle_eq = module
        .declare_function("corvid_db_handle_eq", Linkage::Import, &secret_eq_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare db_handle_eq: {e}"), Span::new(0, 0)))?;
    // `a == b` on two JSON values: whether their JSON is equal.
    let json_value_eq = module
        .declare_function("corvid_json_value_eq", Linkage::Import, &secret_eq_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_value_eq: {e}"), Span::new(0, 0)))?;
    // `a == b` on two JSON builders: whether they are one builder.
    let json_builder_eq = module
        .declare_function("corvid_json_builder_eq", Linkage::Import, &secret_eq_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare json_builder_eq: {e}"), Span::new(0, 0)))?;

    let runtime_shutdown_sig = module.make_signature();
    let runtime_shutdown_id = module
        .declare_function(
            RUNTIME_SHUTDOWN_SYMBOL,
            Linkage::Import,
            &runtime_shutdown_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare runtime_shutdown: {e}"), Span::new(0, 0))
        })?;

    // `corvid_runtime_embed_init_default() -> i32`: 1 when the library's
    // configuration is refused (LF-2b, LF-2c).
    let mut embed_init_sig = module.make_signature();
    embed_init_sig.returns.push(AbiParam::new(clir::types::I32));
    let embed_init_id = module
        .declare_function(RUNTIME_EMBED_INIT_SYMBOL, Linkage::Import, &embed_init_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare runtime_embed_init: {e}"), Span::new(0, 0))
        })?;

    // `corvid_library_float_argument_refused(value, slot)`: a host passed
    // an exported function a `Float` that is not a finite number.
    let mut float_argument_sig = module.make_signature();
    float_argument_sig.params.push(AbiParam::new(F64));
    float_argument_sig.params.push(AbiParam::new(I64));
    let library_float_argument_refused = module
        .declare_function("corvid_library_float_argument_refused", Linkage::Import, &float_argument_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_float_argument_refused: {e}"), Span::new(0, 0)))?;

    let library_lock_sig = module.make_signature();
    let library_enter_id = module
        .declare_function(LIBRARY_ENTER_SYMBOL, Linkage::Import, &library_lock_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_enter: {e}"), Span::new(0, 0)))?;
    let library_leave_id = module
        .declare_function(LIBRARY_LEAVE_SYMBOL, Linkage::Import, &library_lock_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_leave: {e}"), Span::new(0, 0)))?;

    let mut library_failed_sig = module.make_signature();
    library_failed_sig.returns.push(AbiParam::new(I64));
    let library_failed_id = module
        .declare_function(LIBRARY_FAILED_SYMBOL, Linkage::Import, &library_failed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_failed: {e}"), Span::new(0, 0)))?;

    let mut library_arithmetic_failed_sig = module.make_signature();
    library_arithmetic_failed_sig.params.push(AbiParam::new(I64));
    library_arithmetic_failed_sig.params.push(AbiParam::new(I64));
    let library_arithmetic_failed_id = module
        .declare_function(LIBRARY_ARITHMETIC_FAILED_SYMBOL, Linkage::Import, &library_arithmetic_failed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_arithmetic_failed: {e}"), Span::new(0, 0)))?;

    let mut library_index_failed_sig = module.make_signature();
    library_index_failed_sig.params.push(AbiParam::new(I64));
    library_index_failed_sig.params.push(AbiParam::new(I64));
    let library_index_failed_id = module
        .declare_function(LIBRARY_INDEX_FAILED_SYMBOL, Linkage::Import, &library_index_failed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare library_index_failed: {e}"), Span::new(0, 0)))?;

    let mut string_into_cstr_sig = module.make_signature();
    string_into_cstr_sig.params.push(AbiParam::new(I64));
    string_into_cstr_sig.returns.push(AbiParam::new(I64));
    let string_into_cstr_id = module
        .declare_function(
            STRING_INTO_CSTR_SYMBOL,
            Linkage::Import,
            &string_into_cstr_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_into_cstr: {e}"), Span::new(0, 0))
        })?;

    // The run-time `@budget` stop: the binary's switch, and the scope around
    // a call to a budgeted agent (native parallel arms NP-4a).
    let budget_stops_id = module
        .declare_function("corvid_budget_stops", Linkage::Import, &module.make_signature())
        .map_err(|e| CodegenError::cranelift(format!("declare budget_stops: {e}"), Span::new(0, 0)))?;
    // The bound is the compiled amount's exact decimal text, a string
    // literal, never a float (exact money XM-2).
    let mut budget_scope_begin_sig = module.make_signature();
    budget_scope_begin_sig.params.push(AbiParam::new(I64));
    let budget_scope_begin_id = module
        .declare_function("corvid_budget_scope_begin_text", Linkage::Import, &budget_scope_begin_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare budget_scope_begin: {e}"), Span::new(0, 0)))?;
    let budget_scope_end_id = module
        .declare_function("corvid_budget_scope_end", Linkage::Import, &module.make_signature())
        .map_err(|e| CodegenError::cranelift(format!("declare budget_scope_end: {e}"), Span::new(0, 0)))?;
    let mut begin_direct_observation_sig = module.make_signature();
    begin_direct_observation_sig.params.push(AbiParam::new(F64));
    let begin_direct_observation_id = module
        .declare_function(
            BEGIN_DIRECT_OBSERVATION_SYMBOL,
            Linkage::Import,
            &begin_direct_observation_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare begin_direct_observation: {e}"),
                Span::new(0, 0),
            )
        })?;

    let mut begin_direct_observation_budgeted_sig = module.make_signature();
    begin_direct_observation_budgeted_sig.params.push(AbiParam::new(I64));
    let begin_direct_observation_budgeted_id = module
        .declare_function("corvid_begin_direct_observation_text", Linkage::Import, &begin_direct_observation_budgeted_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare begin_direct_observation_text: {e}"), Span::new(0, 0)))?;

    let mut finish_direct_observation_sig = module.make_signature();
    finish_direct_observation_sig
        .params
        .push(AbiParam::new(I64));
    let finish_direct_observation_id = module
        .declare_function(
            FINISH_DIRECT_OBSERVATION_SYMBOL,
            Linkage::Import,
            &finish_direct_observation_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare finish_direct_observation: {e}"),
                Span::new(0, 0),
            )
        })?;

    let mut grounded_capture_string_sig = module.make_signature();
    grounded_capture_string_sig.params.push(AbiParam::new(I64));
    grounded_capture_string_sig.returns.push(AbiParam::new(I64));
    let grounded_capture_string_handle_id = module
        .declare_function(
            GROUNDED_CAPTURE_STRING_HANDLE_SYMBOL,
            Linkage::Import,
            &grounded_capture_string_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare grounded_capture_string_handle: {e}"),
                Span::new(0, 0),
            )
        })?;

    // Each answers a pointer: the string or record given, or a new
    // grounded number holding the number given (grounded methods GM-4a).
    let make_grounded_attest_sig =
        |module: &mut ObjectModule, value_ty: cranelift_codegen::ir::Type| {
            let mut sig = module.make_signature();
            sig.params.push(AbiParam::new(value_ty));
            sig.params.push(AbiParam::new(I64));
            sig.params.push(AbiParam::new(F64));
            sig.returns.push(AbiParam::new(I64));
            sig
        };
    let grounded_attest_int_sig = make_grounded_attest_sig(module, I64);
    let grounded_attest_int_id = module
        .declare_function(
            GROUNDED_ATTEST_INT_SYMBOL,
            Linkage::Import,
            &grounded_attest_int_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare grounded_attest_int: {e}"), Span::new(0, 0))
        })?;
    let grounded_attest_bool_sig = make_grounded_attest_sig(module, I8);
    let grounded_attest_bool_id = module
        .declare_function(
            GROUNDED_ATTEST_BOOL_SYMBOL,
            Linkage::Import,
            &grounded_attest_bool_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare grounded_attest_bool: {e}"),
                Span::new(0, 0),
            )
        })?;
    let grounded_attest_float_sig = make_grounded_attest_sig(module, F64);
    let grounded_attest_float_id = module
        .declare_function(
            GROUNDED_ATTEST_FLOAT_SYMBOL,
            Linkage::Import,
            &grounded_attest_float_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare grounded_attest_float: {e}"),
                Span::new(0, 0),
            )
        })?;
    let grounded_attest_string_sig = make_grounded_attest_sig(module, I64);
    let grounded_attest_string_id = module
        .declare_function(
            GROUNDED_ATTEST_STRING_SYMBOL,
            Linkage::Import,
            &grounded_attest_string_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare grounded_attest_string: {e}"),
                Span::new(0, 0),
            )
        })?;

    // `corvid_grounded_attest_struct(value: i64, source: CorvidString,
    // confidence: f64) -> i64` — same shape as the string variant.
    let grounded_attest_struct_sig = make_grounded_attest_sig(module, I64);
    let grounded_attest_struct_id = module
        .declare_function(
            GROUNDED_ATTEST_STRUCT_SYMBOL,
            Linkage::Import,
            &grounded_attest_struct_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare grounded_attest_struct: {e}"),
                Span::new(0, 0),
            )
        })?;

    let mut sleep_ms_sig = module.make_signature();
    sleep_ms_sig.params.push(AbiParam::new(I64));
    let sleep_ms_id = module
        .declare_function(SLEEP_MS_SYMBOL, Linkage::Import, &sleep_ms_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare sleep_ms: {e}"), Span::new(0, 0)))?;

    // Stringification helpers. Each takes a typed scalar
    // and returns a Corvid String descriptor pointer (i64).
    let mut sfi_sig = module.make_signature();
    sfi_sig.params.push(AbiParam::new(I64));
    sfi_sig.returns.push(AbiParam::new(I64));
    // A `String` prompt argument renders as its JSON form, quoted and
    // escaped, as the interpreter renders it.
    let string_from_int_id = module
        .declare_function(STRING_FROM_INT_SYMBOL, Linkage::Import, &sfi_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_from_int: {e}"), Span::new(0, 0))
        })?;

    let mut sfb_sig = module.make_signature();
    sfb_sig.params.push(AbiParam::new(I8));
    sfb_sig.returns.push(AbiParam::new(I64));
    let string_from_bool_id = module
        .declare_function(STRING_FROM_BOOL_SYMBOL, Linkage::Import, &sfb_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_from_bool: {e}"), Span::new(0, 0))
        })?;

    let mut sff_sig = module.make_signature();
    sff_sig.params.push(AbiParam::new(F64));
    sff_sig.returns.push(AbiParam::new(I64));
    let string_from_float_id = module
        .declare_function(STRING_FROM_FLOAT_SYMBOL, Linkage::Import, &sff_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare string_from_float: {e}"), Span::new(0, 0))
        })?;

    let mut approve_sig = module.make_signature();
    approve_sig.params.push(AbiParam::new(I64));
    approve_sig.params.push(AbiParam::new(I64));
    approve_sig.params.push(AbiParam::new(I64));
    approve_sig.params.push(AbiParam::new(I64));
    // The role its `approve` names with `by`, or the empty string.
    approve_sig.params.push(AbiParam::new(I64));
    // Where the `approve` is written, or 0.
    approve_sig.params.push(AbiParam::new(I64));
    approve_sig.returns.push(AbiParam::new(I8));
    let approve_sync_id = module
        .declare_function(APPROVE_SYNC_SYMBOL, Linkage::Import, &approve_sig)
        .map_err(|e| {
            CodegenError::cranelift(format!("declare approve_sync: {e}"), Span::new(0, 0))
        })?;

    // The prompt bridge every native prompt call uses (B1b); its last
    // argument is 1 for a `with batch` prompt (batch requests BR-5a).
    // Its seventh and eighth are the reply's schema and the name of the
    // type it is read as, which a replay names when the type changes.
    let mut prompt_typed_sig = module.make_signature();
    for _ in 0..15 {
        prompt_typed_sig.params.push(AbiParam::new(I64));
    }
    // Then its resolved sampling: temperature, top_p (NaN for the
    // adapter's default) and max_tokens (negative for the default).
    prompt_typed_sig.params.push(AbiParam::new(F64));
    prompt_typed_sig.params.push(AbiParam::new(F64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then the route arm that chose the model (-1 for none), the
    // prompt's own max_tokens (-1 when unset), and 1 for a `cacheable`
    // prompt.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then a judge's guard: its criteria and its floor (NaN for none).
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(F64));
    // Then the bytes of fixed text a provider is asked to cache (-1 for
    // none), and the output format a chosen model must produce.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then `progressive:` stages as JSON, and the prompt's declared
    // confidence.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(F64));
    // Then the `adversarial:` prompt the call adjudicates for, or empty.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then an `ensemble` as JSON (empty for none), and 1 for a
    // `calibrated` prompt.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then the prompt's role messages: their roles as a JSON array, how
    // many there are, and their rendered texts.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then which argument is the history (-1 for none), and the declared
    // models' context windows as JSON.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then where a streamed prompt answered whole reads its answer's
    // confidence and tokens; null for any other prompt. And its
    // `escalate_to` model as JSON, with its confidence floor.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(F64));
    // Then whether the reply is a typed stream's whole answer.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then the functions the model may call: the table and its rows.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.params.push(AbiParam::new(I64));
    // Then where the call is written, which names its conversation in a
    // durable job's journal as on the interpreter, and the lines that show
    // it (null for none), for a failure nothing catches.
    for _ in 0..4 {
        prompt_typed_sig.params.push(AbiParam::new(I64));
    }
    // Then the image parameters, as JSON `[position, name]` pairs (empty
    // for none), sent as image parts as on the interpreter.
    prompt_typed_sig.params.push(AbiParam::new(I64));
    prompt_typed_sig.returns.push(AbiParam::new(I64));
    let prompt_call_typed_id = module
        .declare_function(PROMPT_CALL_TYPED_SYMBOL, Linkage::Import, &prompt_typed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare prompt_call_typed: {e}"), Span::new(0, 0)))?;
    // Opening a streamed prompt's answer: the request's strings and trace
    // arguments, its sampling, its limits, and its conversation.
    let mut stream_open_sig = module.make_signature();
    for _ in 0..6 {
        stream_open_sig.params.push(AbiParam::new(I64));
    }
    stream_open_sig.params.push(AbiParam::new(F64));
    stream_open_sig.params.push(AbiParam::new(F64));
    // The sampled and the prompt's own `max_tokens`, then its confidence
    // floor and declared confidence.
    stream_open_sig.params.push(AbiParam::new(I64));
    stream_open_sig.params.push(AbiParam::new(I64));
    stream_open_sig.params.push(AbiParam::new(F64));
    stream_open_sig.params.push(AbiParam::new(F64));
    // The cache prefix and the conversation, then a typed stream's schema,
    // the name of the type it is read as, and its item's plan.
    for _ in 0..11 {
        stream_open_sig.params.push(AbiParam::new(I64));
    }
    // Then the image parameters, as for the whole-answer call.
    stream_open_sig.params.push(AbiParam::new(I64));
    stream_open_sig.returns.push(AbiParam::new(I64));
    let prompt_stream_open_id = module
        .declare_function(PROMPT_STREAM_OPEN_SYMBOL, Linkage::Import, &stream_open_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare prompt_stream_open: {e}"), Span::new(0, 0)))?;
    // A stream of an answer already whole: the prompt, the answer, its
    // confidence and tokens, and the two limits.
    let mut stream_of_answer_sig = module.make_signature();
    for ty in [I64, I64, F64, F64, I64, F64] {
        stream_of_answer_sig.params.push(AbiParam::new(ty));
    }
    stream_of_answer_sig.returns.push(AbiParam::new(I64));
    let stream_of_answer_id = module
        .declare_function(STREAM_OF_ANSWER_SYMBOL, Linkage::Import, &stream_of_answer_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare stream_of_answer: {e}"), Span::new(0, 0)))?;
    // A stream of a typed stream's items already whole: the prompt, the
    // list, whether an item is counted, the answer's confidence and
    // tokens, and the two limits.
    let mut stream_of_items_sig = module.make_signature();
    for ty in [I64, I64, I64, F64, F64, I64, F64] {
        stream_of_items_sig.params.push(AbiParam::new(ty));
    }
    stream_of_items_sig.returns.push(AbiParam::new(I64));
    let stream_of_items_id = module
        .declare_function(STREAM_OF_ITEMS_SYMBOL, Linkage::Import, &stream_of_items_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare stream_of_items: {e}"), Span::new(0, 0)))?;
    // A stream's next item: the stream and the slot the item is written to.
    let mut stream_next_sig = module.make_signature();
    stream_next_sig.params.push(AbiParam::new(I64));
    stream_next_sig.params.push(AbiParam::new(I64));
    stream_next_sig.returns.push(AbiParam::new(I64));
    let stream_next_id = module
        .declare_function(STREAM_NEXT_SYMBOL, Linkage::Import, &stream_next_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare stream_next: {e}"), Span::new(0, 0)))?;
    // A rollout's choice: the prompt, the variant, the baseline and the
    // variant's percent.
    let mut rollout_sig = module.make_signature();
    for _ in 0..3 {
        rollout_sig.params.push(AbiParam::new(I64));
    }
    rollout_sig.params.push(AbiParam::new(F64));
    rollout_sig.returns.push(AbiParam::new(I64));
    let prompt_rollout_variant_id = module
        .declare_function(PROMPT_ROLLOUT_VARIANT_SYMBOL, Linkage::Import, &rollout_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare prompt_rollout_variant: {e}"), Span::new(0, 0)))?;
    // A selection by requirements: the prompt, the capability, the output
    // format, the rendered text, the prompt's max_tokens and how many
    // images it sends.
    let mut select_sig = module.make_signature();
    for _ in 0..6 {
        select_sig.params.push(AbiParam::new(I64));
    }
    select_sig.returns.push(AbiParam::new(I64));
    let prompt_select_by_requirements_id = module
        .declare_function(PROMPT_SELECT_BY_REQUIREMENTS_SYMBOL, Linkage::Import, &select_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare prompt_select_by_requirements: {e}"), Span::new(0, 0)))?;
    // An argument that holds images, as its JSON text: what stands for it
    // in the prompt's text, and how many images it sends.
    let mut images_sig = module.make_signature();
    images_sig.params.push(AbiParam::new(I64));
    images_sig.returns.push(AbiParam::new(I64));
    let mut images_function = |symbol: &str| {
        module
            .declare_function(symbol, Linkage::Import, &images_sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))
    };
    let prompt_images_in_text_id = images_function(PROMPT_IMAGES_IN_TEXT_SYMBOL)?;
    let prompt_images_count_id = images_function(PROMPT_IMAGES_COUNT_SYMBOL)?;


    let mut citation_verify_sig = module.make_signature();
    citation_verify_sig.params.push(AbiParam::new(I64));
    citation_verify_sig.params.push(AbiParam::new(I64));
    citation_verify_sig.params.push(AbiParam::new(I64));
    citation_verify_sig.returns.push(AbiParam::new(I8));
    let citation_check_id = module
        .declare_function(
            CITATION_CHECK_SYMBOL,
            Linkage::Import,
            &citation_verify_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(
                format!("declare citation_check: {e}"),
                Span::new(0, 0),
            )
        })?;

    let mut trace_run_started_sig = module.make_signature();
    trace_run_started_sig.params.push(AbiParam::new(I64));
    trace_run_started_sig.params.push(AbiParam::new(I64));
    trace_run_started_sig.params.push(AbiParam::new(I64));
    trace_run_started_sig.params.push(AbiParam::new(I64));
    let trace_run_started_id = module
        .declare_function(
            TRACE_RUN_STARTED_SYMBOL,
            Linkage::Import,
            &trace_run_started_sig,
        )
        .map_err(|e| {
            CodegenError::cranelift(format!("declare trace_run_started: {e}"), Span::new(0, 0))
        })?;

    // Native outage unwinding (recoverable failures TE-3): the pending
    // slot's test, clear and stop, and the switch that turns holding on.
    let outage_fn = |module: &mut ObjectModule, symbol: &str, returns: bool| {
        let mut sig = module.make_signature();
        if returns {
            sig.returns.push(AbiParam::new(I64));
        }
        module
            .declare_function(symbol, Linkage::Import, &sig)
            .map_err(|e| CodegenError::cranelift(format!("declare {symbol}: {e}"), Span::new(0, 0)))
    };
    let outage_pending_id = outage_fn(module, "corvid_outage_pending", true)?;
    let outage_clear_id = outage_fn(module, "corvid_outage_clear", false)?;
    let outage_taken_by_fallback_id = outage_fn(module, "corvid_outage_taken_by_fallback", false)?;
    let outage_stop_if_pending_id = outage_fn(module, "corvid_outage_stop_if_pending", false)?;
    let outage_catching_id = outage_fn(module, "corvid_outage_catching", false)?;
    // corvid_parallel_run(plan, plan_len, count, arms, envs, results).
    let mut parallel_run_sig = module.make_signature();
    for _ in 0..6 {
        parallel_run_sig.params.push(AbiParam::new(I64));
    }
    let parallel_run_id = module
        .declare_function("corvid_parallel_run", Linkage::Import, &parallel_run_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare parallel_run: {e}"), Span::new(0, 0)))?;
    // corvid_parallel_for(plan, plan_len, arm, env, env_len, item_slot,
    // items, limit, results_info, results_counted) -> list.
    let mut parallel_for_sig = module.make_signature();
    for _ in 0..10 {
        parallel_for_sig.params.push(AbiParam::new(I64));
    }
    parallel_for_sig.returns.push(AbiParam::new(I64));
    let parallel_for_id = module
        .declare_function("corvid_parallel_for", Linkage::Import, &parallel_for_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare parallel_for: {e}"), Span::new(0, 0)))?;
    let deadline_end_id = outage_fn(module, "corvid_deadline_end", false)?;
    let deadline_depth_id = outage_fn(module, "corvid_deadline_depth", true)?;
    let mut pending_for_sig = module.make_signature();
    pending_for_sig.params.push(AbiParam::new(I64));
    pending_for_sig.returns.push(AbiParam::new(I64));
    let outage_pending_for_id = module
        .declare_function("corvid_outage_pending_for", Linkage::Import, &pending_for_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_outage_pending_for: {e}"), Span::new(0, 0)))?;
    // corvid_outage_failure(plan, plan_len, typeinfos) -> Failure record.
    let mut outage_failure_sig = module.make_signature();
    for _ in 0..3 {
        outage_failure_sig.params.push(AbiParam::new(I64));
    }
    outage_failure_sig.returns.push(AbiParam::new(I64));
    let outage_failure_id = module
        .declare_function("corvid_outage_failure", Linkage::Import, &outage_failure_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_outage_failure: {e}"), Span::new(0, 0)))?;
    let mut deadline_begin_sig = module.make_signature();
    deadline_begin_sig.params.push(AbiParam::new(I64));
    let deadline_begin_id = module
        .declare_function("corvid_deadline_begin", Linkage::Import, &deadline_begin_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_deadline_begin: {e}"), Span::new(0, 0)))?;

    // A run's result as its public JSON text (one mapping for every type).
    let mut trace_run_completed_sig = module.make_signature();
    trace_run_completed_sig.params.push(AbiParam::new(I64));
    let trace_run_completed_id = module
        .declare_function(TRACE_RUN_COMPLETED_JSON_SYMBOL, Linkage::Import, &trace_run_completed_sig)
        .map_err(|e| CodegenError::cranelift(format!("declare trace_run_completed_json: {e}"), Span::new(0, 0)))?;

    Ok(RuntimeFuncs {
        overflow: overflow_func_id,
        retain: retain_id,
        release: release_id,
        structural_eq, list_contains, equality_layouts: Default::default(), json_decode_plans: Default::default(),
        list_snapshot, list_concat, list_slice, list_range, range_length, list_truncate, list_reverse, list_sort, list_new, list_append, list_bounds_error, return_temporaries: Default::default(),
        map_new, map_set, map_find, map_remove_at, map_require_int, map_snapshot,
        string_concat: concat_id,
        grounded_string_concat,
        grounded_capture_pointer_handle,
        grounded_sources_begin,
        grounded_sources_add,
        grounded_sources_derive,
        grounded_sources_attach,
        grounded_value_confidence,
        string_eq: eq_id,
        string_cmp: cmp_id,
        string_to_upper,
        string_to_lower,
        string_substring,
        string_trim,
        string_contains,
        string_starts_with,
        string_ends_with,
        string_replace,
        string_split,
        list_join_strings,
        string_parse_int: string_parse_int_id,
        string_parse_float: string_parse_float_id,
        text_methods,
        decimal_operations,
        time_operations,
        currency_operations,
        bytes_operations,
        tensor_operations,
        json_decode_typed: json_decode_typed_id,
        job_select,
        entry_check_tables,
        library_start_tables,
        job_argument,
        job_succeeded,
        job_argument_without_form,
        job_argument_by_written_type,
        stream_generate,
        stream_split_by,
        stream_merge,
        stream_sorted,
        stream_yield,
        route_select,
        route_path,
        route_query,
        route_body,
        route_streamed,
        route_actor,
        route_answered,
        action_input,
        action_begin,
        route_hold_argument,
        route_join_waiting,
        action_answered,
        rule_check,
        streaming_entries: std::collections::HashMap::new(),
        runtime_call: runtime_call_id,
        db_call: db_call_id,
        json_builder_call: json_builder_call_id,
        register_tables: register_tables_id,
        table_get: table_get_id,
        table_insert: table_insert_id,
        table_add: table_add_id,
        table_save: table_save_id,
        table_delete: table_delete_id,
        table_query: table_query_id,
        table_begin: table_begin_id,
        table_commit: table_commit_id,
        table_rollback: table_rollback_id,
        in_atomic_block: Default::default(),
        tables: Default::default(),
        tables_run_here: false,
        forms: super::form_funcs::declare_form_funcs(module)?,
        refinements: super::refinement_funcs::declare_refinement_funcs(module)?,
        json_encode_typed: json_encode_typed_id,
        json_encode_shown_to_a_model,
        json_encode_tool_argument,
        json_encode_recorded,
        json_encode_stored,
        string_char_len: string_char_len_id,
        string_char_at: string_char_at_id,
        text_is_blank: text_is_blank_id,
        alloc_typed: alloc_typed_id,
        list_destroy: list_destroy_id,
        list_trace: list_trace_id,
        weak_new: weak_new_id,
        weak_upgrade: weak_upgrade_id,
        weak_clear_self: weak_clear_self_id,
        string_typeinfo: string_typeinfo_id,
        secret_typeinfo,
        grounded_number_typeinfo,
        outage_flag,
        runtime_may_hold,
        tensor_typeinfo,
        db_handle_typeinfo,
        json_value_typeinfo,
        json_builder_typeinfo,
        stream_typeinfo,
        prompt_stream_open: prompt_stream_open_id,
        stream_next: stream_next_id,
        stream_of_answer: stream_of_answer_id,
        stream_of_items: stream_of_items_id,
        map_typeinfo,
        weak_box_typeinfo: weak_box_typeinfo_id,
        entry_init: entry_init_id,
        entry_argument_count: entry_argument_count_id,
        entry_argument: entry_argument_id,
        string_from_cstr: from_cstr_id,
        print_i64: print_i64_id,
        print_bool: print_bool_id,
        print_f64: print_f64_id,
        print_string: print_string_id,
        bench_server_enabled: bench_server_enabled_id,
        bench_next_trial: bench_next_trial_id,
        bench_finish_trial: bench_finish_trial_id,
        runtime_init: runtime_init_id,
        register_connectors: register_connectors_id,
        register_models: register_models_id,
        model_declarations: None,
        register_python_calls: register_python_calls_id,
        python_calls: None,
        python_checked_at_start: true,
        shown_program: String::new(),
        register_traces: register_traces_id,
        register_local_models: register_local_models_id,
        local_models_declaration: None,
        root_dir: None,
        model_call: model_call_id,
        model_call_record: model_call_record_id,
        tokenizer_calls,
        embed: embed_id,
        speak: speak_id,
        draw: draw_id,
        traces_declaration: None,
        secret_eq,
        db_handle_eq,
        json_value_eq,
        json_builder_eq,
        json_value_display,
        json_builder_display,
        int_to_string,
        float_to_string,
        float_min,
        float_max,
        float_pow,
        float_rem,
        float_arith_failed,
        float_to_int_failed,
        float_tree_failed,
        int_abs,
        int_pow,
        float_sqrt,
        bool_to_string,
        response_header,
        upload_text,
        upload_bytes,
        runtime_shutdown: runtime_shutdown_id,
        runtime_embed_init: embed_init_id,
        library_float_argument_refused,
        library_enter: library_enter_id,
        library_leave: library_leave_id,
        library_failed: library_failed_id,
        sleep_ms: sleep_ms_id,
        string_into_cstr: string_into_cstr_id,
        begin_direct_observation: begin_direct_observation_id,
        begin_direct_observation_budgeted: begin_direct_observation_budgeted_id,
        budget_stops: budget_stops_id,
        budget_scope_begin: budget_scope_begin_id,
        budget_scope_end: budget_scope_end_id,
        agent_budgets: HashMap::new(),
        finish_direct_observation: finish_direct_observation_id,
        grounded_capture_string_handle: grounded_capture_string_handle_id,
        grounded_attest_int: grounded_attest_int_id,
        grounded_attest_bool: grounded_attest_bool_id,
        grounded_attest_float: grounded_attest_float_id,
        grounded_attest_string: grounded_attest_string_id,
        grounded_attest_struct: grounded_attest_struct_id,
        string_from_int: string_from_int_id,
        string_from_bool: string_from_bool_id,
        string_from_float: string_from_float_id,
        approve_sync: approve_sync_id,
        prompt_call_typed: prompt_call_typed_id,
        prompt_rollout_variant: prompt_rollout_variant_id,
        prompt_select_by_requirements: prompt_select_by_requirements_id,
        prompt_images_in_text: prompt_images_in_text_id,
        prompt_images_count: prompt_images_count_id,
        citation_check: citation_check_id,
        trace_run_started: trace_run_started_id,
        trace_run_completed: trace_run_completed_id,
        outage_pending: outage_pending_id,
        outage_clear: outage_clear_id,
        outage_taken_by_fallback: outage_taken_by_fallback_id,
        outage_failure: outage_failure_id,
        outage_stop_if_pending: outage_stop_if_pending_id,
        outage_catching: outage_catching_id,
        parallel_run: parallel_run_id,
        parallel_for: parallel_for_id,
        parallel_plans: HashMap::new(),
        deadline_begin: deadline_begin_id,
        deadline_end: deadline_end_id,
        deadline_depth: deadline_depth_id,
        outage_pending_for: outage_pending_for_id,
        outage_plan: Default::default(),
        outage_checked: Default::default(),
        library_declare: None,
        arith_held: Default::default(),
        float_tree_sum: Default::default(),
        line_starts: Vec::new(),
        sources: None,
        current_agent: Default::default(),
        agent_modules: HashMap::new(),
        action_policies: Default::default(),
        caller_params: Default::default(),
        action_check_caller,
        line_known: Default::default(),
        library_arithmetic_failed: library_arithmetic_failed_id,
        library_index_failed: library_index_failed_id,
        literal_counter: std::cell::Cell::new(0),
        in_match_operand: Default::default(),
        next_variable: Default::default(),
        agent_enter: agent_enter_id,
        agent_leave: agent_leave_id,
        row_scope_begin: row_scope_begin_id,
        row_scope_end: row_scope_end_id,
        in_row_scope: Default::default(),
        declared_risk_enter: declared_risk_enter_id,
        declared_risk_leave: declared_risk_leave_id,
        declared_risks: Default::default(),
        holds_declared_risk: Default::default(),
        in_agent_body: Default::default(),
        page_handlers: Default::default(),
        returns_page_status: Default::default(),
        rules,
        build_mark: crate::lowering::BuildMark {
            func: crate::lowering::declare_build_mark(module)?,
            for_tests: None,
            settings_func: crate::lowering::declare_settings_mark(module)?,
            settings: crate::CarriedSettings::Unchecked,
            server_checks: None,
        },
        // Default to the native (link-time wrapper) dispatch; `lower_file`
        // sets this true for library targets (cdylib/staticlib).
        tools_via_registry: false,
        tools_at_run_time: false,
        struct_destructors: HashMap::new(),
        struct_traces: HashMap::new(),
        callback_typeinfo: emit_callback_typeinfo(module)?,
        variant_typeinfos: HashMap::new(),
        struct_typeinfos: HashMap::new(),
        list_typeinfos: HashMap::new(),
        result_destructors: HashMap::new(),
        result_traces: HashMap::new(),
        result_typeinfos: HashMap::new(),
        option_typeinfos: HashMap::new(),
        ir_types: HashMap::new(),
        ir_models: Vec::new(),
        runtime_call_ops: std::collections::HashSet::new(),
        ir_tools: HashMap::new(),
        tool_wrapper_ids: std::cell::RefCell::new(HashMap::new()),
        ir_prompts: HashMap::new(),
        prompt_pins: HashMap::new(),
        agent_borrow_sigs: HashMap::new(),
        agent_function_values: HashMap::new(),
        agent_reach: HashMap::new(),
        function_value_names: std::cell::RefCell::new(Vec::new()),
        function_names_table: std::cell::Cell::new(None),
        stack_maps: std::cell::RefCell::new(HashMap::new()),
    })
}

/// The runtime's functions and flag for a calc rule run in native code.
fn declare_rule_funcs(module: &mut ObjectModule) -> Result<RuleFuncs, CodegenError> {
    let declare = |module: &mut ObjectModule, name: &str, params: usize| {
        let mut signature = module.make_signature();
        signature.params.extend(std::iter::repeat_n(AbiParam::new(I64), params));
        module
            .declare_function(name, Linkage::Import, &signature)
            .map_err(|e| CodegenError::cranelift(format!("declare {name}: {e}"), Span::new(0, 0)))
    };
    Ok(RuleFuncs {
        begin: declare(module, "corvid_rule_begin", 3)?,
        end: declare(module, "corvid_rule_end", 0)?,
        round: declare(module, "corvid_rule_step", 0)?,
        call_enter: declare(module, "corvid_rule_call_enter", 0)?,
        call_leave: declare(module, "corvid_rule_call_leave", 0)?,
        refused: declare(module, "corvid_rule_refused", 7)?,
        register: declare(module, "corvid_register_rules", 2)?,
        entries: None,
        active: module
            .declare_data("CORVID_ACTIVE_RULES", Linkage::Import, false, false)
            .map_err(|e| CodegenError::cranelift(format!("declare CORVID_ACTIVE_RULES: {e}"), Span::new(0, 0)))?,
        reached: Default::default(),
        functions: Default::default(),
        counting: Default::default(),
    })
}
