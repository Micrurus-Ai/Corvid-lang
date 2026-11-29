//! B51 N4c, against a real model and real speech: transcribing a published
//! Whisper checkpoint must give the words said. No model is downloaded by
//! the test suite, so this runs only when `CORVID_WHISPER_REFERENCE` names
//! `<model folder>|<audio file>|<words expected>`.
#![cfg(feature = "whisper")]

use corvid_models::whisper::decode_audio;
use corvid_models::WhisperModel;

#[test]
#[ignore = "needs CORVID_WHISPER_REFERENCE; see the module comment"]
fn a_real_model_hears_real_speech() {
    let reference = std::env::var("CORVID_WHISPER_REFERENCE").expect("CORVID_WHISPER_REFERENCE names the files");
    let mut parts = reference.splitn(3, '|');
    let (folder, audio, expected) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
    let model = WhisperModel::open(std::path::Path::new(folder), folder).unwrap_or_else(|e| panic!("{folder}: {e}"));
    let samples = decode_audio(&std::fs::read(audio).unwrap()).unwrap();
    let started = std::time::Instant::now();
    let transcript = model.transcribe(&samples, |_| {}).unwrap();
    for segment in &transcript.segments {
        eprintln!("[{:>6} - {:>6}] {}", segment.start_ms, segment.end_ms, segment.text);
    }
    eprintln!("{:.1} s of audio in {:.1} s on {}", samples.len() as f64 / 16_000.0, started.elapsed().as_secs_f64(), transcript.device.name());
    // A second transcript, with the weights read and any GPU kernels built.
    let again = std::time::Instant::now();
    assert_eq!(model.transcribe(&samples, |_| {}).unwrap(), transcript, "the same audio, the same transcript");
    eprintln!("again in {:.1} s", again.elapsed().as_secs_f64());
    let heard: String = transcript.segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
    let normalize = |text: &str| text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect::<String>();
    assert!(normalize(&heard).contains(&normalize(&expected.to_lowercase())), "heard {heard:?}");
}
