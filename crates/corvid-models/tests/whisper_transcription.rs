//! B51 N4c: a Whisper model transcribes through candle. Each 30-second
//! window is decoded greedily into segments that lie inside the recording,
//! in order, each handed over as its window is decoded; the same audio gets
//! the same transcript; the weights are read on the first transcript only.
//! The model has random weights, written in the test, so what it says is
//! noise, and the checks are on the shape of the transcript.
#![cfg(feature = "whisper")]

use corvid_models::testing::TinyWhisper;
use corvid_models::WhisperModel;

fn open(whisper: &TinyWhisper) -> (tempfile::TempDir, WhisperModel) {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("whisper-tiny");
    whisper.write(&folder);
    let model = WhisperModel::open(&folder, "models/whisper-tiny").expect("the tiny model opens");
    (dir, model)
}

/// `seconds` of a tone, 16 kHz mono.
fn tone(seconds: f64) -> Vec<f32> {
    (0..(seconds * 16_000.0) as usize).map(|i| 0.3 * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 16_000.0).sin()).collect()
}

#[test]
fn segments_lie_in_order_inside_the_recording_and_repeat() {
    let (_dir, model) = open(&TinyWhisper::default());
    assert!(!model.weights_read());
    let audio = tone(42.0);
    let mut handed = Vec::new();
    let transcript = model.transcribe(&audio, |segment| handed.push(segment.clone())).expect("transcribes");
    assert!(model.weights_read(), "the first transcript reads the weights");
    assert_eq!(handed, transcript.segments, "each segment is handed over as its window is decoded");
    assert_eq!(transcript.language, None, "an English-only model names no language");
    let mut last_start = 0;
    for segment in &transcript.segments {
        assert!(segment.start_ms <= segment.end_ms && segment.end_ms <= 42_000, "{segment:?}");
        assert!(segment.start_ms >= last_start, "segments are in order: {:?}", transcript.segments);
        last_start = segment.start_ms;
        assert!(!segment.text.is_empty() && segment.average_log_probability <= 0.0);
        assert!((0.0..=1.0).contains(&segment.no_speech_probability));
    }
    let again = model.transcribe(&audio, |_| {}).unwrap();
    assert_eq!(again, transcript, "the same audio gets the same transcript");
}

#[test]
fn a_model_without_timestamps_gives_a_segment_per_window() {
    let (_dir, model) = open(&TinyWhisper { with_timestamps: false, ..TinyWhisper::default() });
    assert!(!model.info().timestamps);
    let transcript = model.transcribe(&tone(35.0), |_| {}).unwrap();
    for segment in &transcript.segments {
        assert!(
            (segment.start_ms, segment.end_ms) == (0, 30_000) || (segment.start_ms, segment.end_ms) == (30_000, 35_000),
            "a window's whole span: {segment:?}"
        );
    }
}

#[test]
fn a_multilingual_model_names_the_language_it_hears() {
    let (_dir, model) = open(&TinyWhisper { multilingual: true, ..TinyWhisper::default() });
    assert!(model.info().multilingual);
    let transcript = model.transcribe(&tone(3.0), |_| {}).unwrap();
    let language = transcript.language.expect("a multilingual model detects a language");
    assert!(["en", "fr"].contains(&language.as_str()), "{language}");
}

#[test]
fn different_weights_hear_differently() {
    let heard = |seed| {
        let (_dir, model) = open(&TinyWhisper { weights_seed: seed, ..TinyWhisper::default() });
        model.transcribe(&tone(5.0), |_| {}).unwrap()
    };
    let (first, second) = (heard(1), heard(2));
    assert!(first.segments != second.segments || first.segments.is_empty(), "the transcript comes from the weights");
}
