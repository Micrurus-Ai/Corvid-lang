//! Native model inference N5a: an ONNX model run by ONNX Runtime gives
//! what tract gives, for every test model, and the library is loaded from
//! the path named, never searched for. The library is not part of the
//! repository: set `CORVID_ONNXRUNTIME_LIBRARY` to an ONNX Runtime 1.17 or
//! newer (`libonnxruntime.dylib`, `.so` or `onnxruntime.dll`), as the CI
//! job does from the official release.
#![cfg(feature = "onnxruntime")]

use corvid_models::testing::{int64_identity_model, linear_model, two_input_model};
use corvid_models::{load_onnx_runtime, ModelBackend, ModelFile, ModelFormat, TensorData, TensorValue};

fn library() -> std::path::PathBuf {
    let path = std::env::var_os("CORVID_ONNXRUNTIME_LIBRARY").expect(
        "set CORVID_ONNXRUNTIME_LIBRARY to an ONNX Runtime library to test the onnxruntime backend; see the module comment",
    );
    let path = std::path::PathBuf::from(path);
    load_onnx_runtime(&path).expect("ONNX Runtime loads");
    path
}

fn both(bytes: &[u8]) -> (ModelFile, ModelFile) {
    let library = library();
    let tract = ModelFile::from_bytes("models/m.onnx", ModelFormat::Onnx, bytes).unwrap();
    let ort = ModelFile::from_bytes("models/m.onnx", ModelFormat::Onnx, bytes).unwrap().on_onnx_runtime(&library).unwrap();
    assert_eq!(ort.backend(), ModelBackend::OnnxRuntime);
    assert_eq!(tract.signature(), ort.signature(), "the signature is read the same way");
    (tract, ort)
}

fn float32(shape: Vec<u64>, data: Vec<f32>) -> TensorValue {
    TensorValue::new(shape, TensorData::Float32(data)).unwrap()
}

#[test]
fn both_backends_give_the_same_outputs() {
    let (tract, ort) = both(&linear_model());
    for input in [float32(vec![1, 2], vec![1.0, 1.0]), float32(vec![3, 2], vec![1.0, 0.0, 0.0, 1.0, -2.5, 4.0])] {
        let expected = tract.run(&[input.clone()]).unwrap();
        assert_eq!(ort.run(&[input]).unwrap(), expected);
    }
    assert!(ort.backend_built());
    assert_eq!(tract.backend(), ModelBackend::Builtin);

    let (tract, ort) = both(&two_input_model());
    let inputs = [float32(vec![1, 2], vec![1.0, 2.0]), float32(vec![1, 2], vec![3.0, 4.0])];
    assert_eq!(ort.run(&inputs).unwrap(), tract.run(&inputs).unwrap());

    // Int64 beyond 2^53 survives exactly.
    let (tract, ort) = both(&int64_identity_model());
    let big = TensorValue::new(vec![2], TensorData::Int64(vec![i64::MAX, (1 << 53) + 1])).unwrap();
    assert_eq!(ort.run(&[big.clone()]).unwrap(), tract.run(&[big.clone()]).unwrap());
    assert_eq!(ort.run(&[big.clone()]).unwrap()[0], big);
}

#[test]
fn one_process_loads_one_library() {
    let loaded = library();
    let other = loaded.with_file_name("libonnxruntime-another.dylib");
    let refused = load_onnx_runtime(&other).unwrap_err();
    assert!(refused.contains("already loaded"), "{refused}");
}
