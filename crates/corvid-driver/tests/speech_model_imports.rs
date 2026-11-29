//! Native model inference N4d: a Whisper folder imports as a speech
//! model, and `listen.transcribe(audio)` streams `Segment`s, each yielded
//! as its window is decoded. The call is traced with the audio's SHA-256,
//! never the audio, and replays without reading the weights, even when
//! the loop that reads it makes model calls of its own. Any other use of
//! the model is a compile error. The models have random weights, written
//! in the test, so what they say is noise; the checks are on the shape.
#![cfg(feature = "local-models")]

use corvid_driver::{compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_models::testing::{wav, TinyGguf, TinyWhisper};
use corvid_models::LoadedModel;
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use std::path::{Path, PathBuf};

const HEADER: &str = "import model \"models/whisper-tiny\" as listen effects: local_inference\n\n\
                      effect local_inference:\n    cost: $0.01\n\n";

fn project(main: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let models = dir.path().join("models");
    // Seed 5 is a tiny model that hears words in a short tone; most seeds
    // hear the tone as silence.
    TinyWhisper { weights_seed: 5, ..TinyWhisper::default() }.write(&models.join("whisper-tiny"));
    std::fs::write(models.join("tiny.gguf"), TinyGguf { context_length: 512, ..TinyGguf::default() }.write()).unwrap();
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

/// Seconds of a 440 Hz tone, as a 16 kHz mono WAV file.
fn recording(seconds: usize) -> Vec<u8> {
    wav(16_000, 1, seconds * 16_000, |frame, _| (9000.0 * (2.0 * std::f64::consts::PI * 440.0 * frame as f64 / 16_000.0).sin()) as i16)
}

fn bytes(data: &[u8]) -> Value {
    Value::Bytes(corvid_crypto::Bytes::new(data))
}

async fn collect(value: Value) -> Vec<Value> {
    let Value::List(list) = value else { panic!("expected a list, got {value:?}") };
    list.iter_cloned()
}

fn speech_model(ir: &corvid_ir::IrFile) -> std::sync::Arc<corvid_models::WhisperModel> {
    ir.imports
        .iter()
        .find_map(|import| match &import.model {
            Some(LoadedModel::Speech(model)) => Some(model.clone()),
            _ => None,
        })
        .expect("the Whisper folder was opened")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_transcript_streams_segments_traced_by_the_audios_hash_and_replays_without_the_weights() {
    let main = format!(
        "{HEADER}agent notes(audio: Bytes) -> List<Segment>:\n    said: List<Segment> = []\n    for segment in listen.transcribe(audio):\n        said.append(segment)\n    return said\n"
    );
    let (dir, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let audio = recording(3);
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let segments = collect(run_ir_with_runtime(&ir, Some("notes"), vec![bytes(&audio)], &runtime).await.expect("runs")).await;
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    // The segments are the model's own: the same folder transcribing the
    // same decoded audio says the same.
    let samples = corvid_models::whisper::decode_audio(&audio).unwrap();
    let expected = speech_model(&ir).transcribe(&samples, |_| {}).unwrap().segments;
    assert!(!expected.is_empty(), "the tiny model says something about the tone");
    let shown: Vec<String> = segments.iter().map(ToString::to_string).collect();
    assert_eq!(shown.len(), expected.len(), "{shown:#?}");
    for (segment, said) in shown.iter().zip(&expected) {
        assert!(segment.starts_with("Segment(start: ") && segment.contains(&format!("text: {:?}", said.text)), "{segment} vs {said:?}");
    }

    let events = read_events_from_path(&trace).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, inputs, sha256, .. } if model == "listen.transcribe" => Some((inputs.clone(), sha256.clone())),
        _ => None,
    });
    let (inputs, model_sha) = call.expect("the call is traced as `listen.transcribe`");
    assert_eq!(model_sha, speech_model(&ir).identity().sha256);
    assert_eq!(inputs, vec![serde_json::json!({ "audio_sha256": corvid_crypto::sha256(&corvid_crypto::Bytes::new(&audio)).to_hex(), "bytes": audio.len() })]);
    let result = events.iter().find_map(|event| match event {
        TraceEvent::ModelResult { model, outputs, .. } if model == "listen.transcribe" => Some(outputs[0].clone()),
        _ => None,
    });
    let result = result.expect("the transcript is traced when the stream ends");
    assert_eq!(result["end"], "complete");
    assert_eq!(result["segments"].as_array().unwrap().len(), expected.len());

    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = collect(run_ir_with_runtime(&replay_ir, Some("notes"), vec![bytes(&audio)], &replay).await.expect("replays")).await;
    assert_eq!(replayed.iter().map(ToString::to_string).collect::<Vec<_>>(), shown);
    assert!(!speech_model(&replay_ir).weights_read(), "a replay answers without reading the weights");

    // Other audio is not what was recorded.
    let other = recording(2);
    let diverged = run_ir_with_runtime(&replay_ir, Some("notes"), vec![bytes(&other)], &corvid_runtime::Runtime::builder().replay_from(&trace).build()).await;
    assert!(diverged.is_err(), "other audio diverges");
}

/// The loop that reads the transcript asks a local language model about
/// each segment, so those calls are recorded between the transcript's call
/// and its result; the replay finds the result past them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loop_that_calls_a_model_per_segment_replays() {
    let main = format!(
        "{HEADER}import model \"models/tiny.gguf\" as local_chat effects: local_inference\n\n\
         prompt tidy(text: String) -> String:\n    route:\n        _ -> local_chat\n    \"Tidy {{text}}\"\n\n\
         agent tidied(audio: Bytes) -> List<String>:\n    answers: List<String> = []\n    for segment in listen.transcribe(audio):\n        answers.append(tidy(trusted(segment.text)))\n    return answers\n"
    );
    let (dir, path) = project(&main);
    let ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let audio = recording(3);
    let runtime = corvid_runtime::Runtime::builder().trace_to(&dir.path().join("traces")).build();
    let answers = collect(run_ir_with_runtime(&ir, Some("tidied"), vec![bytes(&audio)], &runtime).await.expect("runs")).await;
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);
    assert!(!answers.is_empty());

    let replay_ir = compile_to_ir_with_config_at_path(&main, &path, None).unwrap();
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = collect(run_ir_with_runtime(&replay_ir, Some("tidied"), vec![bytes(&audio)], &replay).await.expect("replays")).await;
    assert_eq!(replayed.iter().map(ToString::to_string).collect::<Vec<_>>(), answers.iter().map(ToString::to_string).collect::<Vec<_>>());
}

#[test]
fn a_transcript_takes_a_recording_and_its_words_are_untrusted() {
    let (_dir, path) = project(HEADER);
    let wrong = format!("{HEADER}agent notes(audio: String) -> Stream<Segment>:\n    return listen.transcribe(audio)\n");
    assert!(errors(&wrong, &path).iter().any(|e| e.starts_with("[E0242]") && e.contains("`Upload<Audio>` or `Bytes`")), "{:#?}", errors(&wrong, &path));

    for body in ["listen(audio)", "listen.translate(audio)"] {
        let main = format!("{HEADER}agent notes(audio: Bytes) -> Int:\n    x = {body}\n    return 1\n");
        assert!(errors(&main, &path).iter().any(|e| e.starts_with("[E0243]") && e.contains("transcribe(audio)")), "{body}: {:#?}", errors(&main, &path));
    }

    // The words are what someone said: passing them on as plain text is
    // refused without an explicit `trusted`.
    let untrusted = format!("{HEADER}agent first(audio: Bytes) -> String:\n    for segment in listen.transcribe(audio):\n        return segment.text\n    return \"\"\n");
    assert!(!errors(&untrusted, &path).is_empty(), "a transcript's text is Tainted");
    let trusted = format!("{HEADER}agent first(audio: Bytes) -> String:\n    for segment in listen.transcribe(audio):\n        return trusted(segment.text)\n    return \"\"\n");
    assert_eq!(errors(&trusted, &path), Vec::<String>::new());
}
