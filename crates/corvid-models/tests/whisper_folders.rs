//! B51 N4a: a Whisper model is its Hugging Face folder. Its identity
//! hashes all three files, so a change to any one is a changed model; a
//! folder that is not Whisper's, or is missing a file or a control token,
//! is refused by name. The folder is written in the test.
#![cfg(feature = "whisper")]

use corvid_models::testing::TinyWhisper;
use corvid_models::{ModelError, ModelFormat, WhisperModel};

fn open(whisper: &TinyWhisper) -> (tempfile::TempDir, Result<WhisperModel, ModelError>) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("whisper-tiny");
    whisper.write(&folder);
    let opened = WhisperModel::open(&folder, "models/whisper-tiny");
    (dir, opened)
}

fn refusal(whisper: TinyWhisper) -> String {
    match open(&whisper).1 {
        Err(ModelError::Invalid { reason, .. }) => reason,
        other => panic!("expected the folder to be refused, got {other:?}"),
    }
}

#[test]
fn a_whisper_folder_opens_and_says_what_it_hears() {
    let (dir, opened) = open(&TinyWhisper::default());
    let model = opened.expect("the tiny folder opens");
    assert_eq!(model.identity().format, ModelFormat::Whisper);
    assert_eq!(ModelFormat::of(&dir.path().join("whisper-tiny")), Some(ModelFormat::Whisper));
    assert_eq!(model.info().mel_bins, 80);
    assert!(!model.info().multilingual, "a small vocabulary is an English-only model");
    assert!(model.info().timestamps);
    assert_eq!(model.filters().len(), 80 * corvid_models::whisper::FREQUENCY_BINS);
    assert!(model.token_id("<|en|>").is_some());
}

/// The identity is the SHA-256 of a manifest naming each file with its own
/// SHA-256, the lines `sha256sum` prints, in name order.
#[test]
fn the_identity_pins_all_three_files() {
    let (dir, opened) = open(&TinyWhisper::default());
    let model = opened.unwrap();
    let folder = dir.path().join("whisper-tiny");
    let mut manifest = String::new();
    for file in ["config.json", "model.safetensors", "tokenizer.json"] {
        let sha = corvid_models::sha256_hex(&std::fs::read(folder.join(file)).unwrap());
        manifest.push_str(&format!("{sha}  {file}\n"));
    }
    assert_eq!(model.identity().sha256, corvid_models::sha256_hex(manifest.as_bytes()));

    let before = model.identity().sha256.clone();
    let tokenizer = std::fs::read_to_string(folder.join("tokenizer.json")).unwrap();
    std::fs::write(folder.join("tokenizer.json"), tokenizer.replace("\"hello\"", "\"hullo\"")).unwrap();
    let after = WhisperModel::open(&folder, "models/whisper-tiny").unwrap().identity().sha256.clone();
    assert_ne!(before, after, "a changed tokenizer is a changed model");
}

#[test]
fn what_is_not_a_whisper_folder_is_refused_by_name() {
    let reason = refusal(TinyWhisper { model_type: "wav2vec2".into(), ..TinyWhisper::default() });
    assert!(reason.contains("`wav2vec2`") && reason.contains("Whisper"), "{reason}");
    let reason = refusal(TinyWhisper { mel_bins: 64, ..TinyWhisper::default() });
    assert!(reason.contains("64 mel bins"), "{reason}");
    let reason = refusal(TinyWhisper { without_token: Some("<|transcribe|>".into()), ..TinyWhisper::default() });
    assert!(reason.contains("`<|transcribe|>`"), "{reason}");

    let (dir, _) = open(&TinyWhisper::default());
    let folder = dir.path().join("whisper-tiny");
    std::fs::remove_file(folder.join("tokenizer.json")).unwrap();
    match WhisperModel::open(&folder, "models/whisper-tiny") {
        Err(ModelError::Invalid { reason, .. }) => assert!(reason.contains("`tokenizer.json` is missing"), "{reason}"),
        other => panic!("expected the folder to be refused, got {other:?}"),
    }
    std::fs::write(folder.join("tokenizer.json"), "{}").unwrap();
    std::fs::write(folder.join("model.safetensors"), b"not weights").unwrap();
    assert!(matches!(WhisperModel::open(&folder, "models/whisper-tiny"), Err(ModelError::Invalid { .. })));
}

#[test]
fn a_file_is_not_a_whisper_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("whisper.bin");
    std::fs::write(&file, b"ggml").unwrap();
    assert!(matches!(WhisperModel::open(&file, "models/whisper.bin"), Err(ModelError::WrongKind { .. })));
}
