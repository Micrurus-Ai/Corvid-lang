use corvid_abi::{
    descriptor_from_embedded_section, descriptor_to_embedded_bytes, emit_catalog_abi,
    read_embedded_section_from_library, CorvidAbi, EmitOptions,
};
use corvid_codegen_cl::{build_library_to_disk_with, BuildTarget, BuiltFor};
use corvid_resolve::resolve;
use corvid_runtime::approver_bridge::{
    CorvidApproverLoadStatus, CorvidPredicateResult, CorvidPredicateStatus,
};
use corvid_runtime::{
    CorvidAgentHandle, CorvidApprovalDecision, CorvidApprovalRequired, CorvidCallStatus,
    CorvidFindAgentsResult, CorvidFindAgentsStatus, CorvidPreFlightStatus,
};
use corvid_syntax::{lex, parse_file};
use corvid_types::{typecheck, EffectRegistry};
use libloading::Library;
use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;
use std::sync::Mutex;
use tempfile::TempDir;

/// Self-trial round 4 (Gap B): each test in this file spawns
/// `cargo build` to produce a fresh cdylib AND mutates the
/// process-global C-ABI tool / approver registries via the loaded
/// library. Under default `cargo test` parallelism the test binary
/// runs N tests concurrently — multiple `cargo build` invocations
/// race on the shared `target/` lock + the embedded-descriptor
/// emission, AND multiple cdylibs simultaneously mutate the same
/// global registries. The failure shape is "1 to N tests fail
/// non-deterministically per workspace run."
///
/// Each test takes `BUILD_LOCK` as its first statement to
/// serialize the cargo-build + global-registry path. Tests still
/// run in their own threads; the lock just keeps the cdylib-build
/// + load + interaction body atomic per-test. Re-running
/// `cargo test -p corvid-runtime --test cdylib_catalog` (no
/// `--test-threads=1`) is now reliable.
static BUILD_LOCK: Mutex<()> = Mutex::new(());

const CATALOG_SRC: &str = r#"
tool echo_string(value: String) -> String dangerous

prompt classify_prompt(text: String) -> String:
    """Classify the sentiment of {text}. Reply with positive, negative, or neutral."""

@budget($0.25)
pub extern "c"
agent classify(text: String) -> String:
    return classify_prompt(text)

agent helper_wrap(values: List<String>) -> String:
    return "wrapped"

pub extern "c"
agent call_helper(text: String) -> String:
    return helper_wrap([text])

pub extern "c"
agent maybe_dangerous(flag: Bool, value: String) -> String:
    if flag:
        approve EchoString(value)
        return echo_string(value)
    return "skipped"
"#;

struct BuiltLibrary {
    _temp: TempDir,
    path: PathBuf,
    expected_descriptor: CorvidAbi,
}

fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

fn build_catalog_library() -> BuiltLibrary {
    build_library_from(CATALOG_SRC)
}

/// A library built from `source`, as [`build_catalog_library`] builds the
/// shared one.
fn build_library_from(source: &'static str) -> BuiltLibrary {
    // Its host starts it with test switches set.
    build_library_made_for(source, BuiltFor::for_tests())
}

fn build_library_made_for(source: &'static str, built_for: BuiltFor) -> BuiltLibrary {
    let tokens = lex(source).expect("lex");
    let (file, parse_errors) = parse_file(&tokens);
    assert!(parse_errors.is_empty(), "parse errors: {parse_errors:?}");
    let resolved = resolve(&file);
    assert!(
        resolved.errors.is_empty(),
        "resolve errors: {:?}",
        resolved.errors
    );
    let checked = typecheck(&file, &resolved);
    assert!(
        checked.errors.is_empty(),
        "type errors: {:?}",
        checked.errors
    );
    let effect_decls = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Effect(effect) => Some(effect.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let registry = EffectRegistry::from_decls(&effect_decls);
    let ir = corvid_ir::lower(&file, &resolved, &checked);
    let descriptor = emit_catalog_abi(
        &file,
        &resolved,
        &checked,
        &ir,
        &registry,
        &EmitOptions {
            source_path: "examples/shared_library_catalog/src/classify.cor",
            source_text: source,
            compiler_version: "0.6.0-phase22",
            generated_at: "1970-01-01T00:00:00Z",
        },
    );
    let embedded = descriptor_to_embedded_bytes(&descriptor).expect("embed descriptor");

    let tmp = tempfile::tempdir().expect("tempdir");
    let requested = tmp.path().join("catalog_demo");
    let path = build_library_to_disk_with(
        &ir,
        "catalog_demo",
        &requested,
        BuildTarget::Cdylib,
        &[test_tools_lib_path().as_path()],
        Some(embedded.as_slice()),
        None,
        built_for,
    )
    .expect("build cdylib");

    BuiltLibrary {
        _temp: tmp,
        path,
        expected_descriptor: descriptor,
    }
}

fn load_string(ptr: *const c_char) -> String {
    unsafe { CStr::from_ptr(ptr).to_str().expect("utf8").to_owned() }
}

unsafe extern "C" fn reject_approver(
    _request: *const CorvidApprovalRequired,
    _user_data: *mut std::ffi::c_void,
) -> i32 {
    CorvidApprovalDecision::Reject as i32
}

/// `CorvidToolFn` signature is `(args_json, args_len, user_data) -> *mut
/// c_char`. The runtime registry dispatch for `tool echo_string(value:
/// String) -> String` calls this with `args_json = b"[\"vip\"]"` and
/// expects a JSON-encoded `String` result back. Parsing the inner string
/// out of the outer JSON array and re-emitting it as a CString gives
/// echo semantics: the runtime parses the returned `"vip"` as a JSON
/// string `vip`, which the agent forwards as its own String return.
///
/// Hand-written host callbacks are how cdylib builds bridge tool calls
/// to host code after the target-conditional dispatch swap (commit
/// `dfd98eb`) — the previous direct-dispatch path through
/// `__corvid_tool_json_echo_string` got dead-stripped by GNU ld, so
/// the runtime now routes every tool call through `corvid_register_tool`
/// and the host MUST register a callback before invoking any agent
/// that reaches the tool. Same architectural shape as the C-host echo
/// stub in `examples/shared_library_catalog/host_c/host.c` and the
/// `echo_first_string_arg` helper in
/// `crates/corvid-codegen-cl/tests/cdylib_emission.rs`.
unsafe extern "C" fn host_echo_string_arg(
    args_json: *const c_char,
    args_len: usize,
    _user_data: *mut std::ffi::c_void,
) -> *mut c_char {
    let bytes = std::slice::from_raw_parts(args_json as *const u8, args_len);
    if bytes.len() < 2 || bytes[0] != b'[' || bytes[bytes.len() - 1] != b']' {
        return std::ptr::null_mut();
    }
    let inner = bytes[1..bytes.len() - 1].to_vec();
    match CString::new(inner) {
        Ok(cstr) => cstr.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

type CorvidToolFn = unsafe extern "C" fn(
    args_json: *const c_char,
    args_len: usize,
    user_data: *mut std::ffi::c_void,
) -> *mut c_char;

/// Resolve `corvid_register_tool` from a loaded cdylib and register the
/// `host_echo_string_arg` callback for the `echo_string` tool. Tests
/// that reach the `return echo_string(value)` line of
/// `maybe_dangerous` (i.e. invoke it with `flag=true` AND get past the
/// approval gate) MUST call this before the invocation — otherwise the
/// runtime panics at `catalog_c_api/tool_bridge.rs:179` with `corvid
/// tool 'echo_string' is not registered`, and because the panic
/// originates inside a C-ABI callback the unwind aborts the test
/// binary instead of failing just the one test.
unsafe fn register_echo_string_callback(lib: &Library) {
    let register_tool: libloading::Symbol<
        unsafe extern "C" fn(
            *const c_char,
            Option<CorvidToolFn>,
            *mut std::ffi::c_void,
        ),
    > = lib
        .get(b"corvid_register_tool")
        .expect("resolve corvid_register_tool");
    let tool_name = CString::new("echo_string").unwrap();
    register_tool(
        tool_name.as_ptr(),
        Some(host_echo_string_arg),
        std::ptr::null_mut(),
    );
}

fn write_approver_source(dir: &TempDir, source: &str) -> PathBuf {
    let path = dir.path().join("approver.cor");
    std::fs::write(&path, source).expect("write approver source");
    path
}

#[test]
fn embedded_section_roundtrips_from_built_library() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    let section = read_embedded_section_from_library(&built.path).expect("read embedded section");
    let decoded = descriptor_from_embedded_section(&section).expect("decode descriptor");
    assert_eq!(decoded, built.expected_descriptor);
}

#[test]
fn two_builds_of_same_source_produce_identical_embedded_descriptor_sections() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let left =
        read_embedded_section_from_library(&build_catalog_library().path).expect("left section");
    let right =
        read_embedded_section_from_library(&build_catalog_library().path).expect("right section");
    assert_eq!(left.json, right.json);
    assert_eq!(left.sha256, right.sha256);
}

#[test]
fn corvid_abi_verify_matches_and_rejects_one_bit_flip() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let verify: libloading::Symbol<unsafe extern "C" fn(*const u8) -> i32> = lib
            .get(b"corvid_abi_verify")
            .expect("resolve corvid_abi_verify");
        let section = read_embedded_section_from_library(&built.path).expect("embedded");
        assert_eq!(verify(section.sha256.as_ptr()), 1);
        let mut flipped = section.sha256;
        flipped[0] ^= 0x01;
        assert_eq!(verify(flipped.as_ptr()), 0);
        std::mem::forget(lib);
    }
}

#[test]
fn corvid_list_agents_lists_declaration_order_and_introspection_entries() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let list: libloading::Symbol<unsafe extern "C" fn(*mut CorvidAgentHandle, usize) -> usize> =
            lib.get(b"corvid_list_agents")
                .expect("resolve corvid_list_agents");

        let total = list(std::ptr::null_mut(), 0);
        assert!(total >= 10, "expected user agents + introspection entries");

        let mut handles = vec![
            CorvidAgentHandle {
                name: std::ptr::null(),
                symbol: std::ptr::null(),
                source_file: std::ptr::null(),
                source_line: 0,
                trust_tier: 0,
                cost_bound_usd: 0.0,
                reversible: 0,
                latency_instant: 0,
                replayable: 0,
                deterministic: 0,
                dangerous: 0,
                pub_extern_c: 0,
                requires_approval: 0,
                grounded_source_count: 0,
                param_count: 0,
            };
            total
        ];
        let copied = list(handles.as_mut_ptr(), handles.len());
        assert_eq!(copied, total);

        let names = handles
            .iter()
            .map(|handle| load_string(handle.name))
            .collect::<Vec<_>>();
        assert_eq!(names[0], "__corvid_abi_descriptor_json");
        assert_eq!(names[1], "__corvid_abi_verify");
        assert_eq!(names[2], "__corvid_list_agents");
        assert_eq!(names[3], "__corvid_find_agents_where");
        assert!(names.contains(&"classify".to_string()));
        let classify = handles
            .iter()
            .find(|handle| load_string(handle.name) == "classify")
            .expect("classify handle");
        assert_eq!(classify.source_line, 9);

        let list_agents = handles
            .iter()
            .find(|handle| load_string(handle.name) == "__corvid_list_agents")
            .expect("list-agents handle");
        assert_eq!(list_agents.trust_tier, 0);
        assert_eq!(list_agents.cost_bound_usd, 0.0);
        assert_eq!(list_agents.reversible, 1);
        std::mem::forget(lib);
    }
}

#[test]
fn corvid_pre_flight_validates_args_and_rejects_unsupported_sigs_without_dispatching() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        std::env::remove_var("CORVID_TEST_MOCK_LLM");
        std::env::remove_var("CORVID_TEST_MOCK_LLM_REPLIES");
        std::env::set_var("CORVID_MODEL", "mock-1");

        let lib = Library::new(&built.path).expect("load library");
        let preflight: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
            ) -> corvid_runtime::CorvidPreFlight,
        > = lib
            .get(b"corvid_pre_flight")
            .expect("resolve corvid_pre_flight");

        let classify = CString::new("classify").unwrap();
        let ok_args = CString::new("[\"great service\"]").unwrap();
        let ok = preflight(
            classify.as_ptr(),
            ok_args.as_ptr(),
            ok_args.as_bytes().len(),
        );
        assert_eq!(ok.status, CorvidPreFlightStatus::Ok);
        assert_eq!(ok.requires_approval, 0);
        assert!(!ok.effect_row_json.is_null());

        let wrong_arity = CString::new("[]").unwrap();
        let arity = preflight(
            classify.as_ptr(),
            wrong_arity.as_ptr(),
            wrong_arity.as_bytes().len(),
        );
        assert_eq!(arity.status, CorvidPreFlightStatus::BadArgs);
        assert!(load_string(arity.bad_args_message).contains("arity mismatch"));

        let wrong_type = CString::new("[42]").unwrap();
        let bad_type = preflight(
            classify.as_ptr(),
            wrong_type.as_ptr(),
            wrong_type.as_bytes().len(),
        );
        assert_eq!(bad_type.status, CorvidPreFlightStatus::BadArgs);

        let helper = CString::new("helper_wrap").unwrap();
        let helper_args = CString::new("[[\"a\"]]").unwrap();
        let unsupported = preflight(
            helper.as_ptr(),
            helper_args.as_ptr(),
            helper_args.as_bytes().len(),
        );
        assert_eq!(unsupported.status, CorvidPreFlightStatus::UnsupportedSig);
        std::mem::forget(lib);
    }
}

#[test]
fn corvid_call_agent_handles_happy_path_bad_args_and_approval_flow() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        std::env::set_var("CORVID_MODEL", "mock-1");
        std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
        std::env::set_var(
            "CORVID_TEST_MOCK_LLM_REPLIES",
            "{\"classify_prompt\":\"positive\"}",
        );

        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib
            .get(b"corvid_call_agent")
            .expect("resolve corvid_call_agent");
        let register: libloading::Symbol<
            unsafe extern "C" fn(
                Option<
                    unsafe extern "C" fn(
                        *const CorvidApprovalRequired,
                        *mut std::ffi::c_void,
                    ) -> i32,
                >,
                *mut std::ffi::c_void,
            ),
        > = lib
            .get(b"corvid_register_approver")
            .expect("resolve corvid_register_approver");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib
            .get(b"corvid_free_result")
            .expect("resolve corvid_free_result");

        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut observation = 0u64;
        let mut approval = CorvidApprovalRequired {
            site_name: std::ptr::null(),
            predicate_json: std::ptr::null(),
            args_json: std::ptr::null(),
            rationale_prompt: std::ptr::null(),
        };

        let classify = CString::new("classify").unwrap();
        let ok_args = CString::new("[\"great service\"]").unwrap();
        let status = call_agent(
            classify.as_ptr(),
            ok_args.as_ptr(),
            ok_args.as_bytes().len(),
            &mut result,
            &mut result_len,
            &mut observation,
            &mut approval,
        );
        assert_eq!(status, CorvidCallStatus::Ok);
        assert_eq!(result_len, "\"positive\"".len());
        assert_ne!(observation, 0);
        let result_json = CStr::from_ptr(result).to_str().unwrap().to_owned();
        free_result(result);
        assert_eq!(result_json, "\"positive\"");

        let bad_args = CString::new("[]").unwrap();
        let status = call_agent(
            classify.as_ptr(),
            bad_args.as_ptr(),
            bad_args.as_bytes().len(),
            &mut std::ptr::null_mut(),
            &mut result_len,
            std::ptr::null_mut(),
            &mut approval,
        );
        assert_eq!(status, CorvidCallStatus::BadArgs);

        let dangerous = CString::new("maybe_dangerous").unwrap();
        let dangerous_args = CString::new("[true,\"vip\"]").unwrap();
        register(None, std::ptr::null_mut());
        let status = call_agent(
            dangerous.as_ptr(),
            dangerous_args.as_ptr(),
            dangerous_args.as_bytes().len(),
            &mut std::ptr::null_mut(),
            &mut result_len,
            std::ptr::null_mut(),
            &mut approval,
        );
        assert_eq!(status, CorvidCallStatus::ApprovalRequired);
        assert_eq!(load_string(approval.site_name), "EchoString");

        register(Some(reject_approver), std::ptr::null_mut());
        let status = call_agent(
            dangerous.as_ptr(),
            dangerous_args.as_ptr(),
            dangerous_args.as_bytes().len(),
            &mut std::ptr::null_mut(),
            &mut result_len,
            std::ptr::null_mut(),
            &mut approval,
        );
        assert_eq!(status, CorvidCallStatus::ApprovalRequired);

        register(None, std::ptr::null_mut());
        std::mem::forget(lib);
    }
}

#[test]
fn corvid_mark_preapproved_request_allows_direct_dangerous_call_without_callback() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        let mark_preapproved: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *const c_char, usize) -> bool,
        > = lib
            .get(b"corvid_mark_preapproved_request")
            .expect("resolve corvid_mark_preapproved_request");
        let direct: libloading::Symbol<
            unsafe extern "C" fn(bool, *const c_char, *mut u64) -> *const c_char,
        > = lib
            .get(b"maybe_dangerous")
            .expect("resolve maybe_dangerous");
        let free_string: libloading::Symbol<unsafe extern "C" fn(*const c_char)> = lib
            .get(b"corvid_free_string")
            .expect("resolve corvid_free_string");

        let label = CString::new("EchoString").unwrap();
        let approval_args = CString::new("[\"vip\"]").unwrap();
        assert!(mark_preapproved(
            label.as_ptr(),
            approval_args.as_ptr(),
            approval_args.as_bytes().len(),
        ));

        let input = CString::new("vip").unwrap();
        let mut observation = 0u64;
        let output = direct(true, input.as_ptr(), &mut observation as *mut u64);
        assert_ne!(observation, 0);
        let output_text = CStr::from_ptr(output).to_str().unwrap().to_owned();
        free_string(output);
        assert_eq!(output_text, "vip");

        let bad_args = CString::new("{\"not\":\"an array\"}").unwrap();
        assert!(!mark_preapproved(
            label.as_ptr(),
            bad_args.as_ptr(),
            bad_args.as_bytes().len(),
        ));

        std::mem::forget(lib);
    }
}

#[test]
fn corvid_find_agents_where_filters_in_live_catalog_order() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let list: libloading::Symbol<unsafe extern "C" fn(*mut CorvidAgentHandle, usize) -> usize> =
            lib.get(b"corvid_list_agents")
                .expect("resolve corvid_list_agents");
        let find: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, usize, *mut usize, usize) -> CorvidFindAgentsResult,
        > = lib
            .get(b"corvid_find_agents_where")
            .expect("resolve corvid_find_agents_where");

        let total = list(std::ptr::null_mut(), 0);
        let mut handles = vec![
            CorvidAgentHandle {
                name: std::ptr::null(),
                symbol: std::ptr::null(),
                source_file: std::ptr::null(),
                source_line: 0,
                trust_tier: 0,
                cost_bound_usd: 0.0,
                reversible: 0,
                latency_instant: 0,
                replayable: 0,
                deterministic: 0,
                dangerous: 0,
                pub_extern_c: 0,
                requires_approval: 0,
                grounded_source_count: 0,
                param_count: 0,
            };
            total
        ];
        list(handles.as_mut_ptr(), handles.len());

        let filter = CString::new(
            r#"{"all":[{"dim":"trust_tier","op":"le","value":"autonomous"},{"dim":"dangerous","op":"eq","value":false}]}"#,
        )
        .unwrap();
        let mut indices = vec![usize::MAX; total];
        let outcome = find(
            filter.as_ptr(),
            filter.as_bytes().len(),
            indices.as_mut_ptr(),
            indices.len(),
        );
        assert_eq!(outcome.status, CorvidFindAgentsStatus::Ok);
        assert!(outcome.matched_count > 0);
        let names = indices[..outcome.matched_count]
            .iter()
            .map(|idx| load_string(handles[*idx].name))
            .collect::<Vec<_>>();
        assert!(names.contains(&"classify".to_string()));
        assert!(!names.contains(&"maybe_dangerous".to_string()));

        let bad_filter = CString::new(r#"{"dim":"dangerous","op":"le","value":true}"#).unwrap();
        let bad = find(
            bad_filter.as_ptr(),
            bad_filter.as_bytes().len(),
            indices.as_mut_ptr(),
            indices.len(),
        );
        assert_eq!(bad.status, CorvidFindAgentsStatus::OpMismatch);
        assert!(!bad.error_message.is_null());

        let missing_filter =
            CString::new(r#"{"dim":"does_not_exist","op":"eq","value":true}"#).unwrap();
        let missing = find(
            missing_filter.as_ptr(),
            missing_filter.as_bytes().len(),
            indices.as_mut_ptr(),
            indices.len(),
        );
        assert_eq!(missing.status, CorvidFindAgentsStatus::UnknownDimension);
        assert!(!missing.error_message.is_null());
        std::mem::forget(lib);
    }
}

#[test]
fn corvid_source_approver_registration_and_predicate_eval_work() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    let approver_path = write_approver_source(
        &built._temp,
        r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if site.label == "EchoString":
        return ApprovalDecision(true, "approved")
    return ApprovalDecision(false, "rejected")
"#,
    );
    unsafe {
        std::env::set_var("CORVID_MODEL", "mock-1");
        std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
        std::env::set_var(
            "CORVID_TEST_MOCK_LLM_REPLIES",
            "{\"classify_prompt\":\"positive\"}",
        );

        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        let register_source: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, f64, *mut *mut c_char) -> CorvidApproverLoadStatus,
        > = lib
            .get(b"corvid_register_approver_from_source")
            .expect("resolve corvid_register_approver_from_source");
        let clear_source: libloading::Symbol<unsafe extern "C" fn()> = lib
            .get(b"corvid_clear_approver")
            .expect("resolve corvid_clear_approver");
        let predicate_json: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *mut usize) -> *const c_char,
        > = lib
            .get(b"corvid_approval_predicate_json")
            .expect("resolve corvid_approval_predicate_json");
        let predicate_eval: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *const c_char, usize) -> CorvidPredicateResult,
        > = lib
            .get(b"corvid_evaluate_approval_predicate")
            .expect("resolve corvid_evaluate_approval_predicate");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib
            .get(b"corvid_call_agent")
            .expect("resolve corvid_call_agent");
        let list_agents: libloading::Symbol<
            unsafe extern "C" fn(*mut CorvidAgentHandle, usize) -> usize,
        > = lib
            .get(b"corvid_list_agents")
            .expect("resolve corvid_list_agents");
        let signature_json: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *mut usize) -> *const c_char,
        > = lib
            .get(b"corvid_agent_signature_json")
            .expect("resolve corvid_agent_signature_json");
        let verify: libloading::Symbol<unsafe extern "C" fn(*const u8) -> i32> = lib
            .get(b"corvid_abi_verify")
            .expect("resolve corvid_abi_verify");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib
            .get(b"corvid_free_result")
            .expect("resolve corvid_free_result");

        let baseline_count = list_agents(std::ptr::null_mut(), 0);
        let approver_path_c = CString::new(approver_path.to_string_lossy().to_string()).unwrap();
        let mut error = std::ptr::null_mut();
        let status = register_source(approver_path_c.as_ptr(), 1.0, &mut error);
        assert_eq!(status, CorvidApproverLoadStatus::Ok);
        assert!(error.is_null());

        let with_approver_count = list_agents(std::ptr::null_mut(), 0);
        assert_eq!(with_approver_count, baseline_count + 1);
        let mut handles = vec![
            CorvidAgentHandle {
                name: std::ptr::null(),
                symbol: std::ptr::null(),
                source_file: std::ptr::null(),
                source_line: 0,
                trust_tier: 0,
                cost_bound_usd: 0.0,
                reversible: 0,
                latency_instant: 0,
                replayable: 0,
                deterministic: 0,
                dangerous: 0,
                pub_extern_c: 0,
                requires_approval: 0,
                grounded_source_count: 0,
                param_count: 0,
            };
            with_approver_count
        ];
        let copied = list_agents(handles.as_mut_ptr(), handles.len());
        assert_eq!(copied, with_approver_count);
        let overlay_index = handles
            .iter()
            .position(|handle| load_string(handle.name) == "__corvid_approver")
            .expect("overlay approver present");
        assert_eq!(overlay_index, 7);
        assert_eq!(
            load_string(handles[overlay_index].symbol),
            "__corvid_approver"
        );
        assert_eq!(handles[overlay_index].trust_tier, 0);
        assert_eq!(handles[overlay_index].dangerous, 0);
        assert_eq!(handles[overlay_index].pub_extern_c, 0);
        assert_eq!(handles[overlay_index].requires_approval, 0);
        assert_eq!(handles[overlay_index].param_count, 3);

        let approver_name = CString::new("__corvid_approver").unwrap();
        let mut sig_len = 0usize;
        let sig_ptr = signature_json(approver_name.as_ptr(), &mut sig_len);
        assert!(!sig_ptr.is_null());
        let sig_text = CStr::from_ptr(sig_ptr).to_str().unwrap();
        let sig: corvid_abi::AbiAgent = serde_json::from_str(sig_text).expect("approver abi json");
        assert_eq!(sig.name, "__corvid_approver");
        assert_eq!(sig.symbol, "__corvid_approver");
        assert!(sig_len > 0);

        let section = read_embedded_section_from_library(&built.path).expect("embedded");
        assert_eq!(verify(section.sha256.as_ptr()), 1);

        let label = CString::new("EchoString").unwrap();
        let mut json_len = 0usize;
        let predicate = predicate_json(label.as_ptr(), &mut json_len);
        assert!(!predicate.is_null());
        let predicate_text = CStr::from_ptr(predicate).to_str().unwrap();
        assert!(predicate_text.contains("\"requires_approval\""));
        assert!(json_len > 0);

        let args = CString::new("[\"vip\"]").unwrap();
        let eval = predicate_eval(label.as_ptr(), args.as_ptr(), args.as_bytes().len());
        assert_eq!(eval.status, CorvidPredicateStatus::Ok);
        assert_eq!(eval.requires_approval, 1);

        let dangerous = CString::new("maybe_dangerous").unwrap();
        let dangerous_args = CString::new("[true,\"vip\"]").unwrap();
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut observation = 0u64;
        let mut approval = CorvidApprovalRequired {
            site_name: std::ptr::null(),
            predicate_json: std::ptr::null(),
            args_json: std::ptr::null(),
            rationale_prompt: std::ptr::null(),
        };
        let call_status = call_agent(
            dangerous.as_ptr(),
            dangerous_args.as_ptr(),
            dangerous_args.as_bytes().len(),
            &mut result,
            &mut result_len,
            &mut observation,
            &mut approval,
        );
        assert_eq!(call_status, CorvidCallStatus::Ok);
        assert_ne!(observation, 0);
        let approved_json = CStr::from_ptr(result).to_str().unwrap().to_owned();
        free_result(result);
        assert_eq!(approved_json, "\"vip\"");

        let direct_status = call_agent(
            approver_name.as_ptr(),
            dangerous_args.as_ptr(),
            dangerous_args.as_bytes().len(),
            &mut std::ptr::null_mut(),
            &mut result_len,
            std::ptr::null_mut(),
            &mut approval,
        );
        assert_eq!(direct_status, CorvidCallStatus::UnsupportedSig);

        let replacement_path = write_approver_source(
            &built._temp,
            r#"
@replayable
@deterministic
@budget($0.25)
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(true, "replacement")
"#,
        );
        let replacement_c = CString::new(replacement_path.to_string_lossy().to_string()).unwrap();
        let status = register_source(replacement_c.as_ptr(), 1.0, &mut error);
        assert_eq!(status, CorvidApproverLoadStatus::Ok);
        let recounted = list_agents(std::ptr::null_mut(), 0);
        assert_eq!(recounted, baseline_count + 1);
        let mut replaced = vec![handles[0]; recounted];
        let _ = list_agents(replaced.as_mut_ptr(), replaced.len());
        let replaced_handle = replaced
            .iter()
            .find(|handle| load_string(handle.name) == "__corvid_approver")
            .expect("replaced approver");
        assert_eq!(replaced_handle.cost_bound_usd, 0.25);
        assert_eq!(replaced_handle.replayable, 1);
        assert_eq!(replaced_handle.deterministic, 1);

        clear_source();
        let cleared_count = list_agents(std::ptr::null_mut(), 0);
        assert_eq!(cleared_count, baseline_count);
        let null_sig = signature_json(approver_name.as_ptr(), &mut sig_len);
        assert!(null_sig.is_null());
        std::mem::forget(lib);
    }
}

/// Approvers OA-2 in a library: a per-site agent is checked, when it
/// loads, against the approval it decides, `approve EchoString(value)`,
/// whose argument is `value: String`. One that matches decides that
/// approval; one with a different argument, or for an approval the library
/// never asks for, is refused by name.
#[test]
fn a_per_site_approver_is_checked_against_the_librarys_approvals() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        let register_source: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, f64, *mut *mut c_char) -> CorvidApproverLoadStatus,
        > = lib.get(b"corvid_register_approver_from_source").expect("resolve register");
        let clear_source: libloading::Symbol<unsafe extern "C" fn()> =
            lib.get(b"corvid_clear_approver").expect("resolve clear");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> =
            lib.get(b"corvid_free_result").expect("resolve corvid_free_result");
        let register = |source: &str| -> (CorvidApproverLoadStatus, String) {
            let path = write_approver_source(&built._temp, source);
            let path_c = CString::new(path.to_string_lossy().to_string()).unwrap();
            let mut error = std::ptr::null_mut();
            let status = register_source(path_c.as_ptr(), 1.0, &mut error);
            let message = if error.is_null() { String::new() } else { CStr::from_ptr(error).to_string_lossy().into_owned() };
            (status, message)
        };

        let (status, message) = register(
            r#"
agent approve_echo_string(site: ApprovalSite, value: Int, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(true, "any")
"#,
        );
        assert_eq!(status, CorvidApproverLoadStatus::BadSignature, "{message}");
        assert!(message.contains("`value: String`") && message.contains("approve EchoString"), "{message}");

        let (status, message) = register(
            r#"
agent approve_send_email(site: ApprovalSite, to: String, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(true, "any")

agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(false, "no")
"#,
        );
        assert_eq!(status, CorvidApproverLoadStatus::BadSignature, "{message}");
        assert!(message.contains("approve_send_email") && message.contains("EchoString"), "{message}");

        let (status, message) = register(
            r#"
agent approve_echo_string(site: ApprovalSite, value: String, ctx: ApprovalContext) -> ApprovalDecision:
    return ApprovalDecision(value == "vip", "checked " + value)
"#,
        );
        assert_eq!(status, CorvidApproverLoadStatus::Ok, "{message}");
        let agent = CString::new("maybe_dangerous").unwrap();
        let call = |args: &str| {
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            let text = if result.is_null() {
                None
            } else {
                let text = CStr::from_ptr(result).to_str().unwrap().to_owned();
                free_result(result);
                Some(text)
            };
            (status, text)
        };
        assert_eq!(call(r#"[true,"vip"]"#), (CorvidCallStatus::Ok, Some("\"vip\"".to_string())));
        assert_eq!(call(r#"[true,"guest"]"#), (CorvidCallStatus::ApprovalRequired, None), "the per-site agent denies a guest");
        clear_source();
        std::mem::forget(lib);
    }
}

const BUDGETED_SRC: &str = r#"
tool echo_string(value: String) -> String dangerous

@budget($0.50)
pub extern "c"
agent shout(value: String) -> String:
    approve EchoString(value + "!")
    return echo_string(value + "!")
"#;

/// Approvers in a library see where an approval is asked and what the call
/// may still spend: the agent, the file and line of the `approve`, and the
/// agent's `@budget` left, exact. The approver allows the approval only
/// when each is right, so the call succeeding shows it saw them. Before,
/// the site held only its label and the budget was `None`.
#[test]
fn an_approver_in_a_library_sees_the_site_and_the_budget_left() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(BUDGETED_SRC);
    let line = BUDGETED_SRC.lines().position(|text| text.contains("approve EchoString")).unwrap() + 1;
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        let register_source: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, f64, *mut *mut c_char) -> CorvidApproverLoadStatus,
        > = lib.get(b"corvid_register_approver_from_source").expect("resolve register");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        // Before the agent runs no budget is open yet; inside it, the
        // agent's own is.
        let approver = format!(
            r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if site.agent_context != "shout" or site.declared_at_line != {line} or not site.declared_at_file.ends_with(".cor"):
        return ApprovalDecision(false, "wrong site")
    return match ctx.budget_left:
        Some(left) -> ApprovalDecision(left == 0.50, "inside the agent")
        None -> ApprovalDecision(true, "before the agent runs")
"#
        );
        let path = write_approver_source(&built._temp, &approver);
        let path_c = CString::new(path.to_string_lossy().to_string()).unwrap();
        let mut error = std::ptr::null_mut();
        let status = register_source(path_c.as_ptr(), 1.0, &mut error);
        assert_eq!(status, CorvidApproverLoadStatus::Ok);

        let agent = CString::new("shout").unwrap();
        let args = CString::new(r#"["vip"]"#).unwrap();
        let mut result = std::ptr::null_mut();
        let mut result_len = 0usize;
        let mut approval = CorvidApprovalRequired {
            site_name: std::ptr::null(),
            predicate_json: std::ptr::null(),
            args_json: std::ptr::null(),
            rationale_prompt: std::ptr::null(),
        };
        let status = call_agent(
            agent.as_ptr(),
            args.as_ptr(),
            args.as_bytes().len(),
            &mut result,
            &mut result_len,
            std::ptr::null_mut(),
            &mut approval,
        );
        assert_eq!(status, CorvidCallStatus::Ok, "the approver saw the site and the exact budget left");
        std::mem::forget(lib);
    }
}

static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn counting_approver(
    _request: *const CorvidApprovalRequired,
    _user_data: *mut std::ffi::c_void,
) -> i32 {
    ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    CorvidApprovalDecision::Accept as i32
}

/// A pre-approval the agent never used is forgotten when the call ends.
/// The queue is matched from its front only, so before, a call whose
/// approval is computed inside the agent left its pre-approval at the
/// front, and every later call was asked twice: before its agent ran and
/// again at the approval itself.
#[test]
fn an_unused_pre_approval_does_not_make_later_calls_ask_twice() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
tool echo_string(value: String) -> String dangerous

pub extern "c"
agent shout(value: String) -> String:
    approve EchoString(value + "!")
    return echo_string(value + "!")

pub extern "c"
agent echo(value: String) -> String:
    approve EchoString(value)
    return echo_string(value)
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        type Approver = unsafe extern "C" fn(*const CorvidApprovalRequired, *mut std::ffi::c_void) -> i32;
        let register: libloading::Symbol<unsafe extern "C" fn(Option<Approver>, *mut std::ffi::c_void)> =
            lib.get(b"corvid_register_approver").expect("resolve corvid_register_approver");
        register(Some(counting_approver), std::ptr::null_mut());
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, value: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(format!("[\"{value}\"]")).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let before = ASKED.load(std::sync::atomic::Ordering::SeqCst);
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            assert_eq!(status, CorvidCallStatus::Ok, "{name}");
            ASKED.load(std::sync::atomic::Ordering::SeqCst) - before
        };
        assert_eq!(call("shout", "guest"), 2, "asked before the agent ran, and at the computed approval");
        assert_eq!(call("echo", "vip"), 1, "asked once: the approval finds its own pre-approval");
        assert_eq!(call("echo", "ops"), 1);
        register(None, std::ptr::null_mut());
        std::mem::forget(lib);
    }
}

/// Library failures LF-0: a host may call a library from many threads at
/// once. The native heap is single-threaded, so the library serves one
/// call at a time; two threads calling an agent that allocates both get
/// every answer right, and the host keeps running.
#[test]
fn two_host_threads_calling_at_once_are_served_one_call_at_a_time() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_catalog_library();
    unsafe {
        let lib: &'static Library = Box::leak(Box::new(Library::new(&built.path).expect("load library")));
        type CallAgent = unsafe extern "C" fn(
            *const c_char,
            *const c_char,
            usize,
            *mut *mut c_char,
            *mut usize,
            *mut u64,
            *mut CorvidApprovalRequired,
        ) -> CorvidCallStatus;
        let call_agent: CallAgent = *lib.get::<CallAgent>(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let free_result: unsafe extern "C" fn(*mut c_char) =
            *lib.get::<unsafe extern "C" fn(*mut c_char)>(b"corvid_free_result").expect("resolve corvid_free_result");
        let threads: Vec<_> = (0..2)
            .map(|worker| {
                std::thread::spawn(move || {
                    let agent = CString::new("call_helper").unwrap();
                    for round in 0..300 {
                        let args = CString::new(format!("[\"w{worker}-{round}\"]")).unwrap();
                        let mut result = std::ptr::null_mut();
                        let mut result_len = 0usize;
                        let mut approval = CorvidApprovalRequired {
                            site_name: std::ptr::null(),
                            predicate_json: std::ptr::null(),
                            args_json: std::ptr::null(),
                            rationale_prompt: std::ptr::null(),
                        };
                        let status = call_agent(
                            agent.as_ptr(),
                            args.as_ptr(),
                            args.as_bytes().len(),
                            &mut result,
                            &mut result_len,
                            std::ptr::null_mut(),
                            &mut approval,
                        );
                        assert_eq!(status, CorvidCallStatus::Ok);
                        let text = CStr::from_ptr(result).to_str().unwrap().to_owned();
                        free_result(result);
                        assert_eq!(text, "\"wrapped\"");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().expect("a host thread finished");
        }
    }
}

/// Library failures LF-1: an `approve` the approver refuses inside the
/// agent, where the check before the agent runs could not build the
/// approval's arguments, returns `CORVID_CALL_APPROVAL_REQUIRED` naming
/// the approval and what it was asked with. The host keeps running, and
/// its next call succeeds. Before, the refusal ended the host process.
#[test]
fn a_refusal_inside_the_agent_returns_approval_required_to_the_host() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
tool echo_string(value: String) -> String dangerous

pub extern "c"
agent shout(value: String) -> String:
    approve EchoString(value + "!")
    return echo_string(value + "!")
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        register_echo_string_callback(&lib);
        let register_source: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, f64, *mut *mut c_char) -> CorvidApproverLoadStatus,
        > = lib.get(b"corvid_register_approver_from_source").expect("resolve register");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        // The check before the agent runs is asked with the agent's own
        // argument (the approval's is computed inside), and allows it; the
        // approval itself is refused unless it is for `vip!`.
        let path = write_approver_source(
            &built._temp,
            r#"
agent approve_site(site: ApprovalSite, args: ApprovalArgs, ctx: ApprovalContext) -> ApprovalDecision:
    if args.values[0].ends_with("!\""):
        return ApprovalDecision(args.values[0] == "\"vip!\"", "only vip")
    return ApprovalDecision(true, "before the agent runs")
"#,
        );
        let path_c = CString::new(path.to_string_lossy().to_string()).unwrap();
        let mut error = std::ptr::null_mut();
        assert_eq!(register_source(path_c.as_ptr(), 1.0, &mut error), CorvidApproverLoadStatus::Ok);

        let agent = CString::new("shout").unwrap();
        let call = |value: &str| {
            let args = CString::new(format!("[\"{value}\"]")).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            let site = (!approval.site_name.is_null()).then(|| load_string(approval.site_name));
            let asked = (!approval.args_json.is_null()).then(|| load_string(approval.args_json));
            (status, site, asked)
        };
        assert_eq!(
            call("guest"),
            (CorvidCallStatus::ApprovalRequired, Some("EchoString".to_string()), Some("[\"guest!\"]".to_string())),
            "the refusal inside the agent comes back as a status"
        );
        let (status, _, _) = call("vip");
        assert_eq!(status, CorvidCallStatus::Ok, "the host is still running, and the next call succeeds");
        std::mem::forget(lib);
    }
}

/// Library failures LF-3: an integer operation that fails inside a library
/// call returns `CORVID_CALL_RUNTIME_ERROR` naming the failure, and the
/// host keeps running: an overflow in `n * 1000000000000`, a division by
/// zero, and a number method that stops (`pow` overflowing, `sqrt` of a
/// negative number), each in the interpreter's words. Before, each trapped
/// and ended the host process, or was refused by the build.
#[test]
fn an_arithmetic_failure_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent scale(n: Int) -> Int:
    total = n * 1000000000000 + 1
    return total

pub extern "c"
agent ratio(a: Int, b: Int) -> Int:
    return a / b + 1

pub extern "c"
agent square(n: Int) -> Int:
    return n.pow(2) + 1

pub extern "c"
agent root(x: Float) -> Float:
    return x.sqrt()
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            let text = (!result.is_null()).then(|| load_string(result));
            (status, text)
        };
        let (status, text) = call("scale", "[10000000000]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("integer overflow"), "{text:?}");
        assert_eq!(call("scale", "[2]"), (CorvidCallStatus::Ok, Some("2000000000001".to_string())), "the host is still running");
        let (status, text) = call("ratio", "[7, 0]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("division by zero"), "{text:?}");
        assert_eq!(call("ratio", "[7, 2]"), (CorvidCallStatus::Ok, Some("4".to_string())));
        let (status, text) = call("square", "[4000000000]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("pow() overflows: 4000000000^2 does not fit in Int"), "{text:?}");
        assert_eq!(call("square", "[3]"), (CorvidCallStatus::Ok, Some("10".to_string())), "the host is still running");
        let (status, text) = call("root", "[-4.0]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("sqrt() of a negative number (-4.0)"), "{text:?}");
        assert_eq!(call("root", "[6.25]"), (CorvidCallStatus::Ok, Some("2.5".to_string())));
        std::mem::forget(lib);
    }
}

/// Library failures LF-3b: a list read out of bounds inside a library call
/// returns `CORVID_CALL_RUNTIME_ERROR` naming the index and the length, for
/// a list of numbers and of strings, whose elements are counted
/// references, and the next call works.
#[test]
fn a_list_index_out_of_bounds_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent pick(i: Int) -> Int:
    xs = [10, 20, 30]
    return xs[i] + 1

pub extern "c"
agent shout(i: Int) -> String:
    names = ["ada", "bo"]
    return names[i] + "!"
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("pick", "[5]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("index 5 out of bounds for list of length 3"), "{text:?}");
        assert_eq!(call("pick", "[1]"), (CorvidCallStatus::Ok, Some("21".to_string())));
        let (status, text) = call("shout", "[-1]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        assert!(text.as_deref().unwrap_or("").contains("index -1 out of bounds for list of length 2"), "{text:?}");
        assert_eq!(call("shout", "[0]"), (CorvidCallStatus::Ok, Some("\"ada!\"".to_string())));
        std::mem::forget(lib);
    }
}

/// Library failures LF-3c: a Float outside Int range converted to an Int
/// inside a library call returns `CORVID_CALL_RUNTIME_ERROR`, and the
/// next call works.
#[test]
fn a_float_outside_int_range_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent whole(x: Float) -> Int:
    return (x * 1000.0).round() + 1
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |args: &str| {
            let agent = CString::new("whole").unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("[1e300]");
        assert_eq!(status, CorvidCallStatus::RuntimeError);
        // The held failure names the call and the value, as a stopped
        // program's does.
        let sentence = corvid_runtime::number_methods::float_to_int_failure(corvid_runtime::number_methods::FloatToInt::Round, 1e303);
        assert!(text.as_deref().unwrap_or("").contains(&sentence), "{text:?}");
        assert_eq!(call("[1.5]"), (CorvidCallStatus::Ok, Some("1501".to_string())), "the host is still running");
        std::mem::forget(lib);
    }
}

/// Library failures LF-3c: a Decimal or time operation that fails inside a
/// library call, a Decimal division by zero and a Duration past its range,
/// returns `CORVID_CALL_RUNTIME_ERROR` with the runtime's own message, and
/// the next call works. Before, each stopped the host.
#[test]
fn a_decimal_or_time_failure_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent stretch(n: Int) -> Int:
    return (n * 30 seconds).whole_seconds() + 1

pub extern "c"
agent share(total: Int, people: Int) -> String:
    amount: Decimal = 10.00
    return ((amount * total) / people).round_half_even(2).to_string()
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("share", "[3, 0]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{text:?}");
        assert_eq!(call("share", "[3, 4]"), (CorvidCallStatus::Ok, Some("\"7.50\"".to_string())), "the host is still running");
        let (status, text) = call("stretch", "[9223372036854775807]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert_eq!(call("stretch", "[2]"), (CorvidCallStatus::Ok, Some("61".to_string())));
        std::mem::forget(lib);
    }
}

/// A `Decimal` operation is held by itself, with no method after it to be
/// held instead: a remainder by zero and a product past 38 digits are each a
/// runtime error handed to the host, as the same failure of an `Int` is, and
/// the next call works (readiness item 355). Before, the check for a held
/// operation asked only whether arithmetic answered an `Int`, so a bare
/// `Decimal` operation was not held and its failure stopped the host's
/// process.
#[test]
fn a_bare_decimal_operation_that_fails_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent divides(people: Int) -> Int:
    amount: Decimal = 10.00
    left_over = amount % people
    return people

pub extern "c"
agent grows(n: Int) -> Int:
    amount: Decimal = 10.00
    big = amount * n * n * n * n * n
    return 1
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("divides", "[0]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{text:?}");
        assert_eq!(call("divides", "[4]"), (CorvidCallStatus::Ok, Some("4".to_string())), "the host is still running");
        let (status, text) = call("grows", "[9223372036854775807]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert_eq!(call("grows", "[2]"), (CorvidCallStatus::Ok, Some("1".to_string())));
        std::mem::forget(lib);
    }
}

/// An endless recursion inside a library call stops at the nesting limit
/// both engines share and returns a runtime error with the interpreter's
/// sentence to the host, which keeps running (readiness item 397). A text
/// answer shows the skipped call's placeholder is never read. Before, the
/// recursion overflowed the host's stack.
#[test]
fn an_endless_recursion_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
agent down(n: Int) -> String:
    if n == 0:
        return "bottom"
    return down(n - 1) + "."

pub extern "c"
agent depth(n: Int) -> String:
    return down(n)
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |args: &str| {
            let agent = CString::new("depth").unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("[-1]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("calls nested more than 10000 deep"), "{text:?}");
        assert_eq!(call("[2]"), (CorvidCallStatus::Ok, Some("\"bottom..\"".to_string())), "the host is still running");
        // The count went back to nothing: the deepest the limit allows
        // still answers, `depth` calling `down` 10,000 times nested.
        let (status, text) = call("[9998]");
        assert_eq!(status, CorvidCallStatus::Ok, "{text:?}");
        std::mem::forget(lib);
    }
}

/// A text `split` by an empty separator, `chunks` smaller than one
/// character and a currency amount that would need rounding each return a
/// runtime error to the host, which keeps running (LF-3c).
#[test]
fn a_text_or_currency_failure_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent pieces(text: String, separator: String) -> Int:
    return text.split(separator).length() + 1

pub extern "c"
agent chunked(text: String, size: Int) -> Int:
    return text.chunks(size).length()

pub extern "c"
agent price(count: Int, digits: Int) -> String:
    amount: Decimal = 1.005
    return (amount * count).round_half_even(digits).format_currency("USD", "en-US")
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{name}{args}: {text:?}");
        };
        failed("pieces", r#"["a,b", ""]"#);
        assert_eq!(call("pieces", r#"["a,b", ","]"#), (CorvidCallStatus::Ok, Some("3".to_string())), "the host is still running");
        failed("chunked", r#"["some text", 0]"#);
        assert_eq!(call("chunked", r#"["abc", 10]"#), (CorvidCallStatus::Ok, Some("1".to_string())));
        failed("price", "[3, 3]");
        assert_eq!(call("price", "[3, 2]"), (CorvidCallStatus::Ok, Some("\"$3.02\"".to_string())));
        std::mem::forget(lib);
    }
}

/// A record built with a value outside its field's `where` refinement
/// returns a runtime error to the host, which keeps running (LF-3c).
#[test]
fn a_record_outside_its_refinement_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
type Search:
    query: String where len_between(1, 20)
    limit: Int where between(1, 50)

pub extern "c"
agent search(query: String, limit: Int) -> String:
    found = Search(query, limit)
    return found.query + ":" + found.limit.to_string()
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("search", r#"["books", 500]"#);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("`Search.limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses)"), "{text:?}");
        let (status, text) = call("search", r#"["", 5]"#);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains(r#"`Search.query`: Write text of 1 to 20 characters (this value is \"\", which `len_between(1, 20)` refuses)"#), "{text:?}");
        assert_eq!(call("search", r#"["books", 5]"#), (CorvidCallStatus::Ok, Some("\"books:5\"".to_string())), "the host is still running");
        std::mem::forget(lib);
    }
}

/// An assignment that fails (integer overflow in a compound assignment, a
/// list index out of bounds, a missing map key, a value outside a field's
/// refinement) returns a runtime error to the host, which keeps running
/// (LF-3c).
#[test]
fn an_assignment_that_fails_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
type Page:
    limit: Int where between(1, 50)

pub extern "c"
agent bump(n: Int) -> Int:
    total = 9223372036854775800
    total += n
    return total

pub extern "c"
agent fill(i: Int) -> Int:
    xs = [1, 2, 3]
    xs[i] = 10
    xs[0] += 1
    return xs[0] + xs[1] + xs[2]

pub extern "c"
agent rename_second(i: Int) -> String:
    names = ["ada", "grace"]
    names[i] = "linus"
    return names[0] + names[1]

pub extern "c"
agent tally(key: String) -> Int:
    counts = {"a": 1, "b": 2}
    counts[key] += 1
    return counts.length()

pub extern "c"
agent resize(n: Int) -> Int:
    page = Page(5)
    page.limit = n
    return page.limit
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str, says: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains(says), "{name}{args}: {text:?}");
        };
        let ok = |name: &str, args: &str, answer: &str| {
            assert_eq!(call(name, args), (CorvidCallStatus::Ok, Some(answer.to_string())), "{name}{args}: the host is still running");
        };
        failed("bump", "[8]", "integer overflow");
        ok("bump", "[7]", "9223372036854775807");
        failed("fill", "[7]", "out of bounds");
        failed("fill", "[-1]", "out of bounds");
        ok("fill", "[2]", "14");
        failed("rename_second", "[2]", "out of bounds");
        ok("rename_second", "[1]", "\"adalinus\"");
        failed("tally", r#"["c"]"#, r#"the map has no key \"c\" to change"#);
        ok("tally", r#"["b"]"#, "2");
        failed("resize", "[500]", "`Page.limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses)");
        ok("resize", "[50]", "50");
        std::mem::forget(lib);
    }
}

/// A call with an argument outside its parameter's refinement, from the
/// host or from Corvid code in the library, returns a runtime error to the
/// host, which keeps running (LF-3c).
#[test]
fn a_parameter_outside_its_refinement_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
agent clamp(limit: Int where between(1, 50)) -> Int:
    return limit * 2

pub extern "c"
agent page(limit: Int where between(1, 50)) -> Int:
    return limit

pub extern "c"
agent doubled(n: Int) -> Int:
    return clamp(n) + 1

pub extern "c"
agent greet(name: String where len_between(1, 5)) -> String:
    return "hi " + name
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str, says: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains(says), "{name}{args}: {text:?}");
        };
        let ok = |name: &str, args: &str, answer: &str| {
            assert_eq!(call(name, args), (CorvidCallStatus::Ok, Some(answer.to_string())), "{name}{args}: the host is still running");
        };
        failed("page", "[500]", "`limit`: Write a number between 1 and 50 (this value is 500, which `between(1, 50)` refuses, in this call to `page`)");
        ok("page", "[50]", "50");
        failed("doubled", "[0]", "in this call to `clamp`");
        ok("doubled", "[4]", "9");
        failed("greet", r#"["everyone"]"#, "in this call to `greet`");
        ok("greet", r#"["ada"]"#, "\"hi ada\"");
        std::mem::forget(lib);
    }
}

static ECHOED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn counting_echo(args_json: *const c_char, args_len: usize, user_data: *mut std::ffi::c_void) -> *mut c_char {
    ECHOED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    host_echo_string_arg(args_json, args_len, user_data)
}

/// A tool or prompt argument outside its parameter's refinement, inside a
/// library, returns a runtime error to the host, and the tool is never
/// called (LF-3c): its effect could not be taken back.
#[test]
fn a_tool_or_prompt_argument_outside_its_refinement_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
tool echo_string(value: String where len_between(1, 5)) -> String

prompt shorten(text: String where len_between(1, 5)) -> String:
    "Shorten {text}."

pub extern "c"
agent echo(value: String) -> String:
    return echo_string(value) + "!"

pub extern "c"
agent short(text: String) -> String:
    return shorten(text) + "."
"#,
    );
    unsafe {
        std::env::set_var("CORVID_MODEL", "mock-1");
        std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
        std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"shorten": "ok"}"#);
        let lib = Library::new(&built.path).expect("load library");
        let register_tool: libloading::Symbol<unsafe extern "C" fn(*const c_char, Option<CorvidToolFn>, *mut std::ffi::c_void)> =
            lib.get(b"corvid_register_tool").expect("resolve corvid_register_tool");
        let tool_name = CString::new("echo_string").unwrap();
        register_tool(tool_name.as_ptr(), Some(counting_echo), std::ptr::null_mut());
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call("echo", r#"["everyone"]"#);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("in this call to `echo_string`"), "{text:?}");
        assert_eq!(ECHOED.load(std::sync::atomic::Ordering::SeqCst), 0, "the tool never ran");
        assert_eq!(call("echo", r#"["ada"]"#), (CorvidCallStatus::Ok, Some("\"ada!\"".to_string())));
        assert_eq!(ECHOED.load(std::sync::atomic::Ordering::SeqCst), 1);
        let (status, text) = call("short", r#"["everyone"]"#);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("in this call to `shorten`"), "{text:?}");
        assert_eq!(call("short", r#"["ada"]"#), (CorvidCallStatus::Ok, Some("\"ok.\"".to_string())));
        std::env::remove_var("CORVID_TEST_MOCK_LLM");
        std::env::remove_var("CORVID_TEST_MOCK_LLM_REPLIES");
        std::env::remove_var("CORVID_MODEL");
        std::mem::forget(lib);
    }
}

/// A tensor whose values do not fit its shape, built inside a library,
/// returns a runtime error to the host, which keeps running (LF-3c).
#[test]
fn a_tensor_that_does_not_fit_its_shape_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent rows(n: Int) -> Int:
    grid = Tensor.float32([1.0, 2.0, 3.0, 4.0], [n, 2])
    return grid.shape()[0]
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{name}{args}: {text:?}");
        };
        failed("rows", "[3]");
        failed("rows", "[-2]");
        assert_eq!(call("rows", "[2]"), (CorvidCallStatus::Ok, Some("2".to_string())), "the host is still running");
        std::mem::forget(lib);
    }
}

static NUMBERS_ECHOED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn counting_number_echo(args_json: *const c_char, args_len: usize, user_data: *mut std::ffi::c_void) -> *mut c_char {
    NUMBERS_ECHOED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    host_echo_string_arg(args_json, args_len, user_data)
}

/// A value with no JSON form (an infinite Float) written with `to_json` or
/// passed to a tool, inside a library, returns a runtime error to the host,
/// and the tool is never called (LF-2). Since `Float` arithmetic stops on
/// NaN or an infinity, the program can no longer make that value: the
/// multiply that would have made it is what fails, held the same way. A
/// host's JSON arguments cannot carry one either, so the encoders' own
/// refusal is now reached by no library call; it stays as a guard.
#[test]
fn a_value_with_no_json_form_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
tool echo_number(value: Float) -> Float

pub extern "c"
agent squared_json(x: Float) -> String:
    return (x * x).to_json()

pub extern "c"
agent squared_echo(x: Float) -> Float:
    return echo_number(x * x)
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let register_tool: libloading::Symbol<unsafe extern "C" fn(*const c_char, Option<CorvidToolFn>, *mut std::ffi::c_void)> =
            lib.get(b"corvid_register_tool").expect("resolve corvid_register_tool");
        let tool_name = CString::new("echo_number").unwrap();
        register_tool(tool_name.as_ptr(), Some(counting_number_echo), std::ptr::null_mut());
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let overflow = "Float overflow: `1.0e200 * 1.0e200` does not fit in a Float";
        let (status, text) = call("squared_json", "[1e200]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains(overflow), "{text:?}");
        assert_eq!(call("squared_json", "[3.0]"), (CorvidCallStatus::Ok, Some("\"9.0\"".to_string())), "the host is still running");
        let (status, text) = call("squared_echo", "[1e200]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains(overflow), "{text:?}");
        assert_eq!(NUMBERS_ECHOED.load(std::sync::atomic::Ordering::SeqCst), 0, "the tool never ran");
        assert_eq!(call("squared_echo", "[3.0]"), (CorvidCallStatus::Ok, Some("9.0".to_string())));
        assert_eq!(NUMBERS_ECHOED.load(std::sync::atomic::Ordering::SeqCst), 1);
        std::mem::forget(lib);
    }
}

/// A library's `traces:` declaration decides where its calls are recorded,
/// and a configuration it refuses (an `export:` whose collector is not set)
/// is returned by each call as a runtime error, naming it, instead of
/// ending the host; once the host sets it, the next call runs (LF-2b).
#[test]
fn a_library_records_where_its_traces_say_and_returns_a_refused_configuration() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
traces:
    location: env("CORVID_TEST_LIBRARY_TRACE_DIR")
    keep: 720 hours
    export: otlp(env("CORVID_TEST_LIBRARY_COLLECTOR"))

pub extern "c"
agent one() -> Int:
    return 1
"#,
    );
    let traces = tempfile::tempdir().expect("trace dir");
    unsafe {
        std::env::remove_var("CORVID_TRACE_PATH");
        std::env::remove_var("CORVID_TRACE_DISABLE");
        std::env::set_var("CORVID_TEST_LIBRARY_TRACE_DIR", traces.path());
        std::env::remove_var("CORVID_TEST_LIBRARY_COLLECTOR");
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = || {
            let agent = CString::new("one").unwrap();
            let args = CString::new("[]").unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call();
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("CORVID_TEST_LIBRARY_COLLECTOR"), "names what to set: {text:?}");
        let (status, _) = call();
        assert_eq!(status, CorvidCallStatus::RuntimeError, "each call returns the refusal");

        std::env::set_var("CORVID_TEST_LIBRARY_COLLECTOR", "http://127.0.0.1:9/v1/traces");
        assert_eq!(call(), (CorvidCallStatus::Ok, Some("1".to_string())), "the host fixed it and the call runs");
        let recorded = std::fs::read_dir(traces.path()).expect("trace dir").count();
        assert!(recorded > 0, "the call was recorded where `traces:` says");
        std::env::remove_var("CORVID_TEST_LIBRARY_TRACE_DIR");
        std::env::remove_var("CORVID_TEST_LIBRARY_COLLECTOR");
        std::mem::forget(lib);
    }
}

/// A plain library honours no test switch: while one is set, each call
/// returns the refusal that names it, instead of answering from a
/// stand-in, and once the host removes it the next call runs.
#[test]
fn a_plain_library_refuses_each_call_while_a_test_switch_is_set() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_made_for(
        r#"
pub extern "c"
agent one() -> Int:
    return 1
"#,
        BuiltFor::default(),
    );
    unsafe {
        std::env::set_var("CORVID_TRACE_DISABLE", "1");
        std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = || {
            let agent = CString::new("one").unwrap();
            let args = CString::new("[]").unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        for _ in 0..2 {
            let (status, text) = call();
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
            let text = text.unwrap_or_default();
            assert!(text.contains("`CORVID_TEST_MOCK_LLM` is set"), "names the switch: {text}");
            assert!(text.contains("corvid build --for-tests"), "says how to go on: {text}");
        }
        std::env::remove_var("CORVID_TEST_MOCK_LLM");
        assert_eq!(call(), (CorvidCallStatus::Ok, Some("1".to_string())), "the host removed it and the call runs");
        std::env::remove_var("CORVID_TRACE_DISABLE");
        std::mem::forget(lib);
    }
}

static SHOUTED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe extern "C" fn counting_shout(args_json: *const c_char, args_len: usize, user_data: *mut std::ffi::c_void) -> *mut c_char {
    SHOUTED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    host_echo_string_arg(args_json, args_len, user_data)
}

/// A host that calls an exported agent's symbol directly gets zero bits
/// from a call that failed, and reads why with `corvid_last_failure`, as C
/// reads `errno`; the host keeps running (LF-2c). A refused approval stops
/// the agent before its tool runs: before, a direct call printed the
/// refusal and the agent went on past the `approve`.
#[test]
fn a_direct_call_that_fails_returns_zero_and_the_host_reads_why() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
tool echo_string(value: String) -> String dangerous

pub extern "c"
agent divide(a: Int, b: Int) -> Int:
    return a / b

pub extern "c"
agent shout(value: String) -> String:
    approve EchoString(value)
    return echo_string(value)
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let divide: libloading::Symbol<unsafe extern "C" fn(i64, i64, *mut u64) -> i64> = lib.get(b"divide").expect("resolve divide");
        let shout: libloading::Symbol<unsafe extern "C" fn(*const c_char, *mut u64) -> *const c_char> =
            lib.get(b"shout").expect("resolve shout");
        let last_failure: libloading::Symbol<unsafe extern "C" fn(*mut CorvidCallStatus, *mut *mut c_char) -> i32> =
            lib.get(b"corvid_last_failure").expect("resolve corvid_last_failure");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("resolve corvid_free_result");
        let read_failure = || {
            let mut status = CorvidCallStatus::Ok;
            let mut message = std::ptr::null_mut();
            let failed = last_failure(&mut status, &mut message);
            let text = (!message.is_null()).then(|| load_string(message));
            free_result(message);
            (failed, status, text)
        };
        let mut observation = 0u64;

        assert_eq!(divide(7, 0, &mut observation), 0, "a failed call returns zero bits");
        let (failed, status, text) = read_failure();
        assert_eq!((failed, status), (1, CorvidCallStatus::RuntimeError), "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("division by zero"), "{text:?}");
        assert_eq!(read_failure().0, 0, "reading the failure clears it");

        assert_eq!(divide(7, 2, &mut observation), 3, "the host is still running");
        assert_eq!(read_failure().0, 0, "a call that succeeded leaves no failure");
        assert_eq!(divide(7, 0, &mut observation), 0);
        assert_eq!(divide(8, 2, &mut observation), 4);
        assert_eq!(read_failure().0, 0, "each call starts with no failure recorded");

        let register_tool: libloading::Symbol<unsafe extern "C" fn(*const c_char, Option<CorvidToolFn>, *mut std::ffi::c_void)> =
            lib.get(b"corvid_register_tool").expect("resolve corvid_register_tool");
        let tool_name = CString::new("echo_string").unwrap();
        register_tool(tool_name.as_ptr(), Some(counting_shout), std::ptr::null_mut());
        let register_approver: libloading::Symbol<
            unsafe extern "C" fn(Option<unsafe extern "C" fn(*const CorvidApprovalRequired, *mut std::ffi::c_void) -> i32>, *mut std::ffi::c_void),
        > = lib.get(b"corvid_register_approver").expect("resolve corvid_register_approver");
        register_approver(Some(reject_approver), std::ptr::null_mut());
        let value = CString::new("hi").unwrap();
        assert!(shout(value.as_ptr(), &mut observation).is_null(), "a refused call returns no String");
        let (failed, status, text) = read_failure();
        assert_eq!((failed, status), (1, CorvidCallStatus::ApprovalRequired), "{text:?}");
        assert_eq!(SHOUTED.load(std::sync::atomic::Ordering::SeqCst), 0, "the tool behind the refused approval never ran");
        std::mem::forget(lib);
    }
}

/// A host that passes an exported function a `Float` that is not a finite
/// number, NaN or an infinity, as a raw double, is refused before the agent
/// runs: the call returns zero bits and the host reads why with
/// `corvid_last_failure`, naming the argument (readiness item 373). Every
/// `Float` a program holds is finite, and before this a raw double was the
/// one way for NaN to come in and spread unchecked.
#[test]
fn a_direct_call_given_a_float_that_is_not_finite_is_refused_before_the_agent_runs() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent scale(amount: Float, by: Float) -> Float:
    return amount * by
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let scale: libloading::Symbol<unsafe extern "C" fn(f64, f64, *mut u64) -> f64> = lib.get(b"scale").expect("resolve scale");
        let last_failure: libloading::Symbol<unsafe extern "C" fn(*mut CorvidCallStatus, *mut *mut c_char) -> i32> =
            lib.get(b"corvid_last_failure").expect("resolve corvid_last_failure");
        let free_result: libloading::Symbol<unsafe extern "C" fn(*mut c_char)> = lib.get(b"corvid_free_result").expect("resolve corvid_free_result");
        let read_failure = || {
            let mut status = CorvidCallStatus::Ok;
            let mut message = std::ptr::null_mut();
            let failed = last_failure(&mut status, &mut message);
            let text = (!message.is_null()).then(|| load_string(message));
            free_result(message);
            (failed, status, text)
        };
        let mut observation = 0u64;
        for (amount, by, said) in [
            (f64::NAN, 2.0, "passed NaN as `amount` of `scale`"),
            (3.0, f64::INFINITY, "passed positive infinity as `by` of `scale`"),
            (f64::NEG_INFINITY, 1.0, "passed negative infinity as `amount` of `scale`"),
        ] {
            let answer = scale(amount, by, &mut observation);
            assert_eq!(answer.to_bits(), 0f64.to_bits(), "a refused call returns zero bits");
            let (failed, status, text) = read_failure();
            assert_eq!((failed, status), (1, CorvidCallStatus::RuntimeError), "{text:?}");
            assert!(text.as_deref().unwrap_or("").contains(said), "{text:?}");
        }
        assert_eq!(scale(1.5, 2.0, &mut observation), 3.0, "the host is still running");
        assert_eq!(read_failure().0, 0, "a finite call leaves no failure");
        std::mem::forget(lib);
    }
}

/// A failure in a `match` arm's body or in a guard, inside a library,
/// returns a runtime error to the host, which keeps running (LF-4): the arm
/// or guard is lifted into an agent whose operations unwind.
#[test]
fn a_failure_in_a_match_arm_or_guard_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
pub extern "c"
agent grade(score: Int, bonus: Int) -> String:
    return match Some(score):
        Some(s) if s * bonus > 100 -> "over"
        Some(s) -> (100 / (s - 5)).to_string()
        None -> "none"
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{name}{args}: {text:?}");
        };
        failed("grade", "[5, 1]");
        failed("grade", "[9223372036854775807, 2]");
        assert_eq!(call("grade", "[10, 1]"), (CorvidCallStatus::Ok, Some("\"20\"".to_string())), "the host is still running");
        assert_eq!(call("grade", "[60, 2]"), (CorvidCallStatus::Ok, Some("\"over\"".to_string())));
        std::mem::forget(lib);
    }
}

/// A failure in a `parallel:` arm or a `parallel for` body, inside a
/// library, returns a runtime error to the host, which keeps running
/// (LF-4): both are lifted into agents, whose operations unwind.
#[test]
fn a_failure_in_parallel_work_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
agent halve(n: Int) -> Int:
    return 100 / n

pub extern "c"
agent both(a: Int, b: Int) -> Int:
    parallel:
        left = halve(a)
        right = halve(b)
    return left + right

pub extern "c"
agent each(a: Int, b: Int) -> Int:
    out = parallel for n in [a, b], at most 2:
        100 / n
    return out[0] + out[1]
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{name}{args}: {text:?}");
        };
        for agent in ["both", "each"] {
            failed(agent, "[5, 0]");
            assert_eq!(call(agent, "[5, 10]"), (CorvidCallStatus::Ok, Some("30".to_string())), "{agent}: the host is still running");
        }
        std::mem::forget(lib);
    }
}

/// A failure inside a lambda that `map`, `filter` or `fold` runs, or that
/// an agent calls by name, inside a library, returns a runtime error to the host, which keeps running
/// (LF-4b): the lambda's body is lifted into an agent whose operations
/// unwind, and the slot is tested after the list method.
#[test]
fn a_failure_inside_a_lambda_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
agent halve(n: Int) -> Int:
    return 100 / n

pub extern "c"
agent mapped(a: Int, b: Int) -> Int:
    out = [a, b].map(fn (n) -> 100 / n)
    return out[0] + out[1]

pub extern "c"
agent kept(a: Int, b: Int) -> Int:
    out = [a, b].filter(fn (n) -> 100 / n > 5)
    return out.length()

pub extern "c"
agent summed(a: Int, b: Int) -> Int:
    return [a, b].fold(0, fn (total, n) -> total + halve(n))

agent apply(f: (Int) -> Int, x: Int) -> Int:
    return f(x) + 1

pub extern "c"
agent applied(a: Int, b: Int) -> Int:
    return apply(fn (n) -> 100 / n, b) + a
"#,
    );
    unsafe {
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |name: &str, args: &str| {
            let agent = CString::new(name).unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let failed = |name: &str, args: &str| {
            let (status, text) = call(name, args);
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{name}{args}: {text:?}");
            assert!(text.as_deref().unwrap_or("").contains("runtime error"), "{name}{args}: {text:?}");
        };
        for (agent, answer) in [("mapped", "30"), ("kept", "2"), ("summed", "30"), ("applied", "16")] {
            failed(agent, "[5, 0]");
            assert_eq!(call(agent, "[5, 10]"), (CorvidCallStatus::Ok, Some(answer.to_string())), "{agent}: the host is still running");
        }
        std::mem::forget(lib);
    }
}

/// A prompt route guard that fails inside a library returns a runtime error
/// to the host before the model is asked, and the host keeps running
/// (native prompt routes GR-2, library failures LF-4): the guard is lifted
/// into an agent the expansion calls and tests before the prompt.
#[test]
fn a_failing_route_guard_inside_a_library_returns_a_runtime_error() {
    let _guard = BUILD_LOCK.lock().expect("BUILD_LOCK poisoned");
    let built = build_library_from(
        r#"
model careful:
    temperature: 0.1

model quick:
    temperature: 0.7

prompt answer(question: String, per: Int) -> String:
    route:
        100 / per > 10 -> careful
        _ -> quick
    """Answer {question}"""

pub extern "c"
agent ask(question: String, per: Int) -> String:
    return answer(question, per)
"#,
    );
    unsafe {
        std::env::set_var("CORVID_MODEL", "mock-1");
        std::env::set_var("CORVID_TEST_MOCK_LLM", "1");
        std::env::set_var("CORVID_TEST_MOCK_LLM_REPLIES", r#"{"answer": "ok"}"#);
        let lib = Library::new(&built.path).expect("load library");
        let call_agent: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                usize,
                *mut *mut c_char,
                *mut usize,
                *mut u64,
                *mut CorvidApprovalRequired,
            ) -> CorvidCallStatus,
        > = lib.get(b"corvid_call_agent").expect("resolve corvid_call_agent");
        let call = |args: &str| {
            let agent = CString::new("ask").unwrap();
            let args = CString::new(args).unwrap();
            let mut result = std::ptr::null_mut();
            let mut result_len = 0usize;
            let mut approval = CorvidApprovalRequired {
                site_name: std::ptr::null(),
                predicate_json: std::ptr::null(),
                args_json: std::ptr::null(),
                rationale_prompt: std::ptr::null(),
            };
            let status = call_agent(
                agent.as_ptr(),
                args.as_ptr(),
                args.as_bytes().len(),
                &mut result,
                &mut result_len,
                std::ptr::null_mut(),
                &mut approval,
            );
            (status, (!result.is_null()).then(|| load_string(result)))
        };
        let (status, text) = call(r#"["why", 0]"#);
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("division by zero"), "{text:?}");
        assert_eq!(call(r#"["why", 5]"#), (CorvidCallStatus::Ok, Some("\"ok\"".to_string())), "the host is still running");
        std::env::remove_var("CORVID_TEST_MOCK_LLM");
        std::env::remove_var("CORVID_TEST_MOCK_LLM_REPLIES");
        std::env::remove_var("CORVID_MODEL");
        std::mem::forget(lib);
    }
}
