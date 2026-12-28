//! Both execution paths must agree with the expected answer, even when a
//! value or call crosses several module boundaries.
use corvid_driver::{
    compile_to_ir_with_config_at_path, run_ir_with_runtime, run_tests_at_path,
};
use corvid_runtime::{MockAdapter, Runtime};
use std::{fs, path::Path, process::Command, sync::Arc};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn modules_agree_on_the_interpreter_and_in_a_built_program() {
    for (name, count, expected) in [
        ("parcels", 10, "Milan: express 15, standard 10"),
        ("dispatch", 3, "Parcel 7: ready"),
    ] {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/modules_across_files")
            .join(name);
        let dir = tempfile::tempdir().unwrap();
        let files = fs::read_dir(&fixtures).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut copied = 0;
        for file in files {
            let file = file.unwrap();
            if file.path().extension().is_some_and(|ext| ext == "cor") {
                fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
                copied += 1;
            }
        }
        assert_eq!(copied, count, "{name}");
        let path = dir.path().join("main.cor");
        let source = fs::read_to_string(&path).unwrap();
        let ir = compile_to_ir_with_config_at_path(&source, &path, None)
            .unwrap_or_else(|errors| panic!("{name}: {errors:#?}"));
        let runtime = Runtime::builder()
            .llm(Arc::new(
                MockAdapter::new("mock-1").reply("describe", serde_json::json!("ready")),
            ))
            .default_model("mock-1")
            .build();
        let answer = run_ir_with_runtime(&ir, None, vec![], &runtime)
            .await
            .unwrap();
        let corvid_vm::Value::String(text) = answer else {
            panic!("{name}: expected text")
        };
        assert_eq!(&*text, expected, "{name}");
        let built = corvid_driver::build_native_to_disk_with(&path, &[], &corvid_driver::NativeBuildOptions::for_tests()).expect("build");
        let exe = built
            .output_path
            .unwrap_or_else(|| panic!("{name}: {:#?}", built.diagnostics));
        let out = Command::new(exe)
            .current_dir(dir.path())
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "ready")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8(out.stdout).unwrap().trim(),
            &*text,
            "{name}"
        );
        if name == "dispatch" {
            let report = run_tests_at_path(&path, &runtime).await.unwrap();
            assert_eq!(report.tests.len(), 2, "{report:?}");
            assert_eq!(report.exit_code(), 0, "{report:?}");
        }
    }
}
