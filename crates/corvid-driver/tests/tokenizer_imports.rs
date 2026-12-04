//! B51 N2: an imported `tokenizer.json` through the driver. `tok.encode`,
//! `tok.decode` and `tok.count` are typed when the program is checked, run
//! on the interpreter, and charged the import's declared effects by
//! `@budget`. The tokenizer is written in the test.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::{linear_model, WORD_TOKENIZER};
use std::path::{Path, PathBuf};

const HEADER: &str = "import model \"models/tokenizer.json\" as tok effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n";

fn project(main: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    std::fs::write(dir.path().join("models").join("tokenizer.json"), WORD_TOKENIZER).unwrap();
    std::fs::write(dir.path().join("models").join("linear.onnx"), linear_model()).unwrap();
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

async fn run(main: &str) -> String {
    let (_dir, path) = project(main);
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs").to_string()
}

#[tokio::test]
async fn text_encodes_counts_and_decodes_back() {
    let main = format!(
        "{HEADER}agent main() -> String:\n    ids = tok.encode(\"hello corvid world\")\n    \
         if tok.count(\"hello world\") == 2:\n        return tok.decode(ids)\n    return \"no\"\n"
    );
    assert_eq!(run(&main).await, "\"hello corvid world\"");
}

#[tokio::test]
async fn encoded_ids_are_a_one_dimensional_int64_tensor() {
    let main = format!(
        "{HEADER}agent ids(text: String) -> Tensor<Int64, [n]>:\n    return tok.encode(text)\n\n\
         agent main() -> List<Int>:\n    return ids(\"hello stranger\").to_list()\n"
    );
    assert_eq!(run(&main).await, "[1, 0]");
}

#[test]
fn decode_takes_one_sequence_of_ids() {
    let main = format!(
        "{HEADER}agent main() -> String:\n    batch = Tensor.int64([1, 2], [1, 2])\n    return tok.decode(batch)\n"
    );
    let (_dir, path) = project(&main);
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0242]") && e.contains("one sequence") && e.contains("Tensor<Int64, [1, 2]>")), "{found:#?}");
}

#[test]
fn encode_and_count_take_text() {
    let main = format!("{HEADER}agent main() -> Int:\n    return tok.count(3)\n");
    let (_dir, path) = project(&main);
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.contains("String") && e.contains("tok.count")), "{found:#?}");
}

#[test]
fn a_tokenizer_has_three_operations_and_is_not_called_itself() {
    for (body, expected) in [
        ("tok.lookup(\"hello\")", "has no `lookup`"),
        ("tok(\"hello\")", "tok.encode(text)"),
    ] {
        let main = format!("{HEADER}agent main() -> Int:\n    x = {body}\n    return 1\n");
        let (_dir, path) = project(&main);
        let found = errors(&main, &path);
        assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains(expected)), "{body}: {found:#?}");
    }
}

#[test]
fn a_model_has_no_tokenizer_operations() {
    let main = "import model \"models/linear.onnx\" as scorer\n\nagent main() -> Int:\n    x = scorer.encode(\"hello\")\n    return 1\n";
    let (_dir, path) = project(main);
    let found = errors(main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0243]") && e.contains("called with its inputs")), "{found:#?}");
}

#[test]
fn a_budget_charges_each_tokenizer_operation() {
    let main = format!(
        "{HEADER}@budget($0.015)\nagent main() -> Int:\n    return tok.count(\"hello\") + tok.count(\"world\")\n"
    );
    let (_dir, path) = project(&main);
    let found = errors(&main, &path);
    assert!(found.iter().any(|e| e.starts_with("[E0250]")), "two operations at $0.01 exceed $0.015: {found:#?}");
}

/// Native local models NL-3a: a native build encodes, counts and decodes
/// with the tokenizer the program imports, as the interpreter does, and a
/// tokenizer feeding a model runs natively too.
#[test]
fn a_native_build_encodes_counts_and_decodes() {
    let main = format!(
        "{HEADER}agent main() -> String:\n    ids = tok.encode(\"hello corvid world\")\n    \
         return ids.to_list().to_json() + \"|\" + tok.count(\"hello world\").to_string() + \"|\" + tok.decode(ids)\n"
    );
    let (_dir, path) = project(&main);
    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let binary = built.output_path.expect("a binary");
    assert!(binary.parent().unwrap().join("models").join("tokenizer.json").exists(), "the tokenizer is placed beside the binary");
    let output = std::process::Command::new(&binary).output().expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "[1,3,2]|2|hello corvid world");
}
