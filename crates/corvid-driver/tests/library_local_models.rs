//! Native local models NL-5: a compiled library runs the models it imports.
//! `corvid build --target=cdylib` places each model beside the library,
//! the library's first call opens and hash-checks it there, and a host
//! calling through the C ABI gets the model's answer. A model the library
//! cannot open, and a call the model refuses, return to the host as the
//! call's status while the host keeps running.
#![cfg(feature = "local-models")]

use corvid_models::testing::linear_model;
use corvid_runtime::catalog::{CorvidApprovalRequired, CorvidCallStatus};
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};

const SOURCE: &str = "import model \"models/linear.onnx\" as scorer effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n\
                      pub extern \"c\"\n\
                      agent score(width: Int) -> String:\n    \
                      values: List<Float> = []\n    \
                      for i in [0, 1, 2, 3]:\n        \
                      if i < width:\n            \
                      values = values + [1.0]\n    \
                      return scorer(Tensor.float32(values, [1, width])).to_list().to_json()\n";

/// The library built from `SOURCE` beside its model, in a fresh directory.
fn build_library() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models").join("linear.onnx"), linear_model()).unwrap();
    let source = dir.path().join("main.cor");
    std::fs::write(&source, SOURCE).unwrap();
    let built = corvid_driver::build_target_to_disk(&source, corvid_driver::BuildTarget::Cdylib, false, false, &[], None)
        .expect("the library builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let library = built.output_path.expect("a library");
    (dir, library)
}

/// `corvid_call_agent("score", args)`: its status and result text.
unsafe fn call(lib: &libloading::Library, args: &str) -> (CorvidCallStatus, Option<String>) {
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
    let agent = CString::new("score").unwrap();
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

fn models_beside(library: &Path) -> PathBuf {
    library.parent().unwrap().join("models").join("linear.onnx")
}

#[test]
fn a_library_runs_its_model_and_returns_a_call_the_model_refuses() {
    let (_dir, library) = build_library();
    assert!(models_beside(&library).exists(), "the build places the model beside the library");
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        assert_eq!(call(&lib, "[2]"), (CorvidCallStatus::Ok, Some("\"[14.0,26.0]\"".to_string())));
        // Three values where the model takes two: a runtime error the
        // model raises, returned to the host.
        let (status, text) = call(&lib, "[3]");
        assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
        assert!(text.as_deref().unwrap_or("").contains("scorer"), "names the model: {text:?}");
        assert_eq!(call(&lib, "[2]"), (CorvidCallStatus::Ok, Some("\"[14.0,26.0]\"".to_string())), "the host is still running");
        std::mem::forget(lib);
    }
}

#[test]
fn a_library_whose_model_is_missing_refuses_each_call_until_it_is_placed() {
    let (_dir, library) = build_library();
    let placed = models_beside(&library);
    let kept = std::fs::read(&placed).unwrap();
    std::fs::remove_file(&placed).unwrap();
    unsafe {
        let lib = libloading::Library::new(&library).expect("load the library");
        for _ in 0..2 {
            let (status, text) = call(&lib, "[2]");
            assert_eq!(status, CorvidCallStatus::RuntimeError, "{text:?}");
            let text = text.unwrap_or_default();
            assert!(text.contains("the model `scorer`") && text.contains("linear.onnx"), "{text}");
        }
        std::fs::write(&placed, kept).unwrap();
        assert_eq!(call(&lib, "[2]"), (CorvidCallStatus::Ok, Some("\"[14.0,26.0]\"".to_string())), "the host placed it and the call runs");
        std::mem::forget(lib);
    }
}
