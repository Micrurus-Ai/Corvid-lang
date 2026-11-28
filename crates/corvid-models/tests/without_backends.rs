//! A corvid built without a model's backend refuses the model by name,
//! saying how to get one that has it; it never runs it another way.
#![cfg(not(feature = "onnx"))]

use corvid_models::{ModelError, ModelFile, ModelFormat};

#[test]
fn an_onnx_model_is_refused_with_the_way_to_get_local_models() {
    match ModelFile::from_bytes("models/sentiment.onnx", ModelFormat::Onnx, b"whatever") {
        Err(error @ ModelError::BackendNotBuilt { .. }) => {
            let text = error.to_string();
            assert!(text.contains("built without local models") && text.contains("--features local-models"), "{text}");
        }
        other => panic!("expected the backend to be refused, got {other:?}"),
    }
}
