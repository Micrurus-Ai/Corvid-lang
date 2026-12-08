//! Native model inference N6: a model with several outputs. A call returns
//! `model.Outputs`, a record with a field per output, named and typed as
//! the file declares them; the model runs once. The type is written
//! `model.Outputs` and belongs to its model. An output whose name cannot
//! be a field is refused by name. The models are built in the test.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::{linear_model, two_output_model};
use std::path::{Path, PathBuf};

fn project(main: &str, model: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models").join("pair.onnx"), model).unwrap();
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

const HEADER: &str = "import model \"models/pair.onnx\" as pair effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n";

/// The call's record, its fields read by name, passed to a function that
/// takes `pair.Outputs`, encoded as JSON, traced once and replayed
/// without the model.
#[tokio::test]
async fn a_call_returns_a_record_of_every_output_traced_and_replayed() {
    let main = format!(
        "{HEADER}agent negated(found: pair.Outputs) -> List<Float>:\n    return found.negated.to_list()\n\n\
         agent main() -> String:\n    found = pair(Tensor.float32([1.0, 2.5], [1, 2]))\n    \
         doubled = found.doubled.to_list()\n    \
         return found.to_json()\n"
    );
    let (dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let out = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let corvid_vm::Value::String(json) = &out else { panic!("expected text, got {out:?}") };
    assert_eq!(
        &**json,
        r#"{"doubled":{"data":[2.0,5.0],"element":"Float32","shape":[1,2]},"negated":{"data":[-1.0,-2.5],"element":"Float32","shape":[1,2]}}"#
    );
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    let calls = events.iter().filter(|e| matches!(e, corvid_trace_schema::TraceEvent::ModelCall { .. })).count();
    assert_eq!(calls, 1, "the model runs once for every output");

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    assert_eq!(run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays").to_string(), out.to_string());

    let main = format!(
        "{HEADER}agent negated(found: pair.Outputs) -> List<Float>:\n    return found.negated.to_list()\n\n\
         agent main() -> List<Float>:\n    return negated(pair(Tensor.float32([1.0, 2.5], [1, 2])))\n"
    );
    std::fs::write(&path, &main).unwrap();
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    assert_eq!(run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs").to_string(), "[-1.0, -2.5]");
}

#[test]
fn a_field_the_model_does_not_output_is_a_compile_error() {
    let main = format!("{HEADER}agent main() -> List<Float>:\n    return pair(Tensor.float32([1.0, 2.0], [1, 2])).tripled.to_list()\n");
    let (_dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0202]") && e.contains("pair.Outputs") && e.contains("tripled")), "{found:#?}");
}

/// Another model's outputs are another type, even with the same fields
/// from the same file.
#[test]
fn another_models_outputs_are_another_type() {
    let main = format!(
        "{HEADER}import model \"models/pair.onnx\" as other effects: local_inference\n\n\
         agent negated(found: pair.Outputs) -> List<Float>:\n    return found.negated.to_list()\n\n\
         agent main() -> List<Float>:\n    return negated(other(Tensor.float32([1.0, 2.0], [1, 2])))\n"
    );
    let (_dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.contains("pair.Outputs") && e.contains("other.Outputs")), "{found:#?}");
}

#[test]
fn an_output_whose_name_is_not_a_corvid_name_is_refused_by_name() {
    for name in ["onnx::Gemm_12", "output.1", "type"] {
        let main = format!("{HEADER}agent main() -> List<Float>:\n    return pair(Tensor.float32([1.0, 2.0], [1, 2])).doubled.to_list()\n");
        let (_dir, path) = project(&main, &two_output_model("doubled", name));
        let found = errors(&main, &path);
        assert!(
            found.iter().any(|e| e.starts_with("[E0243]")
                && e.contains(&format!("`{name}` cannot be a field name"))
                && e.contains(&format!("name it on the import: output \"{name}\" as <name>"))),
            "{name}: {found:#?}"
        );
    }
}

/// The import with `output` lines naming the file's outputs (model output
/// names OM-1).
fn named_header(lines: &[&str]) -> String {
    let mut header = "import model \"models/pair.onnx\" as pair effects: local_inference:\n".to_string();
    for line in lines {
        header.push_str(&format!("    {line}\n"));
    }
    header.push_str("\neffect local_inference:\n    cost: $0.01\n\n");
    header
}

/// An output whose file name is not a Corvid name is read by the name an
/// `output` line gives it: the call's record, its JSON, a function taking
/// `pair.Outputs`, and a replay all use the program's names (OM-1).
#[tokio::test]
async fn an_output_line_names_an_output_the_file_names_otherwise() {
    let header = named_header(&["output \"onnx::Gemm_12\" as boxes"]);
    let main = format!(
        "{header}agent boxes(found: pair.Outputs) -> List<Float>:\n    return found.boxes.to_list()\n\n\
         agent main() -> String:\n    found = pair(Tensor.float32([1.0, 2.5], [1, 2]))\n    \
         kept = boxes(found)\n    \
         return found.to_json()\n"
    );
    let (dir, path) = project(&main, &two_output_model("doubled", "onnx::Gemm_12"));
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let out = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    let corvid_vm::Value::String(json) = &out else { panic!("expected text, got {out:?}") };
    assert_eq!(
        &**json,
        r#"{"boxes":{"data":[-1.0,-2.5],"element":"Float32","shape":[1,2]},"doubled":{"data":[2.0,5.0],"element":"Float32","shape":[1,2]}}"#
    );
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    assert_eq!(run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays").to_string(), out.to_string());
}

/// A native build reads a renamed output by the program's name too: the
/// runtime builds the record from the file's outputs in order, under the
/// record's field names (OM-1).
#[test]
fn a_native_build_reads_an_output_by_the_name_its_line_gives() {
    let header = named_header(&["output \"onnx::Gemm_12\" as boxes"]);
    let main = format!(
        "{header}agent main() -> String:\n    found = pair(Tensor.float32([1.0, 2.5], [1, 2]))\n    return found.to_json()\n"
    );
    let (_dir, path) = project(&main, &two_output_model("doubled", "onnx::Gemm_12"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary")).output().expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        r#"{"boxes":{"data":[-1.0,-2.5],"element":"Float32","shape":[1,2]},"doubled":{"data":[2.0,5.0],"element":"Float32","shape":[1,2]}}"#
    );
}

/// The trace holds a model's outputs in the file's order, so renaming a
/// field leaves a recorded run replayable: a run recorded before the rename
/// replays under the new name (OM-1).
#[tokio::test]
async fn a_run_recorded_before_a_rename_replays_after_it() {
    let main = format!("{HEADER}agent main() -> List<Float>:\n    return pair(Tensor.float32([1.0, 2.5], [1, 2])).negated.to_list()\n");
    let (dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let recorded = run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs").to_string();
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let header = named_header(&["output \"negated\" as minus"]);
    let main = format!("{header}agent main() -> List<Float>:\n    return pair(Tensor.float32([1.0, 2.5], [1, 2])).minus.to_list()\n");
    std::fs::write(&path, &main).unwrap();
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    assert_eq!(run_ir_with_runtime(&ir, None, vec![], &replay).await.expect("replays").to_string(), recorded);
}

/// Each `output` line that cannot name an output is refused at the line,
/// by name (OM-1).
#[test]
fn an_output_line_that_cannot_name_an_output_is_refused() {
    let body = "agent main() -> Int:\n    return 1\n";
    let cases: [(&[&str], Vec<u8>, &str); 4] = [
        (&["output \"scores\" as scores"], two_output_model("doubled", "negated"), "its file has no output \"scores\"; its outputs are \"doubled\", \"negated\""),
        (&["output \"negated\" as minus", "output \"negated\" as less"], two_output_model("doubled", "negated"), "the output \"negated\" is named twice"),
        (&["output \"y\" as result"], linear_model(), "it has one output"),
        (&["output \"negated\" as doubled"], two_output_model("doubled", "negated"), "two of its outputs would be the field `doubled`"),
    ];
    for (lines, model, says) in cases {
        let header = named_header(lines);
        // A field collision is found where the record is typed.
        let main = if says.contains("two of its outputs") {
            format!("{header}agent main() -> List<Float>:\n    return pair(Tensor.float32([1.0, 2.0], [1, 2])).doubled.to_list()\n")
        } else {
            format!("{header}{body}")
        };
        let (_dir, path) = project(&main, &model);
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains(says)), "{lines:?}: {found:#?}");
    }
}

#[test]
fn a_model_names_only_its_outputs_type_and_only_with_several() {
    let main = format!("{HEADER}agent keep(found: pair.Inputs) -> Int:\n    return 1\n\nagent main() -> Int:\n    return 1\n");
    let (_dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains("`pair.Outputs`, not `pair.Inputs`")), "{found:#?}");

    let main = format!("{HEADER}agent keep(found: pair.Outputs) -> Int:\n    return 1\n\nagent main() -> Int:\n    return 1\n");
    let (_dir, path) = project(&main, &linear_model());
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains("one output") && e.contains("Tensor<Float32, [batch, 2]>")), "{found:#?}");
}

/// The contract declares `pair.Outputs` with its tensor fields, and names
/// it in full where an agent returns it; the TypeScript client declares it
/// in a namespace, and the SDKs without tensors refuse it by name.
#[test]
fn the_contract_declares_the_record_and_typescript_writes_it_in_a_namespace() {
    let main = format!("{HEADER}public agent detect(x: Tensor<Float32, [1, 2]>) -> pair.Outputs:\n    return pair(x)\n");
    let (_dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let contract = corvid_driver::compile_to_application_contract_with_config(&main, path.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let outputs = contract.types.iter().find(|ty| ty.name == "pair.Outputs").expect("the contract declares pair.Outputs");
    let fields: Vec<(&str, &str)> = outputs.fields.iter().map(|f| (f.name.as_str(), f.type_name.as_str())).collect();
    assert_eq!(fields, [("doubled", "Tensor<Float32, [batch, 2]>"), ("negated", "Tensor<Float32, [batch, 2]>")]);
    let detect = contract.agents.iter().find(|agent| agent.name == "detect").expect("the public agent");
    assert_eq!(detect.output_type, "pair.Outputs");
    assert_eq!(detect.inputs[0].type_name, "Tensor<Float32, [1, 2]>");

    // The TypeScript client declares it in a type-only namespace named
    // after its model, so code writes `pair.Outputs` there too (review
    // item 15), as do Swift, Python and Kotlin.
    let types: String = corvid_abi::ts_client::emit_ts_client(&contract)
        .expect("the TypeScript client writes it")
        .into_iter()
        .find(|file| file.filename == "types.ts")
        .unwrap()
        .contents;
    assert!(types.contains("export namespace pair {\n  export interface Outputs {\n"), "{types}");
    assert!(types.contains(r#"    doubled: { element: "Float32"; shape: [number, 2]; data: number[] };"#), "{types}");
    let kotlin = corvid_abi::sdk_gen::emit_sdk(&contract, corvid_abi::sdk_gen::SdkLanguage::Kotlin).expect("Kotlin writes it").remove(0).contents;
    assert!(kotlin.contains("object pair {\n    @Serializable(with = OutputsSerializer::class)\n    data class Outputs("), "{kotlin}");
}

/// Native local models NL-2c: a native build calls a model with several
/// outputs and holds its `pair.Outputs` as a record: fields read by name,
/// passed to a function, and written as the interpreter writes them. The
/// run's trace records the call once, and a native replay of that trace
/// answers the same.
#[test]
fn a_native_build_holds_a_model_s_outputs_as_its_record_and_replays_it() {
    let main = format!(
        "{HEADER}agent negated(found: pair.Outputs) -> List<Float>:\n    return found.negated.to_list()\n\n\
         agent main() -> String:\n    found = pair(Tensor.float32([1.0, 2.5], [1, 2]))\n    \
         doubled = found.doubled.to_list()\n    \
         return found.to_json() + \"|\" + doubled.to_json() + \"|\" + negated(found).to_json()\n"
    );
    let (dir, path) = project(&main, &two_output_model("doubled", "negated"));
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let binary = built.output_path.expect("a binary");
    let trace = dir.path().join("native.jsonl");
    let run = |replay: Option<&Path>| {
        let mut command = std::process::Command::new(&binary);
        command.env("CORVID_TRACE_PATH", if replay.is_some() { dir.path().join("replayed.jsonl") } else { trace.clone() });
        if let Some(replay) = replay {
            command.env("CORVID_REPLAY_TRACE_PATH", replay);
        }
        command.output().expect("runs")
    };
    let expected = r#"{"doubled":{"data":[2.0,5.0],"element":"Float32","shape":[1,2]},"negated":{"data":[-1.0,-2.5],"element":"Float32","shape":[1,2]}}|[2.0,5.0]|[-1.0,-2.5]"#;

    let output = run(None);
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected);
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    let calls = events.iter().filter(|e| matches!(e, corvid_trace_schema::TraceEvent::ModelCall { .. })).count();
    assert_eq!(calls, 1, "the model runs once for every output");

    let replayed = run(Some(&trace));
    assert!(replayed.status.success(), "stderr={}", String::from_utf8_lossy(&replayed.stderr));
    assert_eq!(String::from_utf8_lossy(&replayed.stdout).trim(), expected);
}
