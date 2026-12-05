use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::process::Command;

use corvid_abi::{descriptor_to_embedded_bytes, emit_catalog_abi, EmitOptions};
use corvid_ast::File;
use corvid_c_header::{emit_header, HeaderOptions};
use corvid_codegen_cl::{build_library_to_disk, BuildTarget};
use corvid_ir::lower;
use corvid_resolve::{resolve, Resolved};
use corvid_syntax::{lex, parse_file};
use corvid_types::{typecheck, Checked, EffectRegistry};
use libloading::Library;

const BOOL_SRC: &str = r#"
pub extern "c"
agent refund_bot(ticket_id: String, amount: Float) -> Bool:
    return ticket_id == "vip" and amount > 10.0
"#;

const STRING_SRC: &str = r#"
pub extern "c"
agent echo_name(name: String) -> String:
    return name
"#;

const FLOAT_SRC: &str = r#"
pub extern "c"
agent echo_amount(amount: Float) -> Float:
    return amount
"#;

const GROUNDED_STRING_SRC: &str = r#"
effect retrieval:
    data: grounded

tool grounded_echo(name: String) -> Grounded<String> uses retrieval
tool lookup_suffix(name: String) -> Grounded<String> uses retrieval

pub extern "c"
agent grounded_lookup(name: String) -> Grounded<String>:
    return grounded_echo(name) + lookup_suffix("!")

pub extern "c"
agent grounded_shout(name: String) -> Grounded<String>:
    return "was NAME".replace("NAME", grounded_echo(name).trim().to_upper())

pub extern "c"
agent grounded_swap(name: String) -> Grounded<String>:
    return grounded_echo(name).replace("me", lookup_suffix("you"))
"#;

const GROUNDED_NUMBER_SRC: &str = r#"
effect retrieval:
    data: grounded

tool count_a(n: Int) -> Grounded<Int> uses retrieval
tool count_b(n: Int) -> Grounded<Int> uses retrieval
tool seen(n: Grounded<Int>) -> Grounded<Int> uses retrieval

pub extern "c"
agent first_count(a: Int, b: Int) -> Grounded<Int>:
    first = count_a(a)
    second = count_b(b)
    return first

pub extern "c"
agent both_counts(a: Int, b: Int) -> Grounded<Int>:
    first = count_a(a)
    second = count_b(b)
    return first + second

pub extern "c"
agent digits_of_first(a: Int, b: Int) -> Grounded<Int>:
    first = count_a(a)
    second = count_b(b)
    return first.to_string().length()

pub extern "c"
agent first_as_a_tool_sees_it(a: Int, b: Int) -> Grounded<Int>:
    first = count_a(a)
    second = count_b(b)
    return seen(first)
"#;

struct FrontendBundle {
    file: File,
    resolved: Resolved,
    checked: Checked,
    effect_registry: EffectRegistry,
    ir: corvid_ir::IrFile,
}

fn frontend_of(src: &str) -> FrontendBundle {
    let tokens = lex(src).expect("lex");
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
    let effect_registry = EffectRegistry::from_decls(&effect_decls);
    let ir = lower(&file, &resolved, &checked);
    FrontendBundle {
        file,
        resolved,
        checked,
        effect_registry,
        ir,
    }
}

fn embedded_descriptor_bytes(bundle: &FrontendBundle, src: &str) -> Vec<u8> {
    let descriptor = emit_catalog_abi(
        &bundle.file,
        &bundle.resolved,
        &bundle.checked,
        &bundle.ir,
        &bundle.effect_registry,
        &EmitOptions {
            source_path: "tests/cdylib_emission.cor",
            source_text: src,
            compiler_version: "0.6.0-phase22",
            generated_at: "1970-01-01T00:00:00Z",
        },
    );
    descriptor_to_embedded_bytes(&descriptor).expect("embed descriptor")
}

fn build_cdylib(src: &str, stem: &str) -> PathBuf {
    let bundle = frontend_of(src);
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join(stem);
    let embedded = embedded_descriptor_bytes(&bundle, src);
    let produced = build_library_to_disk(
        &bundle.ir,
        stem,
        &out,
        BuildTarget::Cdylib,
        &[],
        Some(embedded.as_slice()),
        None,
    )
    .expect("build cdylib");
    let keep = tmp.keep();
    assert!(keep.exists());
    produced
}

fn test_tools_lib_path() -> PathBuf {
    corvid_test_paths::linked_test_tools_staticlib()
}

fn build_cdylib_with_extra_libs(src: &str, stem: &str, extra_libs: &[PathBuf]) -> PathBuf {
    let bundle = frontend_of(src);
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join(stem);
    let embedded = embedded_descriptor_bytes(&bundle, src);
    let extra_lib_refs = extra_libs
        .iter()
        .map(|path| path.as_path())
        .collect::<Vec<_>>();
    let produced = build_library_to_disk(
        &bundle.ir,
        stem,
        &out,
        BuildTarget::Cdylib,
        &extra_lib_refs,
        Some(embedded.as_slice()),
        None,
    )
    .expect("build cdylib");
    let keep = tmp.keep();
    assert!(keep.exists());
    produced
}

fn build_staticlib(src: &str, stem: &str) -> PathBuf {
    let bundle = frontend_of(src);
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join(stem);
    let produced = build_library_to_disk(
        &bundle.ir,
        stem,
        &out,
        BuildTarget::Staticlib,
        &[],
        None,
        None,
    )
    .expect("build staticlib");
    let keep = tmp.keep();
    assert!(keep.exists());
    produced
}

fn load_library_leaked(path: &Path) -> &'static Library {
    // SAFETY: tests load a freshly-built library and intentionally keep it
    // resident for the life of the process. Repeated DLL unloads have been
    // flaky on Windows once the embedded runtime spins background state, and
    // that teardown noise is outside the ABI behavior this test is asserting.
    unsafe { Box::leak(Box::new(Library::new(path).expect("load shared library"))) }
}

#[test]
fn cdylib_target_produces_shared_library_file() {
    let produced = build_cdylib(BOOL_SRC, "refund_bot_cdylib");
    assert!(
        produced.exists(),
        "missing shared library: {}",
        produced.display()
    );
}

#[test]
fn cdylib_symbol_is_resolvable_via_dlopen() {
    let produced = build_cdylib(BOOL_SRC, "refund_bot_symbol");
    // SAFETY: test loads a library we just built and requests a known symbol.
    unsafe {
        let lib = load_library_leaked(&produced);
        let _: libloading::Symbol<unsafe extern "C" fn(*const c_char, f64, *mut u64) -> bool> =
            lib.get(b"refund_bot").expect("resolve symbol");
    }
}

#[test]
fn staticlib_target_produces_archive_file() {
    let produced = build_staticlib(BOOL_SRC, "refund_bot_static");
    assert!(produced.exists(), "missing archive: {}", produced.display());
    if cfg!(windows) {
        let compiler = cc::Build::new()
            .opt_level(0)
            .cargo_metadata(false)
            .cargo_warnings(false)
            .host(&target_lexicon::HOST.to_string())
            .target(&target_lexicon::HOST.to_string())
            .try_get_compiler()
            .expect("compiler");
        let lib_exe = compiler.path().with_file_name("lib.exe");
        let output = Command::new(lib_exe)
            .arg("/LIST")
            .arg(&produced)
            .output()
            .expect("list archive");
        assert!(output.status.success(), "lib /LIST failed");
    } else {
        let output = Command::new("ar")
            .arg("-t")
            .arg(&produced)
            .output()
            .expect("list archive");
        assert!(output.status.success(), "ar -t failed");
    }
}

#[test]
fn cdylib_minimal_c_harness_calls_and_returns_correct_value() {
    let bundle = frontend_of(BOOL_SRC);
    let tmp = tempfile::tempdir().unwrap();
    let stem = "refund_bot_harness";
    let requested = tmp.path().join(stem);
    let embedded = embedded_descriptor_bytes(&bundle, BOOL_SRC);
    let lib_path = build_library_to_disk(
        &bundle.ir,
        stem,
        &requested,
        BuildTarget::Cdylib,
        &[],
        Some(embedded.as_slice()),
        None,
    )
    .expect("build cdylib");
    let header = emit_header(
        &bundle.ir,
        &HeaderOptions {
            library_name: stem.into(),
        },
    );
    let header_path = tmp.path().join(format!("lib_{stem}.h"));
    std::fs::write(&header_path, header).unwrap();

    let harness_path = tmp.path().join("harness.c");
    std::fs::write(&harness_path, c_harness_source(&header_path, &lib_path)).unwrap();
    let harness_bin = compile_c_harness(&harness_path, tmp.path());

    let output = Command::new(&harness_bin).output().expect("run c harness");
    assert!(
        output.status.success(),
        "c harness failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("ok"));
}

#[test]
fn cdylib_string_param_roundtrip() {
    let produced = build_cdylib(STRING_SRC, "echo_name_cdylib");
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        let echo: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *mut u64) -> *const c_char,
        > = lib.get(b"echo_name").expect("resolve echo_name");
        let free: libloading::Symbol<unsafe extern "C" fn(*const c_char)> = lib
            .get(b"corvid_free_string")
            .expect("resolve corvid_free_string");
        let input = CString::new("Grüße").unwrap();
        let mut observation = 0u64;
        let output_ptr = echo(input.as_ptr(), &mut observation as *mut u64);
        assert_ne!(observation, 0);
        let output = CStr::from_ptr(output_ptr).to_str().unwrap().to_owned();
        free(output_ptr);
        assert_eq!(output, "Grüße");
    }
}

#[test]
fn cdylib_float_precision_preserved() {
    let produced = build_cdylib(FLOAT_SRC, "echo_amount_cdylib");
    // SAFETY: symbol is loaded from the just-built library and invoked with a valid f64.
    unsafe {
        let lib = load_library_leaked(&produced);
        let echo: libloading::Symbol<unsafe extern "C" fn(f64, *mut u64) -> f64> =
            lib.get(b"echo_amount").expect("resolve echo_amount");
        let input = 0.12345678912345678_f64;
        let mut observation = 0u64;
        let output = echo(input, &mut observation as *mut u64);
        assert_ne!(observation, 0);
        assert_eq!(output.to_bits(), input.to_bits());
    }
}

#[test]
fn cdylib_bool_maps_to_c99_bool_size() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("bool_size.c");
    std::fs::write(
        &source,
        "#include <stdbool.h>\nint main(void) { return sizeof(bool) == 1 ? 0 : 1; }\n",
    )
    .unwrap();
    let bin = compile_c_harness(&source, tmp.path());
    let output = Command::new(bin).output().expect("run bool size harness");
    assert!(output.status.success());
}

#[test]
fn cdylib_grounded_string_return_exposes_attestation_handle() {
    let tools_lib = test_tools_lib_path();
    let produced =
        build_cdylib_with_extra_libs(GROUNDED_STRING_SRC, "grounded_lookup_cdylib", &[tools_lib]);
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        let grounded_lookup: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *mut u64, *mut u64) -> *const c_char,
        > = lib
            .get(b"grounded_lookup")
            .expect("resolve grounded_lookup");
        let grounded_sources: libloading::Symbol<
            unsafe extern "C" fn(u64, *mut *const c_char, usize) -> i32,
        > = lib
            .get(b"corvid_grounded_sources")
            .expect("resolve corvid_grounded_sources");
        let grounded_confidence: libloading::Symbol<unsafe extern "C" fn(u64) -> f64> = lib
            .get(b"corvid_grounded_confidence")
            .expect("resolve corvid_grounded_confidence");
        let grounded_release: libloading::Symbol<unsafe extern "C" fn(u64)> = lib
            .get(b"corvid_grounded_release")
            .expect("resolve corvid_grounded_release");
        let free: libloading::Symbol<unsafe extern "C" fn(*const c_char)> = lib
            .get(b"corvid_free_string")
            .expect("resolve corvid_free_string");

        // The cdylib agent dispatches `grounded_echo` through
        // the runtime tool registry (target-conditional dispatch
        // shipped in `dfd98eb`), so the host must register a
        // callback for the tool BEFORE invoking the agent or the
        // cdylib panics at `corvid_invoke_tool_*` with
        // `corvid tool grounded_echo is not registered`. The
        // proc-macro-emitted Rust wrappers in the cdylib itself
        // are dead-stripped by the linker (see the cdylib link
        // path's doc comment for why), so the test provides its
        // own implementation matching the Rust tool's
        // return-the-input semantics. Same architectural shape
        // as the C-host integration in
        // `examples/shared_library_catalog/host_c/host.c`.
        type CorvidToolFn = unsafe extern "C" fn(
            args_json: *const c_char,
            args_len: usize,
            user_data: *mut std::ffi::c_void,
        ) -> *mut c_char;
        unsafe extern "C" fn echo_first_string_arg(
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
        let register_tool: libloading::Symbol<
            unsafe extern "C" fn(
                *const c_char,
                Option<CorvidToolFn>,
                *mut std::ffi::c_void,
            ),
        > = lib
            .get(b"corvid_register_tool")
            .expect("resolve corvid_register_tool");
        let tool_name = CString::new("grounded_echo").unwrap();
        register_tool(
            tool_name.as_ptr(),
            Some(echo_first_string_arg),
            std::ptr::null_mut(),
        );

        let suffix_tool = CString::new("lookup_suffix").unwrap();
        register_tool(suffix_tool.as_ptr(), Some(echo_first_string_arg), std::ptr::null_mut());

        let input = CString::new("lookup-me").unwrap();
        let mut handle = 0u64;
        let mut observation = 0u64;
        let output_ptr = grounded_lookup(
            input.as_ptr(),
            &mut handle as *mut u64,
            &mut observation as *mut u64,
        );
        assert_ne!(handle, 0);
        assert_ne!(observation, 0);
        let output = CStr::from_ptr(output_ptr).to_str().unwrap().to_owned();
        assert_eq!(output, "lookup-me!");

        let mut source_ptrs = [std::ptr::null(); 4];
        let count = grounded_sources(handle, source_ptrs.as_mut_ptr(), source_ptrs.len());
        assert_eq!(count, 2);
        assert_eq!(CStr::from_ptr(source_ptrs[1]).to_bytes(), b"lookup_suffix");
        let source = CStr::from_ptr(source_ptrs[0]).to_str().unwrap().to_owned();
        assert_eq!(source, "grounded_echo");
        let confidence = grounded_confidence(handle);
        assert!((confidence - 1.0).abs() < 1e-9);

        grounded_release(handle);
        free(output_ptr);

        // Grounded methods GM-2: a builtin method's result carries the
        // sources of its grounded receiver and arguments, as a host reads
        // them: one source through a chain and a grounded argument, and
        // two sources in operand order, receiver first.
        let mut grounded = |agent: &[u8], input: &str| -> (String, Vec<String>) {
            let call: libloading::Symbol<unsafe extern "C" fn(*const c_char, *mut u64, *mut u64) -> *const c_char> =
                lib.get(agent).expect("resolve the agent");
            let input = CString::new(input).unwrap();
            let (mut handle, mut observation) = (0u64, 0u64);
            let output_ptr = call(input.as_ptr(), &mut handle as *mut u64, &mut observation as *mut u64);
            assert_ne!(handle, 0, "a grounded result has a handle");
            let output = CStr::from_ptr(output_ptr).to_str().unwrap().to_owned();
            let mut source_ptrs = [std::ptr::null(); 4];
            let count = grounded_sources(handle, source_ptrs.as_mut_ptr(), source_ptrs.len());
            let sources = source_ptrs[..count as usize].iter().map(|s| CStr::from_ptr(*s).to_str().unwrap().to_owned()).collect();
            grounded_release(handle);
            free(output_ptr);
            (output, sources)
        };
        assert_eq!(grounded(b"grounded_shout", " lookup-me "), ("was LOOKUP-ME".to_string(), vec!["grounded_echo".to_string()]));
        assert_eq!(
            grounded(b"grounded_swap", "lookup-me"),
            ("lookup-you".to_string(), vec!["grounded_echo".to_string(), "lookup_suffix".to_string()])
        );
    }
}

/// Grounded methods GM-4a: a grounded number keeps its own sources in a
/// library. Returning the first of two grounded numbers gives the host the
/// first one's sources, and a sum gives both, in operand order. A built-in
/// method on a grounded number (GM-4b) reads the number and its result
/// carries that number's sources.
#[test]
fn cdylib_grounded_number_return_carries_its_own_sources() {
    let tools_lib = test_tools_lib_path();
    let produced = build_cdylib_with_extra_libs(GROUNDED_NUMBER_SRC, "grounded_number_cdylib", &[tools_lib]);
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        let grounded_sources: libloading::Symbol<unsafe extern "C" fn(u64, *mut *const c_char, usize) -> i32> =
            lib.get(b"corvid_grounded_sources").expect("resolve corvid_grounded_sources");
        let grounded_release: libloading::Symbol<unsafe extern "C" fn(u64)> =
            lib.get(b"corvid_grounded_release").expect("resolve corvid_grounded_release");
        type CorvidToolFn =
            unsafe extern "C" fn(args_json: *const c_char, args_len: usize, user_data: *mut std::ffi::c_void) -> *mut c_char;
        // Each tool answers with its one argument.
        unsafe extern "C" fn first_arg(args_json: *const c_char, args_len: usize, _user_data: *mut std::ffi::c_void) -> *mut c_char {
            let bytes = std::slice::from_raw_parts(args_json as *const u8, args_len);
            if bytes.len() < 2 || bytes[0] != b'[' || bytes[bytes.len() - 1] != b']' {
                return std::ptr::null_mut();
            }
            CString::new(bytes[1..bytes.len() - 1].to_vec()).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
        }
        let register_tool: libloading::Symbol<unsafe extern "C" fn(*const c_char, Option<CorvidToolFn>, *mut std::ffi::c_void)> =
            lib.get(b"corvid_register_tool").expect("resolve corvid_register_tool");
        for tool in ["count_a", "count_b"] {
            let name = CString::new(tool).unwrap();
            register_tool(name.as_ptr(), Some(first_arg), std::ptr::null_mut());
        }
        // GM-4c-3: a tool whose parameter is a grounded number is given
        // its JSON form, the number with its own sources. This one
        // answers 1 when its argument is 7 from `count_a` and nothing
        // from `count_b`, else 0.
        unsafe extern "C" fn seen(args_json: *const c_char, args_len: usize, _user_data: *mut std::ffi::c_void) -> *mut c_char {
            let text = String::from_utf8_lossy(std::slice::from_raw_parts(args_json as *const u8, args_len)).into_owned();
            let argument: Option<serde_json::Value> = serde_json::from_str::<Vec<serde_json::Value>>(&text).ok().and_then(|mut all| all.pop());
            let as_expected = argument.is_some_and(|argument| {
                argument["value"] == 7
                    && argument["sources"].as_array().is_some_and(|sources| sources.len() == 1 && sources[0]["name"] == "count_a")
            });
            CString::new(if as_expected { "1" } else { "0" }).map(CString::into_raw).unwrap_or(std::ptr::null_mut())
        }
        let seen_name = CString::new("seen").unwrap();
        register_tool(seen_name.as_ptr(), Some(seen), std::ptr::null_mut());
        let mut counted = |agent: &[u8]| -> (i64, Vec<String>) {
            let call: libloading::Symbol<unsafe extern "C" fn(i64, i64, *mut u64, *mut u64) -> i64> =
                lib.get(agent).expect("resolve the agent");
            let (mut handle, mut observation) = (0u64, 0u64);
            let number = call(7, 30, &mut handle as *mut u64, &mut observation as *mut u64);
            assert_ne!(handle, 0, "a grounded result has a handle");
            let mut source_ptrs = [std::ptr::null(); 4];
            let count = grounded_sources(handle, source_ptrs.as_mut_ptr(), source_ptrs.len());
            let sources = source_ptrs[..count as usize].iter().map(|s| CStr::from_ptr(*s).to_str().unwrap().to_owned()).collect();
            grounded_release(handle);
            (number, sources)
        };
        assert_eq!(counted(b"first_count"), (7, vec!["count_a".to_string()]), "the first number's own sources");
        assert_eq!(counted(b"both_counts"), (37, vec!["count_a".to_string(), "count_b".to_string()]), "both operands' sources");
        assert_eq!(counted(b"digits_of_first"), (1, vec!["count_a".to_string()]), "a method on the first number carries its sources");
        assert_eq!(counted(b"first_as_a_tool_sees_it"), (1, vec!["seen".to_string()]), "a tool is given the number with its own sources");
    }
}

fn compile_c_harness(source: &Path, out_dir: &Path) -> PathBuf {
    let compiler = cc::Build::new()
        .opt_level(0)
        .cargo_metadata(false)
        .cargo_warnings(false)
        .host(&target_lexicon::HOST.to_string())
        .target(&target_lexicon::HOST.to_string())
        .try_get_compiler()
        .expect("compiler");
    let output_path = if cfg!(windows) {
        out_dir.join("harness.exe")
    } else {
        out_dir.join("harness")
    };
    let mut cmd = Command::new(compiler.path());
    for (k, v) in compiler.env() {
        cmd.env(k, v);
    }
    if compiler.is_like_msvc() {
        cmd.arg(source)
            .arg(format!("/Fe:{}", output_path.display()));
    } else {
        cmd.arg(source)
            .arg("-Wall")
            .arg("-Wextra")
            .arg("-Werror")
            .arg("-ldl")
            .arg("-o")
            .arg(&output_path);
    }
    let output = cmd.output().expect("compile c harness");
    assert!(
        output.status.success(),
        "c harness compile failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output_path
}

fn c_harness_source(header_path: &Path, library_path: &Path) -> String {
    let header = header_path.to_string_lossy().replace('\\', "\\\\");
    let library = library_path.to_string_lossy().replace('\\', "\\\\");
    format!(
        r#"#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include "{header}"

#ifdef _WIN32
#include <windows.h>
int main(void) {{
    HMODULE lib = LoadLibraryA("{library}");
    if (!lib) return 1;
    bool (*refund_bot)(const char*, double, uint64_t*) =
        (bool (*)(const char*, double, uint64_t*))GetProcAddress(lib, "refund_bot");
    if (!refund_bot) return 2;
    uint64_t observation = 0;
    if (!refund_bot("vip", 20.0, &observation)) return 3;
    if (observation == 0) return 4;
    FreeLibrary(lib);
    puts("ok");
    return 0;
}}
#else
#include <dlfcn.h>
int main(void) {{
    void* lib = dlopen("{library}", RTLD_NOW);
    if (!lib) return 1;
    bool (*refund_bot)(const char*, double, uint64_t*) =
        (bool (*)(const char*, double, uint64_t*))dlsym(lib, "refund_bot");
    if (!refund_bot) return 2;
    uint64_t observation = 0;
    if (!refund_bot("vip", 20.0, &observation)) return 3;
    if (observation == 0) return 4;
    dlclose(lib);
    puts("ok");
    return 0;
}}
#endif
"#
    )
}

/// 33Q12c acceptance — maintainer-as-reviewer-2026-06-05 Minor.
/// Pre-33Q12c, building a cdylib from a source with NO
/// `pub extern "c"` agent produced this error:
///
/// ```text
/// error: [0..0] native codegen does not yet support: library targets require at least one `pub extern "c"` agent
/// ```
///
/// Two complaints: (1) the `[0..0]` span is a zero-width anchor at
/// the file start — useless for a reviewer trying to locate where
/// to add the keyword, (2) the "not yet support: library targets
/// require..." phrasing reads awkwardly because of the colon's
/// parse. 33Q12c fixes both:
///
/// - When the file has any agent, the diagnostic anchors at the
///   first agent's span so the reviewer's editor can highlight
///   "add `pub extern \"c\"` to this agent".
/// - The message names what the user must do AND references
///   `docs/reference/exported-abi.md` for the full ABI surface.
#[test]
fn cdylib_missing_pub_extern_c_error_anchors_at_first_agent_and_names_doc_page() {
    // Source has one agent that is NOT `pub extern "c"` — the error
    // should fire and anchor at that agent's span.
    const SRC: &str = "agent foo(x: Int) -> Int:\n    return x\n";
    let bundle = frontend_of(SRC);
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("missing_extern_test");

    let err = build_library_to_disk(
        &bundle.ir,
        "missing_extern_test",
        &out,
        BuildTarget::Cdylib,
        &[],
        None,
        None,
    )
    .expect_err("must error when no pub extern \"c\" agent is declared");

    // Assertion 1: error message must point reviewers at the doc page
    // we created in 33Q12c.
    let msg = format!("{err}");
    assert!(
        msg.contains("exported-abi.md"),
        "error message must reference docs/reference/exported-abi.md \
         so the reviewer can read up on the ABI surface. got: {msg}"
    );

    // Assertion 2: the span anchor must NOT be the prior `[0..0]`
    // zero-width-at-file-start. The agent is on the first line so
    // the new anchor falls inside the first ~40 characters.
    let first_agent_span = bundle.ir.agents[0].span;
    assert!(
        !msg.starts_with("[0..0]"),
        "33Q12c MUST point the span away from `[0..0]` toward the \
         first agent's actual location ({first_agent_span:?}). \
         got: {msg}"
    );

    // Assertion 3: the message must name what the operator should
    // do (add `pub extern \"c\"`), not just complain.
    assert!(
        msg.contains("pub extern \"c\""),
        "error must name the missing construct verbatim so the \
         operator can grep for it. got: {msg}"
    );
}

const STRUCT_BOUNDARY_SRC: &str = r#"
type Ticket:
    id: String
    amount: Int

type Receipt:
    ok: Bool
    note: String

pub extern "c"
agent finalize_ticket(ticket: Ticket @borrowed) -> Receipt:
    return Receipt(true, ticket.id)
"#;

/// Slice 33Q8 acceptance — the headline lift. `pub extern "c"` agents
/// with struct parameters AND struct returns must build into a cdylib,
/// dlopen, and round-trip through the C ABI as JSON-encoded strings.
///
/// Pre-33Q8 the typechecker rejected `agent finalize_ticket(ticket:
/// Ticket) -> Receipt` outright with `extern \"c\" agent uses
/// unsupported ABI type `struct` in parameter`. The reviewer's
/// production HTTP backend (any shape that takes a structured
/// request and returns a structured response) was killed at the
/// signed-cdylib boundary. 33Q8 lifts the rejection by reusing
/// 20n-C's struct decoder/encoder at the C ABI boundary: the
/// param arrives as `const char* /* JSON */`, the wrapper decodes
/// it; the return leaves as `const char* /* JSON */`, the caller
/// frees via `corvid_free_string`.
#[test]
fn cdylib_struct_param_and_return_roundtrip_via_json() {
    let produced = build_cdylib(STRUCT_BOUNDARY_SRC, "finalize_ticket_cdylib");
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        let finalize: libloading::Symbol<
            unsafe extern "C" fn(*const c_char, *mut u64) -> *const c_char,
        > = lib
            .get(b"finalize_ticket")
            .expect("resolve finalize_ticket");
        let free: libloading::Symbol<unsafe extern "C" fn(*const c_char)> = lib
            .get(b"corvid_free_string")
            .expect("resolve corvid_free_string");

        let input = CString::new(r#"{"id":"vip-007","amount":42}"#).unwrap();
        let mut observation = 0u64;
        let output_ptr = finalize(input.as_ptr(), &mut observation as *mut u64);
        assert!(!output_ptr.is_null(), "extern wrapper returned NULL");
        assert_ne!(observation, 0, "observation handle was not populated");
        let output = CStr::from_ptr(output_ptr).to_str().unwrap().to_owned();
        free(output_ptr);

        // Acceptance: the returned JSON parses, has the right
        // fields, and propagates the input id into the note (the
        // agent body returns `Receipt(true, ticket.id)` so the
        // note must equal the input id — proves both decode AND
        // encode actually marshal the user-provided value through
        // the wrapper without dropping it).
        let parsed: serde_json::Value =
            serde_json::from_str(&output).expect("parse returned JSON");
        assert_eq!(parsed["ok"], serde_json::Value::Bool(true));
        assert_eq!(parsed["note"], serde_json::Value::String("vip-007".into()));
    }
}

/// Slice 33Q8 — the emitted C header must document the struct
/// boundary as a `const char*` (JSON) carrying a JSON schema
/// block-comment so a C caller knows what to send / decode without
/// reading the .cor source.
#[test]
fn cdylib_struct_boundary_c_header_documents_json_schema() {
    let bundle = frontend_of(STRUCT_BOUNDARY_SRC);
    let header = emit_header(
        &bundle.ir,
        &HeaderOptions {
            library_name: "finalize_ticket".into(),
        },
    );

    // The parameter must travel as `const char*` not as a C struct
    // mirror.
    assert!(
        header.contains("const char* ticket"),
        "header must declare struct param as `const char*` JSON. got:\n{header}"
    );
    // The return must travel as `const char*` not as a C struct.
    assert!(
        header.contains("const char* finalize_ticket("),
        "header must declare struct return as `const char*` JSON. got:\n{header}"
    );
    // Both param + return must carry a JSON-schema block comment so
    // the C caller knows the shape (per the slice's prompt-format
    // re-use clause).
    assert!(
        header.contains("// JSON shape for parameter `ticket`:"),
        "header must emit parameter JSON-schema comment. got:\n{header}"
    );
    assert!(
        header.contains("// JSON shape for return value `return`:"),
        "header must emit return JSON-schema comment. got:\n{header}"
    );
    // The schemas must reference the actual field names — proves the
    // schema was generated from the real Type, not stubbed.
    assert!(
        header.contains("\"amount\""),
        "schema for parameter must mention the `amount` field. got:\n{header}"
    );
    assert!(
        header.contains("\"note\""),
        "schema for return value must mention the `note` field. got:\n{header}"
    );
}

const RENAMED_BOUNDARY_SRC: &str = r#"
@json(case: camel)
type Ticket:
    ticket_id: String
    @json(key: "amount-cents")
    amount_cents: Int

@json(case: camel)
type Receipt:
    is_ok: Bool
    note_text: String
"#;

/// The JSON keys in the header's schema for `ty_name`'s boundary role.
fn header_schema_keys(header: &str, role_heading: &str) -> std::collections::BTreeSet<String> {
    let start = header.find(role_heading).unwrap_or_else(|| panic!("`{role_heading}` in:\n{header}"));
    let schema: String = header[start + role_heading.len()..]
        .lines()
        .skip(1)
        .take_while(|line| line.starts_with("//   "))
        .map(|line| line.trim_start_matches("//   "))
        .collect::<Vec<_>>()
        .join("\n");
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap_or_else(|err| panic!("schema JSON: {err}\n{schema}"));
    schema["properties"].as_object().expect("properties").keys().cloned().collect()
}

/// A record crossing the C ABI is its public JSON form, and the header
/// documents exactly that form: renamed by `@json(case:)` and
/// `@json(key:)` through the one key rule `to_json()` uses. The header's
/// keys, the keys a host sends, and the keys it receives are one set.
#[test]
fn a_renamed_record_crosses_the_c_abi_under_the_keys_the_header_documents() {
    let src = format!(
        "{RENAMED_BOUNDARY_SRC}\npub extern \"c\"\nagent finalize_ticket(ticket: Ticket @borrowed) -> Receipt:\n    return Receipt(true, ticket.ticket_id)\n"
    );
    let bundle = frontend_of(&src);
    let header = emit_header(&bundle.ir, &HeaderOptions { library_name: "renamed_ticket".into() });
    let sent_keys = header_schema_keys(&header, "// JSON shape for parameter `ticket`:");
    let returned_keys = header_schema_keys(&header, "// JSON shape for return value `return`:");
    assert_eq!(sent_keys, ["amount-cents", "ticketId"].map(String::from).into_iter().collect());
    assert_eq!(returned_keys, ["isOk", "noteText"].map(String::from).into_iter().collect());

    let produced = build_cdylib(&src, "renamed_ticket_cdylib");
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        let finalize: libloading::Symbol<unsafe extern "C" fn(*const c_char, *mut u64) -> *const c_char> =
            lib.get(b"finalize_ticket").expect("resolve finalize_ticket");
        let free: libloading::Symbol<unsafe extern "C" fn(*const c_char)> =
            lib.get(b"corvid_free_string").expect("resolve corvid_free_string");
        let input = CString::new(r#"{"ticketId":"vip-007","amount-cents":42}"#).unwrap();
        let mut observation = 0u64;
        let output_ptr = finalize(input.as_ptr(), &mut observation as *mut u64);
        assert!(!output_ptr.is_null(), "extern wrapper returned NULL");
        let output = CStr::from_ptr(output_ptr).to_str().unwrap().to_owned();
        free(output_ptr);
        // The public form `to_json()` writes: sorted keys, renamed.
        assert_eq!(output, r#"{"isOk":true,"noteText":"vip-007"}"#);
        let parsed: serde_json::Value = serde_json::from_str(&output).unwrap();
        let keys: std::collections::BTreeSet<String> = parsed.as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, returned_keys, "the keys received are the keys the header documents");
    }
}

/// Nested records, lists and options cross the C ABI as public JSON in
/// both directions, through the same plan `from_json` and `to_json` use.
#[test]
fn nested_records_lists_and_options_cross_the_c_abi() {
    let src = r#"
type Line:
    sku: String
    qty: Int

type Order:
    id: String
    lines: List<Line>
    note: Option<String>

pub extern "c"
agent skus(order: Order @borrowed) -> List<String>:
    out: List<String> = []
    for line in order.lines:
        out = out + [line.sku]
    return out

pub extern "c"
agent first_line(order: Order @borrowed) -> Option<Line>:
    for line in order.lines:
        return Some(line)
    return None
"#;
    let produced = build_cdylib(src, "nested_order_cdylib");
    // SAFETY: symbols are loaded from the just-built library and invoked with valid ABI values.
    unsafe {
        let lib = load_library_leaked(&produced);
        type Call = unsafe extern "C" fn(*const c_char, *mut u64) -> *const c_char;
        let skus: libloading::Symbol<Call> = lib.get(b"skus").expect("resolve skus");
        let first_line: libloading::Symbol<Call> = lib.get(b"first_line").expect("resolve first_line");
        let free: libloading::Symbol<unsafe extern "C" fn(*const c_char)> =
            lib.get(b"corvid_free_string").expect("resolve corvid_free_string");
        let call = |f: &libloading::Symbol<Call>, json: &str| {
            let input = CString::new(json).unwrap();
            let mut observation = 0u64;
            let out = f(input.as_ptr(), &mut observation as *mut u64);
            assert!(!out.is_null());
            let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
            free(out);
            text
        };
        let order = r#"{"id":"o-1","lines":[{"sku":"a","qty":1},{"sku":"b","qty":2}],"note":null}"#;
        assert_eq!(call(&skus, order), r#"["a","b"]"#);
        assert_eq!(call(&first_line, order), r#"{"qty":1,"sku":"a"}"#);
        assert_eq!(call(&first_line, r#"{"id":"o-2","lines":[],"note":"empty"}"#), "null");
    }
}


const SPIN_SRC: &str = r#"
pub extern "c"
agent spin(n: Int) -> Int:
    total = 0
    i = 0
    while i < n:
        total = (total + i * 7) % 1000003
        i = i + 1
    return total
"#;

/// The cost of library failures LF-3: in a library, each integer operation
/// is followed by a test of the pending slot, so a failure returns to the
/// host instead of trapping. This runs the same arithmetic loop as a
/// binary (which traps, with no tests) and through a library's exported
/// symbol, and prints nanoseconds per iteration. Run it with
/// `cargo test -p corvid-codegen-cl --release --test cdylib_emission library_arithmetic_cost -- --ignored --nocapture`.
#[test]
#[ignore]
fn library_arithmetic_cost() {
    const N: i64 = 50_000_000;
    let tmp = tempfile::tempdir().unwrap();
    let binary = |n: i64, stem: &str| {
        let src = format!("{SPIN_SRC}\nagent main() -> Int:\n    return spin({n})\n");
        let bundle = frontend_of(&src);
        corvid_codegen_cl::build_native_to_disk(&bundle.ir, stem, &tmp.path().join(stem), &[test_tools_lib_path().as_path()])
            .expect("build binary")
    };
    let timed = |path: &Path| {
        let start = std::time::Instant::now();
        let output = Command::new(path).output().expect("run binary");
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        (start.elapsed(), String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    let (startup, _) = timed(&binary(1, "spin_once"));
    let (binary_total, binary_answer) = timed(&binary(N, "spin_many"));
    let binary_ns = (binary_total.saturating_sub(startup)).as_nanos() as f64 / N as f64;

    let library = load_library_leaked(&build_cdylib(SPIN_SRC, "spin_lib"));
    let spin: libloading::Symbol<unsafe extern "C" fn(i64, *mut u64) -> i64> =
        unsafe { library.get(b"spin").expect("resolve spin") };
    let mut observation = 0u64;
    unsafe { spin(1, &mut observation) };
    let start = std::time::Instant::now();
    let library_answer = unsafe { spin(N, &mut observation) };
    let library_ns = start.elapsed().as_nanos() as f64 / N as f64;

    assert_eq!(library_answer.to_string(), binary_answer, "both compute the same total");
    println!(
        "LF-3 cost: binary {binary_ns:.2} ns/iteration, library {library_ns:.2} ns/iteration ({:+.0}%)",
        (library_ns / binary_ns - 1.0) * 100.0
    );
}
