//! A tensor's public JSON form (B51): `{"element", "shape", "data"}`, the
//! one form traces record, written by `to_json` and read by `T.from_json`
//! held to the declared element type and every fixed size. The checker
//! said a tensor had this form before the encoder and decoder did, so a
//! program that type-checked failed when it ran; these tests hold the two
//! together.

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};

const READING: &str = "type Reading:\n    values: Tensor<Float32, [2]>\n    ids: Tensor<Int64, [n]>\n\n";

async fn run(main: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    match run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs") {
        corvid_vm::Value::String(text) => text.to_string(),
        other => panic!("expected text, got {other:?}"),
    }
}

#[tokio::test]
async fn a_tensor_round_trips_through_json_keeping_every_int64() {
    let main = format!(
        "{READING}agent main() -> String:\n    \
         r = Reading(Tensor.float32([1.0, 2.5], [2]), Tensor.int64([9007199254740993], [1]))\n    \
         return match Reading.from_json(r.to_json()):\n        \
         Ok(reading) -> reading.to_json()\n        \
         Err(e) -> e.message\n"
    );
    assert_eq!(
        run(&main).await,
        r#"{"ids":{"data":["9007199254740993"],"element":"Int64","shape":[1]},"values":{"data":[1.0,2.5],"element":"Float32","shape":[2]}}"#
    );
}

#[tokio::test]
async fn a_decoded_tensor_is_held_to_its_declared_type() {
    let decode = |json: &str| {
        format!(
            "{READING}agent main() -> String:\n    \
             return match Reading.from_json({json:?}):\n        \
             Ok(reading) -> \"accepted\"\n        \
             Err(e) -> e.message\n"
        )
    };
    let ids = r#""ids": {"element": "Int64", "shape": [0], "data": []}"#;
    let cases = [
        (r#"{"element": "Float32", "shape": [3], "data": [1, 2, 3]}"#, "expected Tensor<Float32, [2]>, found Tensor<Float32, [3]>"),
        (r#"{"element": "Float64", "shape": [2], "data": [1, 2]}"#, "expected Tensor<Float32, [2]>, found Tensor<Float64, [2]>"),
        (r#"{"element": "Float32", "shape": [2], "data": [1]}"#, "holds 2 elements, but 1 were given"),
        (r#"{"element": "Float32", "shape": [2], "data": [1, 1e300]}"#, "Float overflow: `1e300` does not fit in a Float32"),
    ];
    for (values, expected) in cases {
        let found = run(&decode(&format!(r#"{{"values": {values}, {ids}}}"#))).await;
        assert!(found.contains("at `values`") && found.contains(expected), "{values}: {found}");
    }
    let fits = format!(r#"{{"values": {{"element": "Float32", "shape": [2], "data": [1, 2]}}, {ids}}}"#);
    assert_eq!(run(&decode(&fits)).await, "accepted");
}
