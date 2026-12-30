//! A library that does not export `corvid_library_declare` is refused by
//! name on its first call, instead of running without its declared prices,
//! `traces:`, calc rules, tables and Python calls. A Windows library built
//! before 0.2.7 lacked the export and ran that way without a word.
//!
//! The test builds a library, then takes the function's name out of the
//! library's export table by renaming it in place (same length), so the
//! runtime's lookup finds nothing, exactly as a library missing the export
//! does. It calls through `corvid_call_agent`, which starts the runtime
//! before any exported wrapper runs.

use corvid_runtime::catalog::{CorvidApprovalRequired, CorvidCallStatus};
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};

const SOURCE: &str = "pub extern \"c\"\nagent answer(n: Int) -> Int:\n    return n + 1\n";

fn build_library(dir: &Path) -> PathBuf {
    let path = dir.join("main.cor");
    std::fs::write(&path, SOURCE).unwrap();
    let built = corvid_driver::build_target_to_disk(&path, corvid_driver::BuildTarget::Cdylib, false, false, &[], None)
        .expect("the library builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    built.output_path.expect("a library")
}

/// Take `name` out of the library's export table by renaming its entry in
/// place to a name of the same length, and say how many entries changed.
///
/// An ELF library's dynamic names and a Windows library's export names are
/// whole names between NUL bytes, so the last letter of each such `name`
/// becomes `X`. A macOS library's lookup reads its export trie, where a
/// name is spelled across the edges from the root, so there the trie is
/// walked to the name and the last letter of its final edge is changed.
fn hide_export(library: &Path, name: &str) -> usize {
    let mut bytes = std::fs::read(library).unwrap();
    let renamed = if cfg!(target_os = "macos") {
        hide_in_export_trie(&mut bytes, &format!("_{name}"))
    } else {
        let needle = format!("\0{name}\0");
        let needle = needle.as_bytes();
        let mut renamed = 0;
        let mut at = 0;
        while let Some(offset) = bytes[at..].windows(needle.len()).position(|w| w == needle) {
            let start = at + offset;
            bytes[start + needle.len() - 2] = b'X';
            renamed += 1;
            at = start + needle.len();
        }
        renamed
    };
    std::fs::write(library, bytes).unwrap();
    renamed
}

fn uleb(bytes: &[u8], at: &mut usize) -> usize {
    let (mut value, mut shift) = (0usize, 0);
    loop {
        let byte = bytes[*at];
        *at += 1;
        value |= ((byte & 0x7f) as usize) << shift;
        if byte & 0x80 == 0 {
            return value;
        }
        shift += 7;
    }
}

fn u32_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

/// Walk a 64-bit Mach-O library's export trie to `name` and change the last
/// letter of the edge that ends it. 1 when it was found, 0 when not.
fn hide_in_export_trie(bytes: &mut [u8], name: &str) -> usize {
    assert_eq!(u32_at(bytes, 0), 0xfeed_facf, "a 64-bit Mach-O library");
    let commands = u32_at(bytes, 16);
    let mut at = 32;
    let mut trie = None;
    for _ in 0..commands {
        let (command, size) = (u32_at(bytes, at), u32_at(bytes, at + 4));
        match command {
            // LC_DYLD_EXPORTS_TRIE: dataoff, datasize.
            0x8000_0033 => trie = Some(u32_at(bytes, at + 8)),
            // LC_DYLD_INFO_ONLY: export_off.
            0x8000_0022 if u32_at(bytes, at + 40) != 0 => trie = Some(u32_at(bytes, at + 40)),
            _ => {}
        }
        at += size;
    }
    let start = trie.expect("the library has an export trie");
    let mut node = start;
    let mut rest = name.as_bytes();
    while !rest.is_empty() {
        let mut at = node;
        let terminal = uleb(bytes, &mut at);
        at += terminal;
        let children = bytes[at];
        at += 1;
        let mut next = None;
        for _ in 0..children {
            let label_start = at;
            while bytes[at] != 0 {
                at += 1;
            }
            let label_end = at;
            at += 1;
            let child = uleb(bytes, &mut at);
            let label = &bytes[label_start..label_end];
            if rest.starts_with(label) {
                next = Some((label_end, child, label.len()));
                break;
            }
        }
        let Some((label_end, child, taken)) = next else { return 0 };
        rest = &rest[taken..];
        if rest.is_empty() {
            bytes[label_end - 1] = b'X';
            return 1;
        }
        node = start + child;
    }
    0
}

unsafe fn call(lib: &libloading::Library, agent: &str, args: &str) -> (CorvidCallStatus, Option<String>) {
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
    > = unsafe { lib.get(b"corvid_call_agent") }.expect("resolve corvid_call_agent");
    let agent = CString::new(agent).unwrap();
    let args = CString::new(args).unwrap();
    let mut result = std::ptr::null_mut();
    let mut result_len = 0usize;
    let mut approval = CorvidApprovalRequired {
        site_name: std::ptr::null(),
        predicate_json: std::ptr::null(),
        args_json: std::ptr::null(),
        rationale_prompt: std::ptr::null(),
    };
    let status = unsafe {
        call_agent(agent.as_ptr(), args.as_ptr(), args.as_bytes().len(), &mut result, &mut result_len, std::ptr::null_mut(), &mut approval)
    };
    let text = (!result.is_null()).then(|| unsafe { CStr::from_ptr(result) }.to_string_lossy().into_owned());
    (status, text)
}

#[test]
fn a_library_without_its_declaring_function_refuses_its_first_call_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let library = build_library(dir.path());
    let renamed = hide_export(&library, corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL);
    assert!(renamed > 0, "the library's export table names `{}`", corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL);
    #[cfg(target_os = "macos")]
    {
        // The edit breaks the library's signature; sign it again, as any
        // tool that changes a library on macOS must.
        let signed = std::process::Command::new("codesign").args(["--force", "--sign", "-"]).arg(&library).status().unwrap();
        assert!(signed.success());
    }
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        for _ in 0..2 {
            let (status, text) = call(&lib, "answer", "[1]");
            assert_eq!(status, CorvidCallStatus::RuntimeError, "the call is refused, not run: {text:?}");
            let text = text.unwrap_or_default();
            assert!(
                text.contains("this library does not export `corvid_library_declare`"),
                "the refusal names what is missing: {text}"
            );
        }
        std::mem::forget(lib);
    }
}

/// A host that calls an exported agent's own function, as one that links
/// the library statically does, runs the declarations through it first, so
/// the runtime looks nothing up and the call answers, even where the
/// function's name cannot be found. A later call through the catalog then
/// answers too.
///
/// Not on Linux: there the agent's own function reaches
/// `corvid_library_declare` through the library's own dynamic symbol table,
/// so renaming the name in the file breaks that call too ("undefined
/// symbol"), which a library missing only the export would not do. On
/// macOS and Windows the call is direct, and renaming hides only the
/// export. The refusal above runs on every platform.
#[cfg(not(target_os = "linux"))]
#[test]
fn a_host_that_calls_the_agent_itself_needs_no_lookup() {
    let dir = tempfile::tempdir().unwrap();
    let library = build_library(dir.path());
    assert!(hide_export(&library, corvid_abi::CORVID_LIBRARY_DECLARE_SYMBOL) > 0);
    #[cfg(target_os = "macos")]
    {
        let signed = std::process::Command::new("codesign").args(["--force", "--sign", "-"]).arg(&library).status().unwrap();
        assert!(signed.success());
    }
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        // The header's `int64_t answer(int64_t n, uint64_t* out_observation_handle)`.
        let answer: libloading::Symbol<unsafe extern "C" fn(i64, *mut u64) -> i64> = lib.get(b"answer").expect("resolve answer");
        assert_eq!(answer(1, std::ptr::null_mut()), 2, "the agent's own function declares, then answers");
        assert_eq!(call(&lib, "answer", "[1]"), (CorvidCallStatus::Ok, Some("2".to_string())));
        std::mem::forget(lib);
    }
}

#[test]
fn a_library_with_its_declaring_function_answers() {
    let dir = tempfile::tempdir().unwrap();
    let library = build_library(dir.path());
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        assert_eq!(call(&lib, "answer", "[1]"), (CorvidCallStatus::Ok, Some("2".to_string())));
        std::mem::forget(lib);
    }
}
