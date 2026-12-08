//! B51: `import model` and `Tensor` through the driver. A model file is
//! opened when the program is checked, a call is typed against the
//! signature it declares, the interpreter runs it, and `@budget` charges
//! what its import declares. The model is built in the test.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::{Path, PathBuf};

fn project(main: &str, model: Option<&[u8]>) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    if let Some(bytes) = model {
        std::fs::write(dir.path().join("models").join("linear.onnx"), bytes).unwrap();
    }
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    (dir, path)
}

fn errors(main: &str, path: &Path) -> Vec<String> {
    match compile_to_ir_with_config_at_path(main, path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

const HEADER: &str = "import model \"models/linear.onnx\" as scorer effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n";

#[cfg(feature = "local-models")]
mod with_local_models {
    use super::*;
    use corvid_driver::run_ir_with_runtime;
    use corvid_models::testing::linear_model;

    #[tokio::test]
    async fn a_model_is_called_with_a_tensor_and_runs_with_exact_results() {
        let main = format!(
            "{HEADER}agent main() -> List<Float>:\n    x = Tensor.float32([1.0, 1.0], [1, 2])\n    y = scorer(x)\n    return y.to_list()\n"
        );
        let (_dir, path) = project(&main, Some(&linear_model()));
        let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::Runtime::builder().build();
        let out = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
        assert_eq!(out.to_string(), "[14.0, 26.0]");
    }

    /// Native local models NL-2b: a model with one output runs natively and
    /// answers as on the interpreter. `corvid build` places it beside the
    /// binary, and a binary whose model was replaced or removed refuses to
    /// start, naming the model and the file.
    #[test]
    fn a_model_runs_natively_and_its_binary_refuses_another_file() {
        let main = format!(
            "{HEADER}agent main() -> List<Float>:\n    x = Tensor.float32([1.0, 1.0], [1, 2])\n    y = scorer(x)\n    return y.to_list()\n"
        );
        let (_dir, path) = project(&main, Some(&linear_model()));
        let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
        assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
        let binary = built.output_path.expect("a binary");
        let placed = binary.parent().unwrap().join("models").join("linear.onnx");
        assert!(placed.exists(), "the model is placed beside the binary");
        let run = |binary: &Path| std::process::Command::new(binary).output().expect("runs");

        let output = run(&binary);
        assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[14.0,26.0]");

        // A different file at the same path: removed first, so the source's
        // file, which the placed one may be a hard link to, is untouched.
        std::fs::remove_file(&placed).unwrap();
        std::fs::write(&placed, b"not the model").unwrap();
        let output = run(&binary);
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("the model `scorer`") && stderr.contains("linear.onnx"), "{stderr}");

        std::fs::remove_file(&placed).unwrap();
        let output = run(&binary);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be opened at"), "{}", String::from_utf8_lossy(&output.stderr));
    }

    /// An imported module imports its own model, relative to its file,
    /// and its calls are typed against it, run, traced under the alias and
    /// replayed, as the program's own are.
    #[tokio::test]
    async fn an_imported_module_imports_its_own_model() {
        let main = "import \"./lib/scoring\" use score\n\nagent main() -> List<Float>:\n    return score(1.0, 1.0)\n";
        let (dir, path) = project(main, Some(&linear_model()));
        std::fs::create_dir_all(dir.path().join("lib")).unwrap();
        std::fs::write(
            dir.path().join("lib").join("scoring.cor"),
            "import model \"../models/linear.onnx\" as scorer effects: local_inference\n\n\
             effect local_inference:\n    cost: $0.01\n\n\
             public agent score(a: Float, b: Float) -> List<Float>:\n    return scorer(Tensor.float32([a, b], [1, 2])).to_list()\n",
        )
        .unwrap();
        let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
        let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
        let out = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
        assert_eq!(out.to_string(), "[14.0, 26.0]");
        let trace = runtime.tracer().path().to_path_buf();
        drop(runtime);
        let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
        assert!(
            events.iter().any(|e| matches!(e, corvid_trace_schema::TraceEvent::ModelCall { model, .. } if model == "scorer")),
            "the trace names the alias, never the module's path"
        );
        let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
        assert_eq!(run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays").to_string(), out.to_string());

        // A shape that does not fit is still a compile error, inside the module.
        std::fs::write(
            dir.path().join("lib").join("scoring.cor"),
            "import model \"../models/linear.onnx\" as scorer\n\n\
             public agent score(a: Float, b: Float) -> List<Float>:\n    return scorer(Tensor.float32([a, b, a], [1, 3])).to_list()\n",
        )
        .unwrap();
        let found = errors(main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0242]")), "{found:#?}");
    }

    /// Native local models NL-6: a model an imported module imports runs
    /// natively too, placed beside the binary under the module's directory
    /// from the program's root, and found by that module's path, so two
    /// modules may each import a different file as `scorer`.
    #[test]
    fn a_model_an_imported_module_imports_runs_natively() {
        let main = "import \"./lib/scoring\" use score\nimport \"./lib/other/doubling\" use doubled\n\n\
                    agent main() -> List<Float>:\n    return score(1.0, 1.0) + doubled(1.0, 2.5)\n";
        let (dir, path) = project(main, Some(&linear_model()));
        std::fs::create_dir_all(dir.path().join("lib").join("other").join("models")).unwrap();
        std::fs::write(
            dir.path().join("lib").join("scoring.cor"),
            "import model \"../models/linear.onnx\" as scorer effects: local_inference\n\n\
             effect local_inference:\n    cost: $0.01\n\n\
             public agent score(a: Float, b: Float) -> List<Float>:\n    return scorer(Tensor.float32([a, b], [1, 2])).to_list()\n",
        )
        .unwrap();
        // Another module imports a different file under the same alias.
        std::fs::write(
            dir.path().join("lib").join("other").join("models").join("pair.onnx"),
            corvid_models::testing::two_output_model("doubled", "negated"),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("lib").join("other").join("doubling.cor"),
            "import model \"models/pair.onnx\" as scorer effects: local_inference\n\n\
             effect local_inference:\n    cost: $0.01\n\n\
             public agent doubled(a: Float, b: Float) -> List<Float>:\n    return scorer(Tensor.float32([a, b], [1, 2])).doubled.to_list()\n",
        )
        .unwrap();
        let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
        assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
        let binary = built.output_path.expect("a binary");
        let beside = binary.parent().unwrap();
        assert!(beside.join("models").join("linear.onnx").exists(), "lib/../models is the program's models folder");
        assert!(beside.join("lib").join("other").join("models").join("pair.onnx").exists(), "placed under the module's directory");
        let output = std::process::Command::new(&binary).output().expect("runs");
        assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[14.0,26.0,2.0,5.0]");
        let image = std::fs::read(&binary).unwrap();
        let root = dir.path().canonicalize().unwrap();
        assert!(
            !image.windows(root.as_os_str().len()).any(|window| window == root.as_os_str().as_encoded_bytes()),
            "the binary holds no path of the build machine"
        );
    }

    /// A module outside the program's directory has no place beside the
    /// binary, so a native build of a program calling its model is refused
    /// by name rather than built to fail at startup (NL-6).
    #[test]
    fn a_model_a_module_outside_the_program_imports_is_refused_natively() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("app");
        let shared = dir.path().join("shared");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(shared.join("models")).unwrap();
        std::fs::write(shared.join("models").join("linear.onnx"), linear_model()).unwrap();
        std::fs::write(
            shared.join("scoring.cor"),
            "import model \"models/linear.onnx\" as scorer effects: local_inference\n\n\
             effect local_inference:\n    cost: $0.01\n\n\
             public agent score(a: Float, b: Float) -> List<Float>:\n    return scorer(Tensor.float32([a, b], [1, 2])).to_list()\n",
        )
        .unwrap();
        let path = app.join("main.cor");
        std::fs::write(&path, "import \"../shared/scoring\" use score\n\nagent main() -> List<Float>:\n    return score(1.0, 1.0)\n").unwrap();
        let said = match corvid_driver::build_native_to_disk(&path, &[]) {
            Ok(built) => format!("{:?}", built.diagnostics),
            Err(error) => format!("{error:#}"),
        };
        assert!(said.contains("outside the program's directory"), "{said}");
    }

    #[test]
    fn a_shape_that_does_not_fit_is_a_compile_error() {
        let main = format!(
            "{HEADER}agent main() -> List<Float>:\n    x = Tensor.float32([1.0, 1.0, 1.0], [1, 3])\n    return scorer(x).to_list()\n"
        );
        let (_dir, path) = project(&main, Some(&linear_model()));
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0242]") && e.contains("Tensor<Float32, [batch, 2]>") && e.contains("not 3")), "{found:#?}");
    }

    #[test]
    fn a_pinned_model_that_changed_is_refused() {
        let pinned = HEADER.replace("as scorer", &format!("hash:sha256:\"{}\" as scorer", "0".repeat(64)));
        let main = format!("{pinned}agent main() -> Int:\n    return 1\n");
        let (_dir, path) = project(&main, Some(&linear_model()));
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0340]") && e.contains("has changed")), "{found:#?}");

        let right = HEADER.replace("as scorer", &format!("hash:sha256:\"{}\" as scorer", corvid_models::sha256_hex(&linear_model())));
        let main = format!("{right}agent main() -> Int:\n    return 1\n");
        let (_dir, path) = project(&main, Some(&linear_model()));
        assert_eq!(errors(&main, &path), Vec::<String>::new(), "the right pin checks");
    }

    #[test]
    fn a_budget_charges_what_the_model_import_declares() {
        let main = format!(
            "{HEADER}@budget($0.015)\nagent main() -> List<Float>:\n    x = Tensor.float32([1.0, 1.0], [1, 2])\n    first = scorer(x)\n    return scorer(first).to_list()\n"
        );
        let (_dir, path) = project(&main, Some(&linear_model()));
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0250]")), "two calls at $0.01 exceed $0.015: {found:#?}");
    }
}

#[test]
fn a_missing_model_file_is_refused_at_the_import() {
    let main = format!("{HEADER}agent main() -> Int:\n    return 1\n");
    let (_dir, path) = project(&main, None);
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0339]")), "{found:#?}");
}

#[test]
fn an_unknown_tensor_element_is_a_compile_error() {
    let main = "agent main(x: Tensor<Float16, [2]>) -> Int:\n    return 1\n";
    let (_dir, path) = project(main, None);
    let found = errors(main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0241]") && e.contains("Float16")), "{found:#?}");
}

/// Without the feature, a model import is refused by name, never run some
/// other way.
#[cfg(not(feature = "local-models"))]
#[test]
fn without_local_models_a_model_import_is_refused_with_how_to_get_them() {
    let main = format!("{HEADER}agent main() -> Int:\n    return 1\n");
    let (_dir, path) = project(&main, Some(b"anything"));
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0339]") && e.contains("--features local-models")), "{found:#?}");
}
