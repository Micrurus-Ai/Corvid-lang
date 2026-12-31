pub(in crate::lowering) const RETAIN_SYMBOL: &str = "corvid_retain";

/// `void corvid_release(void* payload)` — atomic refcount decrement;
/// frees the underlying block when refcount hits zero.
pub(in crate::lowering) const RELEASE_SYMBOL: &str = "corvid_release";

/// `void* corvid_string_concat(void* a, void* b)` — allocates a fresh
/// String (refcount = 1) containing `a` followed by `b`.
pub(in crate::lowering) const STRING_CONCAT_SYMBOL: &str = "corvid_string_concat";

/// `long long corvid_string_eq(void* a, void* b)` — bytewise equality.
pub(in crate::lowering) const STRING_EQ_SYMBOL: &str = "corvid_string_eq";

/// `long long corvid_string_cmp(void* a, void* b)` — bytewise compare.
pub(in crate::lowering) const STRING_CMP_SYMBOL: &str = "corvid_string_cmp";
pub(in crate::lowering) const STRING_CHAR_LEN_SYMBOL: &str = "corvid_string_char_len";
pub(in crate::lowering) const STRING_CHAR_AT_SYMBOL: &str = "corvid_string_char_at";
/// `long long corvid_text_is_blank(void* s)`: 1 when the text holds no
/// character that is not white space, the rule `not_blank` refuses.
pub(in crate::lowering) const TEXT_IS_BLANK_SYMBOL: &str = "corvid_text_is_blank";

/// `void* corvid_alloc_typed(long long payload_bytes, const corvid_typeinfo* ti)`
/// — heap-allocate an N-byte payload behind a 16-byte typed header.
/// The typed allocator collapsed the old `corvid_alloc` + `corvid_alloc_with_destructor`
/// pair: every allocation now carries a typeinfo pointer, and
/// `corvid_release` dispatches through `typeinfo->destroy_fn` (NULL
/// = no refcounted children, equivalent to the old plain-alloc case).
pub(in crate::lowering) const ALLOC_TYPED_SYMBOL: &str = "corvid_alloc_typed";

/// `void corvid_destroy_list(void* payload)` — shared runtime
/// destructor installed in every refcounted-element list type's
/// typeinfo. Walks length at offset 0 and `corvid_release`s each
/// element. Primitive-element lists leave `destroy_fn` NULL.
pub(in crate::lowering) const LIST_DESTROY_SYMBOL: &str = "corvid_destroy_list";

/// `void corvid_trace_list(void*, void(*)(void*, void*), void*)` —
/// shared runtime tracer installed in every list type's typeinfo.
/// Reads its own typeinfo's `elem_typeinfo` to decide whether to
/// walk elements (NULL = primitive elements = no-op). Codegen
/// emits it for every list; the collector's mark walk invokes it.
pub(in crate::lowering) const LIST_TRACE_SYMBOL: &str = "corvid_trace_list";
pub(in crate::lowering) const WEAK_NEW_SYMBOL: &str = "corvid_weak_new";
pub(in crate::lowering) const WEAK_UPGRADE_SYMBOL: &str = "corvid_weak_upgrade";
pub(in crate::lowering) const WEAK_CLEAR_SELF_SYMBOL: &str = "corvid_weak_clear_self";
pub(in crate::lowering) const WEAK_BOX_TYPEINFO_SYMBOL: &str = "corvid_typeinfo_WeakBox";

/// Built-in `corvid_typeinfo_String` — the runtime provides this
/// symbol in `alloc.c`. Static string literals in `.rodata` and
/// runtime-internal String allocations both reference it so the
/// codegen doesn't have to emit a stray typeinfo per compilation
/// for string-less programs.
pub(in crate::lowering) const STRING_TYPEINFO_SYMBOL: &str = "corvid_typeinfo_String";

// Entry-agent helpers (result printing, atexit). Called from the
// codegen-emitted `main`; its arguments are read by the runtime's
// `corvid_entry_argument`.

pub(in crate::lowering) const ENTRY_INIT_SYMBOL: &str = "corvid_init";
pub(in crate::lowering) const STRING_FROM_CSTR_SYMBOL: &str = "corvid_string_from_cstr";
pub(in crate::lowering) const PRINT_I64_SYMBOL: &str = "corvid_print_i64";
pub(in crate::lowering) const PRINT_BOOL_SYMBOL: &str = "corvid_print_bool";
pub(in crate::lowering) const PRINT_F64_SYMBOL: &str = "corvid_print_f64";
pub(in crate::lowering) const PRINT_STRING_SYMBOL: &str = "corvid_print_string";
pub(in crate::lowering) const BENCH_SERVER_ENABLED_SYMBOL: &str = "corvid_bench_server_enabled";
pub(in crate::lowering) const BENCH_NEXT_TRIAL_SYMBOL: &str = "corvid_bench_next_trial";
pub(in crate::lowering) const BENCH_FINISH_TRIAL_SYMBOL: &str = "corvid_bench_finish_trial";

// Async tool dispatch bridge. Signature in Rust:

// Live host-registered tool dispatch (library targets only): the
// cdylib/staticlib calls these instead of a link-time
// `__corvid_tool_<name>` symbol. A host registers the implementation at
// load via `corvid_register_tool` (or a linked `#[tool]` lib
// self-registers at `corvid_runtime_init`).

// Scalar-to-String stringification helpers. Used by the
// Cranelift codegen for `IrCallKind::Prompt` lowering when a
// non-String argument is interpolated into a prompt template. Each
// returns a refcount-1 Corvid String the caller must release.
pub(in crate::lowering) const STRING_FROM_INT_SYMBOL: &str = "corvid_string_from_int";
pub(in crate::lowering) const STRING_FROM_BOOL_SYMBOL: &str = "corvid_string_from_bool";
pub(in crate::lowering) const STRING_FROM_FLOAT_SYMBOL: &str = "corvid_string_from_float";

// Typed prompt-dispatch bridges. One per return type;
// each takes 4 CorvidString args (prompt name, signature, rendered
// template, model) and returns the typed value. Built-in
// retry-with-validation + function-signature context — see the
// Rust-side implementations in `corvid-runtime::ffi_bridge`.
/// Typed prompt-dispatch bridge for `Struct` returns. Two extra
/// args versus the scalar bridges:
///   8: schema_json (CorvidString) — the codegen-built JSON Schema
///      describing the expected response shape.
///   9: decoder (function pointer) — `extern "C" fn(CorvidString) -> i64`
///      generated per struct type by `lowering::struct_decode`.
/// Returns the heap-allocated struct pointer (i64) on success;
/// the bridge panics on max-retries-exhausted.
pub(in crate::lowering) const PROMPT_CALL_TYPED_SYMBOL: &str = "corvid_prompt_call_typed";

/// `corvid_prompt_stream_open(prompt, rendered, model, arg types, argc,
/// args, temperature, top_p, max_tokens, prompt max_tokens, confidence
/// floor, declared confidence, cache prefix,
/// message roles, message count, messages, history argument, context
/// windows, schema, item plan, plan length, typeinfos, image parameters)
/// -> Stream`: opens a streamed prompt's answer.
pub(in crate::lowering) const PROMPT_STREAM_OPEN_SYMBOL: &str = "corvid_prompt_stream_open";

/// `corvid_stream_of_answer(prompt, answer, confidence, tokens, prompt
/// max_tokens, confidence floor) -> Stream`: a stream of one item, an
/// answer the prompt call already has whole.
pub(in crate::lowering) const STREAM_OF_ANSWER_SYMBOL: &str = "corvid_stream_of_answer";

/// `corvid_stream_of_items(prompt, list, counted, confidence, tokens,
/// prompt max_tokens, confidence floor) -> Stream`: a stream of the items
/// of a typed stream the prompt call answered whole.
pub(in crate::lowering) const STREAM_OF_ITEMS_SYMBOL: &str = "corvid_stream_of_items";

/// `corvid_stream_next(stream, item) -> i64`: 1 with the stream's next
/// item written to `item`, 0 when the stream has ended.
pub(in crate::lowering) const STREAM_NEXT_SYMBOL: &str = "corvid_stream_next";

/// `corvid_prompt_rollout_variant(prompt, variant, baseline, percent) ->
/// i64`: 1 when a `rollout` chose its variant for this call, 0 for the
/// baseline; the runtime records the choice.
pub(in crate::lowering) const PROMPT_ROLLOUT_VARIANT_SYMBOL: &str = "corvid_prompt_rollout_variant";

/// `corvid_prompt_images_in_text(argument) -> String`: what stands in a
/// prompt's text for an argument that holds images, an `Option` or a list.
pub(in crate::lowering) const PROMPT_IMAGES_IN_TEXT_SYMBOL: &str = "corvid_prompt_images_in_text";

/// `corvid_prompt_images_count(argument) -> i64`: how many it sends.
pub(in crate::lowering) const PROMPT_IMAGES_COUNT_SYMBOL: &str = "corvid_prompt_images_count";

/// `corvid_prompt_select_by_requirements(prompt, capability,
/// output_format, rendered, max_tokens, images) -> String`: the cheapest
/// model that meets a prompt's requirements, each counting the prompt's
/// images at its own ceiling; the runtime records the selection.
pub(in crate::lowering) const PROMPT_SELECT_BY_REQUIREMENTS_SYMBOL: &str = "corvid_prompt_select_by_requirements";

pub(in crate::lowering) const CITATION_CHECK_SYMBOL: &str =
    "corvid_citation_check";
pub(in crate::lowering) const APPROVE_SYNC_SYMBOL: &str = "corvid_approve_sync";
pub(in crate::lowering) const TRACE_RUN_STARTED_SYMBOL: &str = "corvid_trace_run_started";
pub(in crate::lowering) const TRACE_RUN_COMPLETED_JSON_SYMBOL: &str = "corvid_trace_run_completed_json";

// Runtime bridge init/shutdown called from `corvid_init`
// at the start of codegen-emitted `main` when the program uses any
// tool/prompt/approve construct. Tool-free programs skip these
// calls to preserve startup benchmark numbers.
pub(in crate::lowering) const RUNTIME_INIT_SYMBOL: &str = "corvid_runtime_init";
pub(in crate::lowering) const RUNTIME_SHUTDOWN_SYMBOL: &str = "corvid_runtime_shutdown";
pub(in crate::lowering) const RUNTIME_EMBED_INIT_SYMBOL: &str = "corvid_runtime_embed_init_default";
/// One call at a time into a library (library failures LF-0).
pub(in crate::lowering) const LIBRARY_ENTER_SYMBOL: &str = "corvid_library_enter";
pub(in crate::lowering) const LIBRARY_LEAVE_SYMBOL: &str = "corvid_library_leave";
/// 1 when a failure ended the call and its host reads it as a status (LF-1).
pub(in crate::lowering) const LIBRARY_FAILED_SYMBOL: &str = "corvid_library_failed";
/// Holds a failed integer operation in a library (LF-3).
pub(in crate::lowering) const LIBRARY_ARITHMETIC_FAILED_SYMBOL: &str = "corvid_library_arithmetic_failed";
/// Holds a list index out of bounds in a library (LF-3b).
pub(in crate::lowering) const LIBRARY_INDEX_FAILED_SYMBOL: &str = "corvid_library_index_failed";
pub(in crate::lowering) const SLEEP_MS_SYMBOL: &str = "corvid_sleep_ms";
pub(in crate::lowering) const STRING_INTO_CSTR_SYMBOL: &str = "corvid_string_into_cstr";
pub(in crate::lowering) const BEGIN_DIRECT_OBSERVATION_SYMBOL: &str =
    "corvid_begin_direct_observation";
pub(in crate::lowering) const FINISH_DIRECT_OBSERVATION_SYMBOL: &str =
    "corvid_finish_direct_observation";
pub(in crate::lowering) const GROUNDED_CAPTURE_STRING_HANDLE_SYMBOL: &str =
    "corvid_grounded_capture_string_handle";
pub(in crate::lowering) const GROUNDED_ATTEST_INT_SYMBOL: &str = "corvid_grounded_attest_int";
pub(in crate::lowering) const GROUNDED_ATTEST_BOOL_SYMBOL: &str = "corvid_grounded_attest_bool";
pub(in crate::lowering) const GROUNDED_ATTEST_FLOAT_SYMBOL: &str = "corvid_grounded_attest_float";
pub(in crate::lowering) const GROUNDED_ATTEST_STRING_SYMBOL: &str = "corvid_grounded_attest_string";
/// Attach a `Grounded<Struct>` attestation by the struct's heap
/// pointer. Same `pointer_attestations` map the string variant
/// uses, just keyed by the raw struct pointer rather than a
/// CorvidString descriptor pointer.
pub(in crate::lowering) const GROUNDED_ATTEST_STRUCT_SYMBOL: &str = "corvid_grounded_attest_struct";

pub(in crate::lowering) const OVERFLOW_HANDLER_SYMBOL: &str = "corvid_runtime_fail";
