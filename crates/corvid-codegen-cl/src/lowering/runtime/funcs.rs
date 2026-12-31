use super::*;

/// A `Float` operation whose answer is tested later, with what its
/// sentence names if the answer is not a finite number.
pub(in crate::lowering) struct PendingFloat {
    pub op: corvid_ast::BinaryOp,
    pub left: cranelift_codegen::ir::Value,
    pub right: cranelift_codegen::ir::Value,
    pub answer: cranelift_codegen::ir::Value,
    pub span: corvid_ast::Span,
    /// The operation was hoisted in a library: its failure is held.
    pub held: bool,
}

/// Bundle of imported runtime helper FuncIds, declared once per module
/// in `lower_file` and threaded through every lowering function.
/// Replaces the previous bare `overflow_func_id: FuncId` parameter so
/// call sites get every helper in one place.
///
/// `literal_counter` is a `Cell` so recursive lowering paths can take
/// `&self` and still bump the counter for unique `.rodata` symbol names.
pub(in crate::lowering) struct RuntimeFuncs {
    pub overflow: FuncId,
    pub retain: FuncId,
    pub release: FuncId,
    pub string_concat: FuncId,
    pub grounded_string_concat: FuncId,
    /// `corvid_grounded_capture_struct_handle(pointer)`: the handle an
    /// exported function stores for its host, for a grounded record or a
    /// grounded number (grounded methods GM-4a).
    pub grounded_capture_pointer_handle: FuncId,
    /// `corvid_grounded_sources_begin()`, `_add(operand)` and
    /// `_attach(value, kind)`: a value grounded by others carries their
    /// merged sources: a builtin method's result (grounded methods GM-2),
    /// a field read from a grounded record (GR-1) and an operator's result
    /// (GM-4a). A number or boolean is answered as a new grounded number.
    pub grounded_sources_begin: FuncId,
    pub grounded_sources_add: FuncId,
    /// `corvid_grounded_sources_derive(op)`: an operator's result carries
    /// one derived entry holding its operands' chains, as the interpreter
    /// records it.
    pub grounded_sources_derive: FuncId,
    pub grounded_sources_attach: FuncId,
    /// `corvid_grounded_value_confidence(value) -> f64`: the confidence a
    /// native grounded value's attestation carries.
    pub grounded_value_confidence: FuncId,
    pub string_eq: FuncId,
    pub structural_eq: FuncId,
    /// `corvid_list_contains(element_layout, list, value) -> Bool`.
    pub list_contains: FuncId,
    pub equality_layouts: std::cell::RefCell<HashMap<Type, cranelift_module::DataId>>,
    /// One embedded decode plan per `from_json` target type: the plan text,
    /// its length, and the typeinfo table the plan indexes.
    pub json_decode_plans: std::cell::RefCell<HashMap<Type, (cranelift_module::DataId, i64, cranelift_module::DataId)>>,
    pub list_snapshot: FuncId,
    /// `corvid_list_concat(left, right, typeinfo)`: `left + right` on lists.
    pub list_concat: FuncId,
    /// `corvid_list_truncate(list, length, typeinfo)`: cuts a list in
    /// place, releasing what is past the cut (`ListTruncate`).
    pub list_truncate: FuncId,
    /// `corvid_list_reverse(list)`: `list.reverse()`, in place.
    pub list_reverse: FuncId,
    /// `corvid_list_sort(list, kind)`: `list.sort()`, in place, `kind`
    /// being the items' equality layout.
    pub list_sort: FuncId,
    /// `corvid_list_slice(list, start, end, typeinfo)`: `list.slice(start, end)`,
    /// with the interpreter's clamped bounds.
    pub list_slice: FuncId,
    /// `corvid_list_range(start, end, typeinfo, line)`: `range(start,
    /// end)`, a new `List<Int>` the caller owns; memory the system refuses
    /// stops the program naming the range and the line.
    pub list_range: FuncId,
    /// `corvid_range_length(start, end, line)`: stops the program when
    /// `range(start, end)` asks for more than a list can hold.
    pub range_length: FuncId,
    pub list_new: FuncId,
    pub list_bounds_error: FuncId,
    pub list_append: FuncId,
    pub return_temporaries: std::cell::RefCell<Vec<ClValue>>,
    pub map_new: FuncId,
    pub map_set: FuncId,
    pub map_require_int: FuncId,
    pub map_find: FuncId,
    /// `corvid_ordered_map_remove_at(map, value_slot)`: takes out the
    /// entry `map_find` found, handing its value to the caller.
    pub map_remove_at: FuncId,
    pub map_snapshot: FuncId,
    pub string_cmp: FuncId,
    pub string_to_upper: FuncId,
    pub string_to_lower: FuncId,
    pub string_substring: FuncId,
    pub string_trim: FuncId,
    pub string_contains: FuncId,
    pub string_starts_with: FuncId,
    pub string_ends_with: FuncId,
    pub string_replace: FuncId,
    pub string_split: FuncId,
    /// `corvid_list_join_strings(list, separator) -> String`.
    pub list_join_strings: FuncId,
    pub string_parse_int: FuncId,
    pub string_parse_float: FuncId,
    /// The B03 text encoders and decoders, by method.
    pub text_methods: Vec<(corvid_types::BuiltinMethodKind, FuncId)>,
    /// B06 `Decimal` operators and methods, by operation.
    pub decimal_operations: HashMap<crate::decimal_methods::DecimalOperation, FuncId>,
    /// B06 `Duration`, `Instant`, `TimeZone` and `ZonedTime` operators
    /// and methods, by operation.
    pub time_operations: HashMap<crate::time_methods::TimeOperation, FuncId>,
    /// B06 `Currency`, `Locale` and `format_currency`, by operation.
    pub currency_operations: HashMap<crate::currency_methods::CurrencyOperation, FuncId>,
    /// B04 `Bytes` methods and `==`, by operation.
    pub bytes_operations: HashMap<crate::bytes_methods::BytesOperation, FuncId>,
    /// `corvid_json_decode_typed`: `T.from_json` through a compiler-written decode plan.
    pub json_decode_typed: FuncId,
    /// `corvid_job_select`: the compiled job runner's agent, by its position
    /// in the runner's table, after every refusal (native durable jobs ND-2).
    pub job_select: FuncId,
    /// `corvid_entry_check_tables`: a built program's start check that its
    /// database's tables match the program, ending the process when not.
    pub entry_check_tables: FuncId,
    /// `corvid_library_start_tables`: a library's tables, kept for the check
    /// its first call makes.
    pub library_start_tables: FuncId,
    /// `corvid_job_argument`: the selected agent's argument, decoded by its
    /// parameter type's plan.
    pub job_argument: FuncId,
    /// `corvid_job_succeeded`: records the job's result and its fingerprint.
    pub job_succeeded: FuncId,
    /// `corvid_job_argument_without_form`: refuses the selected agent's
    /// argument whose type has no JSON form, as the interpreter does.
    pub job_argument_without_form: FuncId,
    /// `corvid_job_argument_by_written_type`: [`Self::job_argument`] for
    /// an argument read first by a plan of its type as the program writes
    /// it, which refuses an item with no JSON form as the interpreter does.
    pub job_argument_by_written_type: FuncId,
    /// `corvid_stream_generate`: opens a streaming agent's stream (NS-6b).
    pub stream_generate: FuncId,
    /// `corvid_stream_split_by`: `stream.split_by(field)`.
    pub stream_split_by: FuncId,
    /// `corvid_stream_merge`: `merge(streams)`, in an order.
    pub stream_merge: FuncId,
    /// `corvid_stream_sorted`: `stream.ordered_by("sorted")`.
    pub stream_sorted: FuncId,
    /// `corvid_stream_yield`: hands a streaming agent's item to its reader.
    pub stream_yield: FuncId,
    /// A built server's route runner: the
    /// route the request was matched to, its `path` and `query` records,
    /// and the answer it prints.
    pub route_select: FuncId,
    pub route_path: FuncId,
    pub route_query: FuncId,
    pub route_body: FuncId,
    pub route_streamed: FuncId,
    pub route_actor: FuncId,
    pub route_answered: FuncId,
    pub action_input: FuncId,
    pub action_begin: FuncId,
    /// Keeps one argument of a request that can wait for approval.
    pub route_hold_argument: FuncId,
    /// Join the same request's waiting approval before the handler runs.
    pub route_join_waiting: FuncId,
    pub action_answered: FuncId,
    /// `corvid_rule_check`: `Type.field.check(value)`, asking the field's
    /// rule of a value before it is stored.
    pub rule_check: FuncId,
    /// Each streaming agent's entry, which its stream runs: takes the call's
    /// arguments from a buffer and runs the body.
    pub streaming_entries: std::collections::HashMap<DefId, FuncId>,
    /// The form calls: `form_for`, `button_for`, `address_for`.
    pub forms: super::FormFuncs,
    /// The calls a built-in field rule makes.
    pub refinements: super::RefinementFuncs,
    /// `corvid_json_encode_typed`: `value.to_json()` through the same plan.
    pub json_encode_typed: FuncId,
    /// `corvid_json_encode_shown_to_a_model`: one argument of a prompt, as
    /// the model is shown it.
    pub json_encode_shown_to_a_model: FuncId,
    /// `corvid_json_encode_tool_argument`: one argument of a runtime call
    /// whose tool takes a secret, recorded (`<redacted>`) or revealed.
    pub json_encode_tool_argument: FuncId,
    /// `corvid_json_encode_recorded`: a value a trace records, as public
    /// JSON with secrets redacted, `null` for one it cannot write.
    pub json_encode_recorded: FuncId,
    /// `corvid_json_encode_stored`: a value a table write stores, each
    /// `Secret` as its text, which the runtime seals before storing it.
    pub json_encode_stored: FuncId,
    pub string_char_len: FuncId,
    pub string_char_at: FuncId,
    /// `corvid_text_is_blank`: whether text breaks `not_blank`.
    pub text_is_blank: FuncId,
    /// Single typed allocator replaces the older
    /// `alloc`/`alloc_with_destructor` pair. Signature:
    /// `(size: i64, typeinfo_ptr: i64) -> i64`.
    pub alloc_typed: FuncId,
    /// Shared runtime destructor installed in every
    /// refcounted-element list type's typeinfo. Replaces the
    /// pre-17a `list_destroy_refcounted`.
    pub list_destroy: FuncId,
    /// Shared runtime tracer installed in every list's
    /// typeinfo; the collector's mark walk will invoke it.
    pub list_trace: FuncId,
    pub weak_new: FuncId,
    pub weak_upgrade: FuncId,
    pub weak_clear_self: FuncId,
    /// Runtime-provided `corvid_typeinfo_String` data
    /// symbol. Imported so codegen can relocate its address into
    /// static string literals and List<String>'s elem_typeinfo slot.
    pub map_typeinfo: cranelift_module::DataId,
    pub string_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_Secret` (native dispatch N3).
    pub secret_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_GroundedNumber`: the type of a
    /// slot that holds a grounded number (grounded methods GM-4c-1).
    pub grounded_number_typeinfo: cranelift_module::DataId,
    /// `corvid_outage_flag`: 1 while a failure is held. The test after a
    /// call or operation that can fail loads it rather than calling the
    /// runtime (library failures LF-3).
    pub outage_flag: cranelift_module::DataId,
    /// `corvid_runtime_may_hold`: set around an operation the expansion
    /// hoisted, so a runtime operation that fails may hold its failure
    /// rather than stop (library failures LF-3c).
    pub runtime_may_hold: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_Tensor` (native local models NL-1).
    pub tensor_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_DbHandle` (std:db in a built
    /// program).
    pub db_handle_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_JsonValue` (std:json's reads and
    /// `db_query_rows` in a built program).
    pub json_value_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_JsonBuilder` (std:json's builder
    /// in a built program).
    pub json_builder_typeinfo: cranelift_module::DataId,
    /// Runtime-provided `corvid_typeinfo_Stream` (native streamed prompts NS-2).
    pub stream_typeinfo: cranelift_module::DataId,
    /// `corvid_prompt_stream_open`: opens a `Stream<String>` prompt's answer.
    pub prompt_stream_open: FuncId,
    /// `corvid_stream_of_items`: a stream of a typed stream's items
    /// already whole.
    pub stream_of_items: FuncId,
    /// `corvid_stream_of_answer`: a stream of an answer already whole.
    pub stream_of_answer: FuncId,
    /// `corvid_stream_next`: a stream's next item, for a `for` loop.
    pub stream_next: FuncId,
    /// The runtime entry points native tensors use (NL-1).
    pub tensor_operations: HashMap<crate::tensor_methods::TensorOperation, FuncId>,
    pub weak_box_typeinfo: cranelift_module::DataId,
    // Entry helpers used by the codegen-emitted `main`.
    pub entry_init: FuncId,
    /// `corvid_entry_argument_count(table, given)`: stops a program given
    /// the wrong number of arguments, in the interpreter's words.
    pub entry_argument_count: FuncId,
    /// `corvid_entry_argument(table, index, raw, plan, plan_len,
    /// typeinfos) -> i64`: one argument as its parameter's native value,
    /// read by the request-text rule the interpreter reads it by.
    pub entry_argument: FuncId,
    pub string_from_cstr: FuncId,
    pub print_i64: FuncId,
    pub print_bool: FuncId,
    pub print_f64: FuncId,
    pub print_string: FuncId,
    pub bench_server_enabled: FuncId,
    pub bench_next_trial: FuncId,
    pub bench_finish_trial: FuncId,
    // Runtime init/shutdown + replay bridges.
    // Live host-registered tool dispatch (library targets): the
    // cdylib/staticlib calls these instead of a link-time
    // `__corvid_tool_<name>` symbol.
    pub runtime_init: FuncId,
    /// `corvid_register_connectors(specs)`: install the embedded
    /// connector specs before `corvid_runtime_init`.
    pub register_connectors: FuncId,
    /// `corvid_register_models(declarations)`: install the program's model
    /// declarations before the runtime is built (model prices MP-1), with
    /// the JSON to install, or `None` when it declares none the runtime
    /// acts on.
    pub register_models: FuncId,
    pub model_declarations: Option<String>,
    /// `corvid_register_python_calls(specs)`: install the program's Python
    /// calls before the runtime is built, with the JSON to install, or
    /// `None` when it imports no Python.
    pub register_python_calls: FuncId,
    pub python_calls: Option<String>,
    /// Whether the program checks its Python at start: a built program and
    /// a job runner do; a route runner runs once per request, and its
    /// server asks it once at start instead (`CORVID_PYTHON_CHECK`).
    pub python_checked_at_start: bool,
    /// The root file as a person is shown it (`ProgramSources`), which a
    /// refusal to start names, as `corvid run` names the file it ran.
    pub shown_program: String,
    /// `corvid_register_traces(declaration)`: install the program's
    /// `traces:` declaration before the runtime is built (lineage L5), with
    /// the JSON to install, or `None` when the program declares none.
    pub register_traces: FuncId,
    pub traces_declaration: Option<String>,
    /// `corvid_register_local_models(imports)`: install the models the
    /// program imports before the runtime is built (native local models
    /// NL-2b), with the JSON to install, or `None` when it imports none.
    pub register_local_models: FuncId,
    pub local_models_declaration: Option<String>,
    /// The program's root directory, from which a module's models are
    /// keyed (native local models NL-6).
    pub root_dir: Option<std::path::PathBuf>,
    /// `corvid_model_call(alias, declared_in, inputs, count) -> tensor`.
    pub model_call: FuncId,
    /// `corvid_model_call_record(alias, declared_in, inputs, count, plan,
    /// plan_len, typeinfos) -> record`, for a model with several outputs
    /// (NL-2c).
    pub model_call_record: FuncId,
    /// `corvid_tokenizer_encode`, `_decode` and `_count(alias,
    /// declared_in, input)` (native local models NL-3a), in that order.
    pub tokenizer_calls: [FuncId; 3],
    /// `corvid_embed(model, text) -> tensor` (NL-3b).
    pub embed: FuncId,
    /// `corvid_speak(model, text)` and `corvid_draw(model, prompt)`, each
    /// answering native `Bytes` (NL-3c).
    pub speak: FuncId,
    pub draw: FuncId,
    /// `corvid_secret_eq(a, b) -> 1 | 0`: `==` on two secrets, in
    /// constant time (native dispatch N3).
    pub secret_eq: FuncId,
    /// `corvid_db_handle_eq(a, b) -> 1 | 0`: `==` on two database handles,
    /// whether they hold one connection.
    pub db_handle_eq: FuncId,
    /// `corvid_json_value_eq(a, b) -> 1 | 0`: `==` on two JSON values,
    /// whether their JSON is equal.
    pub json_value_eq: FuncId,
    /// `corvid_json_builder_eq(a, b) -> 1 | 0`: `==` on two JSON
    /// builders, whether they are one builder.
    pub json_builder_eq: FuncId,
    /// `corvid_json_value_display(value) -> String`: a `JsonValue`
    /// printed as a run's result on its own.
    pub json_value_display: FuncId,
    /// `corvid_json_builder_display(builder) -> String`: a `JsonBuilder`
    /// printed as a run's result on its own.
    pub json_builder_display: FuncId,
    /// `corvid_int_to_string`, `corvid_float_to_string`,
    /// `corvid_bool_to_string`: `to_string()` on the scalars.
    pub int_to_string: FuncId,
    pub float_to_string: FuncId,
    /// `corvid_float_min`, `corvid_float_max`: the `Float` methods
    /// `corvid_runtime::number_methods` computes.
    pub float_min: FuncId,
    pub float_max: FuncId,
    /// `corvid_float_rem`: `%` on two `Float`s, the exact remainder.
    pub float_rem: FuncId,
    /// `corvid_float_arith_failed(op, left, right, line, held)`: a `Float`
    /// operation whose answer is not a finite number says why and stops,
    /// or is held in a library.
    pub float_arith_failed: FuncId,
    /// `corvid_float_to_int_failed(method, value, line, held)`: a `Float`
    /// that a method cannot make an `Int` names the call and the value and
    /// stops, or is held in a library.
    pub float_to_int_failed: FuncId,
    /// `corvid_float_tree_failed(program, leaves, count)`: a tree of
    /// `Float` arithmetic whose one test failed is worked out again by the
    /// runtime, which names the first operation that failed and stops.
    pub float_tree_failed: FuncId,
    /// `corvid_int_abs`, `corvid_int_pow`, `corvid_float_sqrt`,
    /// `corvid_float_pow`: the number methods that can stop, each given
    /// the line it is on.
    pub int_abs: FuncId,
    pub int_pow: FuncId,
    pub float_sqrt: FuncId,
    pub float_pow: FuncId,
    pub bool_to_string: FuncId,
    /// `corvid_response_header(headers, name) -> Option<String>`:
    /// `response.header(name)` (native dispatch N4).
    pub response_header: FuncId,
    /// `corvid_upload_text(bytes) -> String`: `upload.text()`, the
    /// content read as text as the interpreter reads it.
    pub upload_text: FuncId,
    /// `corvid_upload_bytes(bytes) -> Bytes`: `upload.bytes()`, the
    /// record's content, or the file held on disk read when asked.
    pub upload_bytes: FuncId,
    pub runtime_shutdown: FuncId,
    pub runtime_embed_init: FuncId,
    /// `corvid_library_float_argument_refused(value, slot)`: an exported
    /// function's `Float` argument that is not a finite number, refused
    /// before the agent runs.
    pub library_float_argument_refused: FuncId,
    /// `corvid_library_enter()`, first in each exported agent's wrapper.
    pub library_enter: FuncId,
    /// `corvid_library_leave()`, just before the wrapper returns.
    pub library_leave: FuncId,
    /// `corvid_library_failed() -> i64`, after the agent returns in a library.
    pub library_failed: FuncId,
    pub sleep_ms: FuncId,
    pub string_into_cstr: FuncId,
    pub begin_direct_observation: FuncId,
    /// `corvid_begin_direct_observation_text(bound)`: the observation of an
    /// agent with a `@budget`, its bound as exact decimal text (XM-2).
    pub begin_direct_observation_budgeted: FuncId,
    pub finish_direct_observation: FuncId,
    /// `corvid_budget_stops()`, `corvid_budget_scope_begin_text(bound)` and
    /// `corvid_budget_scope_end()`: the run-time `@budget` stop (native
    /// parallel arms NP-4a), the bound as exact decimal text (XM-2).
    pub budget_stops: FuncId,
    pub budget_scope_begin: FuncId,
    pub budget_scope_end: FuncId,
    /// Each agent's `@budget`, exact, for the scope around a call to it.
    pub agent_budgets: HashMap<DefId, corvid_decimal::Decimal>,
    pub grounded_capture_string_handle: FuncId,
    pub grounded_attest_int: FuncId,
    pub grounded_attest_bool: FuncId,
    pub grounded_attest_float: FuncId,
    pub grounded_attest_string: FuncId,
    /// Attach a `Grounded<Struct>` attestation. Mirror of
    /// `grounded_attest_string` — same `pointer_attestations` map
    /// underneath, just keyed by the raw struct pointer rather
    /// than a CorvidString descriptor.
    pub grounded_attest_struct: FuncId,
    // Scalar->String helpers for prompt-template interpolation.
    pub string_from_int: FuncId,
    pub string_from_bool: FuncId,
    pub string_from_float: FuncId,
    pub approve_sync: FuncId,
    // Typed prompt bridges, one per return type.
    /// `corvid_prompt_call_typed`, the bridge every native prompt call
    /// uses: the interpreter's request and repair rule, the reply read
    /// through the embedded public JSON plan.
    pub prompt_call_typed: FuncId,
    /// `corvid_prompt_rollout_variant`: a `rollout`'s choice for one call.
    pub prompt_rollout_variant: FuncId,
    /// `corvid_prompt_select_by_requirements`: the model for a prompt with
    /// a `requires:` or an `output_format:`.
    pub prompt_select_by_requirements: FuncId,
    /// `corvid_prompt_images_in_text` and `corvid_prompt_images_count`: an
    /// argument whose images are known only as the program runs.
    pub prompt_images_in_text: FuncId,
    pub prompt_images_count: FuncId,
    pub citation_check: FuncId,
    pub trace_run_started: FuncId,
    /// `corvid_trace_run_completed_json`: a run's result as public JSON text.
    pub trace_run_completed: FuncId,
    /// `corvid_outage_pending() -> i64`: 1 while an outage unwinds.
    pub outage_pending: FuncId,
    /// `corvid_outage_clear()`: a `try` took the outage.
    pub outage_clear: FuncId,
    /// `corvid_outage_taken_by_fallback()`: a `try`'s `else` took the
    /// outage, which a question nobody recorded says on standard error.
    pub outage_taken_by_fallback: FuncId,
    /// `corvid_outage_failure(plan, plan_len, typeinfos) -> i64`: the
    /// `Failure` record of the outage a fallback is taking.
    pub outage_failure: FuncId,
    /// `corvid_outage_stop_if_pending()`: stop on an outage nothing can catch.
    pub outage_stop_if_pending: FuncId,
    /// `corvid_outage_catching()`: the program has a `try` that catches.
    pub outage_catching: FuncId,
    /// `corvid_parallel_run(plan, plan_len, count, arms, envs, results)`:
    /// runs a `parallel:` block's arms (native parallel arms NP-3c).
    pub parallel_run: FuncId,
    /// `corvid_parallel_for(plan, plan_len, arm, env, env_len, item_slot,
    /// items, limit, results_info, results_counted)`: runs a `parallel
    /// for`'s body for each item and answers the list of results (native
    /// parallel arms NP-4).
    pub parallel_for: FuncId,
    /// Each `parallel:` block's and `parallel for`'s plan text, keyed by
    /// the group's form, arm names and callees
    /// (`lowering::parallel::group_plans`).
    pub parallel_plans: HashMap<crate::lowering::parallel::GroupKey, String>,
    /// `corvid_deadline_begin(ms)` and `corvid_deadline_end()`: a
    /// `try ... timeout` attempt's deadline (TE-3e).
    pub deadline_begin: FuncId,
    pub deadline_end: FuncId,
    /// `corvid_deadline_depth()` and `corvid_outage_pending_for(depth)`:
    /// which outages a `try` may catch when deadlines nest.
    pub deadline_depth: FuncId,
    pub outage_pending_for: FuncId,
    /// Which calls can raise an outage (recoverable failures TE-3).
    pub outage_plan: crate::outage_plan::OutagePlan,
    /// Set while lowering the call inside an `IrOutage::Checked`, whose
    /// caller tests the slot itself.
    pub outage_checked: std::cell::Cell<bool>,
    /// A library's `corvid_library_declare`, which installs its model and
    /// `traces:` declarations before its runtime starts (LF-2b); `None` in
    /// an executable.
    pub library_declare: Option<FuncId>,
    /// Set while lowering an integer operation the expansion hoisted in a
    /// library build: its failure is held and unwinds instead of trapping
    /// (library failures LF-3). An operation not hoisted still traps.
    pub arith_held: std::cell::Cell<bool>,
    /// `Some` while a tree of `Float` arithmetic over literals and locals
    /// is lowered: the sum of `a - a` over the answers made so far, which
    /// is NaN exactly when one of them is not a finite number. The tree's
    /// root tests it once (`expr::lower_float_tree_test`). `None`
    /// everywhere else, where each operation is tested as it is made.
    pub float_tree_sum: std::cell::RefCell<Option<Option<cranelift_codegen::ir::Value>>>,
    /// Where each line of the root file starts (`IrFile::line_starts`),
    /// to give the handler the line of a failing operation.
    pub line_starts: Vec<u32>,
    /// The text the program was compiled from (`IrFile::sources`), to show
    /// where a failing call is written, as the interpreter shows it.
    pub sources: Option<std::sync::Arc<corvid_ir::ProgramSources>>,
    /// The file each imported module's agent has its spans in, by the
    /// agent's id (`IrFile::agent_modules`); an agent of the root file is
    /// not listed.
    pub agent_modules: HashMap<DefId, std::path::PathBuf>,
    /// The agent being lowered, whose file a span is an offset into; `None`
    /// for one the compiler made, whose spans belong to another.
    pub current_agent: std::cell::Cell<Option<DefId>>,
    /// Each action agent's name and `requires`, as JSON, for the check an
    /// action that takes a `Caller` makes on entry.
    pub action_policies: HashMap<DefId, String>,
    /// Each agent's caller parameters, by position, read from the program
    /// as checked: by the time an agent is lowered a `Caller` is a record
    /// like any other, so its type no longer says so.
    pub caller_params: HashMap<DefId, Vec<usize>>,
    /// corvid_action_check_caller(caller, plan, len, typeinfos, policy) -> 0.
    pub action_check_caller: FuncId,
    /// Whether the agent being lowered has its spans in the root file,
    /// so a line can be read from `line_starts`.
    pub line_known: std::cell::Cell<bool>,
    /// `corvid_library_arithmetic_failed(kind, line)`.
    pub library_arithmetic_failed: FuncId,
    /// `corvid_library_index_failed(index, length)`.
    pub library_index_failed: FuncId,
    pub literal_counter: std::cell::Cell<u64>,
    pub in_match_operand: std::cell::Cell<bool>,
    pub next_variable: std::cell::Cell<u32>,
    /// `corvid_agent_enter(name)` and `corvid_agent_leave()`: a compiled
    /// agent begins and ends, so a run nests its steps under the agents
    /// that took them (native agent nesting NN-1).
    pub agent_enter: FuncId,
    pub agent_leave: FuncId,
    /// `corvid_row_scope_begin(position, of, calc)` and
    /// `corvid_row_scope_end()`: the scope of one row `show_each` draws,
    /// in which a stop in pure code is held (`shown_rows`).
    pub row_scope_begin: FuncId,
    pub row_scope_end: FuncId,
    /// Whether the function being lowered draws a row, so each of its
    /// returns closes the row's scope.
    pub in_row_scope: std::cell::Cell<bool>,
    /// `corvid_declared_risk_enter(risk)` and `corvid_declared_risk_leave()`:
    /// an action whose `@approval` declares a risk holds it for as long as
    /// its agent runs, so an `approve` inside it shows that risk, as on the
    /// interpreter.
    pub declared_risk_enter: FuncId,
    pub declared_risk_leave: FuncId,
    /// Each action agent's declared `@approval` risk.
    pub declared_risks: HashMap<DefId, String>,
    /// Set while the body of an agent that holds a declared risk is
    /// lowered, so its returns let the risk go.
    pub holds_declared_risk: std::cell::Cell<bool>,
    /// Set while an agent's body is lowered, so its returns leave its frame;
    /// other functions lowered with the same helpers have none.
    pub in_agent_body: std::cell::Cell<bool>,
    /// The handlers of routes that answer `html`. Each returns its page and
    /// the refusal it was returned with (`return status 422 <page>`, or 0),
    /// so the status travels with the page to the route runner and never
    /// through anything else.
    pub page_handlers: std::collections::HashSet<DefId>,
    /// Set while a page handler's body is lowered: each of its returns
    /// gives the status beside the page.
    pub returns_page_status: std::cell::Cell<bool>,
    /// A calc rule run in native code (`rule_rounds`): the runtime's
    /// budget for it, its refusal, and how the function being lowered
    /// counts rounds.
    pub rules: RuleFuncs,
    /// The mark a build for tests puts where what it makes starts.
    pub build_mark: crate::lowering::BuildMark,
    /// When true (library targets: cdylib/staticlib), a tool call is
    /// dispatched through the runtime registry
    /// (`corvid_invoke_tool_<type>`) so the binary links without the
    /// host's tools and they are provided at load. When false (native
    /// binaries), a tool call is a direct typed call to the linked
    /// `__corvid_tool_<name>` wrapper. The two deployment models supply
    /// tools differently (load-time host registration vs link-time
    /// staticlib), so each uses the dispatch that fits.
    pub tools_via_registry: bool,
    /// The program's own tools are reached by name at run time, with no
    /// link-time reference to their `#[tool]` entry points: a library
    /// target's, and a job runner's (worker tools WT-2).
    pub tools_at_run_time: bool,
    /// Per-struct-type destructors generated in `lower_file` for
    /// structs with at least one refcounted field. Missing entries
    /// mean the struct has no refcounted fields (typeinfo.destroy_fn
    /// stays NULL; corvid_release skips dispatch).
    pub struct_destructors: HashMap<DefId, FuncId>,
    /// Per-struct-type trace functions. Emitted for every
    /// refcounted struct type (including those with no refcounted
    /// fields — those trace fns are empty bodies, kept for uniform
    /// dispatch in the collector mark walk without a per-object NULL check).
    pub struct_traces: HashMap<DefId, FuncId>,
    /// Heap descriptor for callback environments containing only scalar captures.
    pub callback_typeinfo: cranelift_module::DataId,
    /// Per-struct-type typeinfo data symbols. Every
    /// refcounted struct allocation references its block via
    /// `corvid_alloc_typed(size, &typeinfo)`.
    pub variant_typeinfos: HashMap<(DefId, u32), cranelift_module::DataId>,
    pub struct_typeinfos: HashMap<DefId, cranelift_module::DataId>,
    /// Per-concrete-list-type typeinfo data symbols,
    /// keyed by the element `Type` (so `List<Int>` maps on `Type::Int`,
    /// `List<List<String>>` maps on `Type::List(Box::new(Type::String))`).
    /// Populated in `lower_file` by walking every `Type::List(_)` the
    /// IR mentions before agent bodies are lowered — so expression-
    /// level list literals just look up by element type.
    pub list_typeinfos: HashMap<Type, cranelift_module::DataId>,
    /// Per-concrete-result-type destructors for wrappers whose active
    /// branch may hold a refcounted payload.
    pub result_destructors: HashMap<Type, FuncId>,
    /// Per-concrete-result-type trace functions.
    pub result_traces: HashMap<Type, FuncId>,
    /// Per-concrete-result-type typeinfo data symbols.
    pub result_typeinfos: HashMap<Type, cranelift_module::DataId>,
    /// Per-concrete-wide-option typeinfo data symbols. Wide scalar
    /// `Option<T>` uses a typed heap wrapper for `Some(...)` and the
    /// zero pointer for `None`.
    pub option_typeinfos: HashMap<Type, cranelift_module::DataId>,
    /// Owned copy of the IR's struct type metadata, keyed by `DefId`.
    /// Cloned into `RuntimeFuncs` in `lower_file` so the per-agent
    /// lowering functions can resolve struct layouts (for field
    /// offsets, constructor arity checks, destructor lookup) without
    /// threading `&IrFile` through every call site.
    pub ir_types: HashMap<DefId, corvid_ir::IrType>,
    /// The program's `model` declarations, whose sampling fields a prompt
    /// routed to one of them uses (`IrPrompt::sampling`).
    pub ir_models: Vec<corvid_ir::IrModel>,
    /// The runtime-owned tools, by id: connector operations and the
    /// tools the runtime implements (`is_native_runtime_tool`). Native code
    /// calls them through `corvid_runtime_call`, which runs
    /// `Runtime::call_tool` and so records, replays, redacts and applies
    /// the HTTP policy exactly as the interpreter does.
    pub runtime_call_ops: std::collections::HashSet<DefId>,
    /// `corvid_runtime_call(name, args, arg_count, plan, plan_len,
    /// typeinfos, payload) -> tag`: a runtime-owned call.
    pub runtime_call: FuncId,
    /// `corvid_db_call`: a `std:db` call, with `runtime_call`'s contract
    /// and the handle object passed apart.
    pub db_call: FuncId,
    /// `corvid_json_builder_call`: a std:json builder call, with
    /// `runtime_call`'s contract and the builder object passed apart.
    pub json_builder_call: FuncId,
    /// `corvid_register_tables(tables)`: hand the runtime the tables the
    /// program reaches, before the runtime is built.
    pub register_tables: FuncId,
    /// `corvid_table_get(table, args, arg_count, plan, plan_len,
    /// typeinfos, payload) -> tag`: read one row by its key.
    pub table_get: FuncId,
    /// `corvid_table_insert`, `_add`, `_save` and `_delete`: the same
    /// arguments as `table_get`, the row's public JSON (for `add`, each of
    /// its values), answering the operation's result type.
    pub table_insert: FuncId,
    pub table_add: FuncId,
    pub table_save: FuncId,
    pub table_delete: FuncId,
    /// `corvid_table_query(table, query, args, arg_count, plan, plan_len,
    /// typeinfos, payload) -> tag`: a query's rows, `query` the
    /// `DeclaredQuery` the compiler wrote.
    pub table_query: FuncId,
    /// `corvid_atomic_begin(database)`, `corvid_atomic_commit()` and
    /// `corvid_atomic_rollback()`: an `atomic:` block's transaction, which
    /// the runtime holds for the table calls the block makes.
    pub table_begin: FuncId,
    pub table_commit: FuncId,
    pub table_rollback: FuncId,
    /// Set while an `atomic:` block's body is lowered, so every return
    /// lowered there, which a `?` makes, rolls the block back first.
    pub in_atomic_block: std::cell::Cell<bool>,
    /// The tables the program reaches, read from the program as checked:
    /// the declaration `corvid_register_tables` installs and each table's
    /// number in a call.
    pub tables: crate::native_tables::NativeTables,
    /// Whether this build runs table operations: every target that
    /// registers its tables before its runtime starts. A built program, a
    /// built server's route runner (which checks its tables before it
    /// listens) and a job runner do in `main`; a library does in
    /// `corvid_library_declare`, and a failing operation reaches its host
    /// as the call's status.
    pub tables_run_here: bool,
    /// Tool declarations, keyed by `DefId`. The codegen
    /// needs to know the declared signature (param types, return type)
    /// to emit a correctly-typed direct call to the `#[tool]` wrapper
    /// symbol. Cloned in from the `IrFile` the same way `ir_types` is.
    pub ir_tools: HashMap<DefId, corvid_ir::IrTool>,
    /// Cache of imported `__corvid_tool_<name>` FuncIds so
    /// repeated calls to the same tool re-use one declaration. First
    /// sight declares; later sights re-use.
    pub tool_wrapper_ids: std::cell::RefCell<HashMap<DefId, FuncId>>,
    /// Prompt declarations, keyed by `DefId`. Codegen reads
    /// each prompt's params + template + return type to emit
    /// signature-aware bridge calls.
    pub ir_prompts: HashMap<DefId, corvid_ir::IrPrompt>,
    pub prompt_pins: HashMap<Span, BTreeSet<LocalId>>,
    /// Per-agent borrow signature, populated from
    /// `IrAgent.borrow_sig` during `lower_file`. Consumed at
    /// `IrCallKind::Agent` call sites to decide per-arg whether to
    /// apply the caller-side borrow peephole: if the callee slot
    /// is `Borrowed` AND the argument expression is a bare Local,
    /// skip the pre-call retain (via `lower_expr`) AND the post-call
    /// release.
    pub agent_borrow_sigs: HashMap<DefId, Vec<corvid_ir::ParamBorrow>>,
    /// What each agent is as a function value: a function passed to a
    /// prompt is described to the model by its parameter names, and named
    /// in a durable job by its source and what it reaches, as the
    /// interpreter does.
    pub agent_function_values: HashMap<DefId, FunctionValueName>,
    /// Each agent's source hash and the declarations its body names, built
    /// once: what a lambda reaches is walked over it
    /// (`corvid_ir::function_identity`).
    pub agent_reach: HashMap<DefId, corvid_ir::Reach>,
    /// Each function value's code, with the names of its parameters: the
    /// code `callback::create` writes for a lambda or a named function
    /// used as a value. A prompt that lets its model call a function reads
    /// the names through the table built from this, by the value's code,
    /// as the interpreter reads them from the value
    /// (`docs/proposals/a-built-program-takes-any-function-for-a-prompt.md`).
    pub function_value_names: std::cell::RefCell<Vec<(FuncId, FunctionValueName)>>,
    /// That table, declared when a prompt first needs it and defined once
    /// every function is compiled (`prompt_functions::define_names_table`).
    pub function_names_table: std::cell::Cell<Option<cranelift_module::DataId>>,
    /// Per-function stack maps accumulated by
    /// `define_function_with_stack_maps` at each compile site.
    /// After `module.finish()` this is read by `emit_stack_map_table`
    /// to produce the `corvid_stack_maps` `.rodata` symbol that
    /// the cycle collector's mark walk will consult via
    /// `corvid_stack_maps_find(return_pc)`.
    ///
    /// Keyed by `FuncId` so the post-finish emission can resolve
    /// each entry's `return_pc` as `func_sym_addr + code_offset`
    /// via a function-pointer relocation.
    ///
    /// `RefCell` because destructor + trace emission paths hold
    /// `&RuntimeFuncs` (immutable) but still need to push their
    /// stack maps; the ownership-pass integration point had the
    /// same constraint with `tool_wrapper_ids`.
    pub stack_maps: std::cell::RefCell<HashMap<FuncId, Vec<(CodeOffset, u32, UserStackMap)>>>,
}

impl RuntimeFuncs {
    /// `ty` named as the program declares it, for a message: `Note`,
    /// never `struct`.
    pub fn type_name(&self, ty: &Type) -> String {
        corvid_ir::type_name_among(self.ir_types.values(), ty)
    }

    pub fn declare_variable(&self, builder: &mut FunctionBuilder, ty: clir::Type) -> Variable {
        let index = self.next_variable.get();
        self.next_variable.set(index + 1);
        let variable = Variable::from_u32(index);
        builder.declare_var(variable, ty);
        variable
    }
    /// Allocate the next unique literal symbol number.
    pub(in crate::lowering) fn next_literal_id(&self) -> u64 {
        let n = self.literal_counter.get();
        self.literal_counter.set(n + 1);
        n
    }
}

/// The runtime's side of a calc rule run in native code, and what the
/// lowering knows about the program's rules
/// (`docs/proposals/calc-refinements.md`, "Native code, in detail").
pub struct RuleFuncs {
    /// `corvid_rule_begin(slot, rule, place)` and `corvid_rule_end()`, around a
    /// rule's run.
    pub begin: FuncId,
    pub end: FuncId,
    /// `corvid_rule_step()`: one round.
    pub round: FuncId,
    /// `corvid_rule_call_enter()` and `corvid_rule_call_leave()`, around a
    /// call to a calc.
    pub call_enter: FuncId,
    pub call_leave: FuncId,
    /// `corvid_rule_refused(value, plan, plan_len, typeinfos, before, after, place)`.
    pub refused: FuncId,
    /// `corvid_register_rules(table, count)`: the program's rule entries.
    pub register: FuncId,
    /// The table of `(definition, entry)` pairs and its length, when the
    /// program has a rule (`rule_entries`).
    pub entries: Option<(cranelift_module::DataId, i64)>,
    /// `CORVID_ACTIVE_RULES`: nonzero while any rule runs.
    pub active: cranelift_module::DataId,
    /// Every function a rule can reach.
    pub reached: std::collections::HashSet<DefId>,
    /// Each rule's calc, compiled, by its definition.
    pub functions: HashMap<DefId, FuncId>,
    /// How the function being lowered counts a rule's rounds.
    pub counting: std::cell::Cell<crate::rule_rounds::Counting>,
}

/// What a prompt needs to know of one function value: its parameters'
/// names, the hash of its source text (`corvid_ir::source_hash`) and
/// whether it captures a value. The last two name it in a durable job's
/// journal (`corvid_runtime::prompt_functions::journal_name`).
#[derive(Debug, Clone)]
pub struct FunctionValueName {
    pub names: Vec<String>,
    pub source: Option<String>,
    pub captures: bool,
}

impl FunctionValueName {
    /// The JSON the runtime reads from the table of names.
    pub fn to_json(&self) -> String {
        serde_json::json!({"names": self.names, "source": self.source, "captures": self.captures}).to_string()
    }
}
