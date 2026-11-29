//! A corvid built without a model's backend refuses the model by name,
//! saying how to get one that has it; it never runs it another way.

#[allow(unused_imports)]
use corvid_models::{ModelError, ModelFile, ModelFormat};

#[cfg(not(feature = "onnx"))]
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

#[cfg(not(feature = "tokenizer"))]
#[test]
fn a_tokenizer_is_refused_with_the_way_to_get_local_models() {
    match corvid_models::TokenizerFile::from_bytes("models/tokenizer.json", b"{}") {
        Err(error @ ModelError::BackendNotBuilt { .. }) => {
            assert!(error.to_string().contains("--features local-models"), "{error}");
        }
        other => panic!("expected the backend to be refused, got {other:?}"),
    }
}

#[cfg(not(feature = "gguf"))]
#[test]
fn a_gguf_model_is_refused_with_the_way_to_get_local_models() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.gguf");
    std::fs::write(&path, b"GGUF").unwrap();
    match corvid_models::GgufFile::open(&path, "models/chat.gguf") {
        Err(error @ ModelError::BackendNotBuilt { .. }) => {
            assert!(error.to_string().contains("--features local-models"), "{error}");
        }
        other => panic!("expected the backend to be refused, got {other:?}"),
    }
}

#[cfg(not(feature = "whisper"))]
#[test]
fn a_whisper_folder_is_refused_with_the_way_to_get_local_models() {
    let dir = tempfile::tempdir().unwrap();
    for file in ["config.json", "model.safetensors", "tokenizer.json"] {
        std::fs::write(dir.path().join(file), b"{}").unwrap();
    }
    match corvid_models::WhisperModel::open(dir.path(), "models/whisper") {
        Err(error @ ModelError::BackendNotBuilt { .. }) => {
            assert!(error.to_string().contains("--features local-models"), "{error}");
        }
        other => panic!("expected the backend to be refused, got {other:?}"),
    }
}
