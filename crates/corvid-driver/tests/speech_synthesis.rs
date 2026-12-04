//! AI breadth B2: a declared model that `speaks:` a format turns text into
//! speech as `Bytes`, in that format and the declared voice, through its
//! provider. The answer is checked against the declared format; the call is
//! traced with the text and the model's identity, and a replay gives back
//! the recorded audio without calling the provider. `@budget` charges the
//! model's effects, and a model has only the methods it declares.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODELS: &str = "effect speech_call:\n    cost: $0.015\n\n\
                      model narrator:\n    provider: openai\n    name: \"gpt-4o-mini-tts\"\n    speaks: mp3\n    voice: \"alloy\"\n    effects: speech_call\n\n";

const PROGRAM: &str = "agent read_aloud(text: String) -> Bytes:\n    return narrator.speak(text)\n";

/// An MP3 file's first bytes, with an ID3 header.
fn mp3() -> Vec<u8> {
    let mut bytes = b"ID3\x04\0\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64, 1, 2, 3, 4]);
    bytes
}

async fn provider(answer: Vec<u8>) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/speech"))
        .and(header("authorization", "Bearer sk-test"))
        .and(body_partial_json(json!({ "model": "gpt-4o-mini-tts", "voice": "alloy", "response_format": "mp3" })))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(answer))
        .mount(&server)
        .await;
    server
}

fn runtime_for(server: &MockServer, traces: Option<&std::path::Path>) -> corvid_runtime::Runtime {
    let mut builder = corvid_runtime::Runtime::builder();
    if let Some(dir) = traces {
        builder = builder.trace_to(dir);
    }
    let runtime = builder.build();
    let speaker = corvid_runtime::OpenAiSpeaker::new("sk-test", "gpt-4o-mini-tts").with_base_url(server.uri());
    runtime.set_speaker("narrator", "openai", "gpt-4o-mini-tts", "mp3", "alloy", Arc::new(speaker));
    runtime
}

fn text(value: &str) -> Value {
    Value::String(value.into())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn speech_comes_back_in_the_declared_format_traced_and_replayed_without_the_provider() {
    let ir = compile_to_ir(&format!("{MODELS}{PROGRAM}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(mp3()).await;
    let traces = tempfile::tempdir().unwrap();
    let runtime = runtime_for(&server, Some(traces.path()));
    let audio = run_ir_with_runtime(&ir, Some("read_aloud"), vec![text("The river runs north.")], &runtime).await.expect("speaks");
    assert_eq!(audio, Value::Bytes(corvid_crypto::Bytes::new(&mp3())));

    // The provider was asked for this text in the declared voice and format.
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let sent: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(sent["input"], "The river runs north.");

    let trace = runtime.tracer().path().to_path_buf();
    let events = read_events_from_path(&trace).unwrap();
    let inputs = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, inputs, backend, .. } if model == "narrator.speak" => Some((inputs.clone(), backend.clone())),
        _ => None,
    });
    let (inputs, backend) = inputs.expect("the call is traced as `narrator.speak`");
    assert_eq!(inputs, vec![json!({ "text": "The river runs north." })]);
    assert_eq!(backend.as_deref(), Some("openai:gpt-4o-mini-tts"));
    let result = events.iter().find_map(|event| match event {
        TraceEvent::ModelResult { model, outputs, .. } if model == "narrator.speak" => Some(outputs[0].clone()),
        _ => None,
    });
    let result = result.expect("the speech is recorded");
    assert_eq!(result["media_type"], "audio/mpeg");
    assert_eq!(result["sha256"].as_str().map(str::len), Some(64));
    drop(runtime);

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("read_aloud"), vec![text("The river runs north.")], &replay).await.expect("replays");
    assert_eq!(replayed, audio, "the replay gives back the recorded audio");
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the replay asked no provider");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_in_another_format_is_refused_by_name() {
    let ir = compile_to_ir(&format!("{MODELS}{PROGRAM}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(b"RIFF\0\0\0\0WAVEfmt ".to_vec()).await;
    let error = run_ir_with_runtime(&ir, Some("read_aloud"), vec![text("hello")], &runtime_for(&server, None)).await.expect_err("WAV, not MP3");
    assert!(format!("{error}").contains("answered `audio/wav`, and the model declares `speaks: mp3`"), "{error}");

    let server = provider(b"{\"error\": \"not audio\"}".to_vec()).await;
    let error = run_ir_with_runtime(&ir, Some("read_aloud"), vec![text("hello")], &runtime_for(&server, None)).await.expect_err("not audio");
    assert!(format!("{error}").contains("something that is not audio"), "{error}");
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_speech_model_names_its_format_and_voice_and_has_only_what_it_declares() {
    for (source, expected) in [
        (MODELS.replace("speaks: mp3", "speaks: opus"), "it names the audio format the model gives: mp3, wav, flac"),
        (MODELS.replace("    voice: \"alloy\"\n", ""), "names its voice"),
        (format!("{MODELS}agent f(t: String) -> Int:\n    v = narrator.embed(t)\n    return 1\n"), "it has `speak(text)`"),
        (format!("{MODELS}agent f() -> Bytes:\n    return narrator.speak(42)\n"), "the text `narrator.speak` says"),
        (
            format!("{}{PROGRAM}", MODELS.replace("    effects: speech_call\n", "")),
            "what a `speak` call costs is unknown",
        ),
        (
            "effect e:\n    cost: $0.01\n\nmodel scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: e\n\nagent f(t: String) -> Bytes:\n    return scribe.speak(t)\n".to_string(),
            "it is not a speech model: `speak(text)` needs `speaks:` and a format; it has `transcribe(audio)`",
        ),
    ] {
        let found = errors(&source);
        assert!(found.iter().any(|e| e.contains(expected)), "{source}\n{found:#?}");
    }
}

#[test]
fn a_budget_is_charged_each_speak_call_and_a_transcript_can_be_spoken() {
    let within = format!("{MODELS}@budget($0.02)\n{PROGRAM}");
    assert_eq!(errors(&within), Vec::<String>::new());
    let over = format!("{MODELS}@budget($0.01)\n{PROGRAM}");
    assert!(errors(&over).iter().any(|e| e.contains("narrator.speak ($0.015)")), "{:#?}", errors(&over));

    // Words someone said may be read aloud: speaking text is not acting on it.
    let scribe = "effect transcription_call:\n    cost: $0.006\n\nmodel scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: transcription_call\n\n";
    let tainted = format!("{MODELS}{scribe}agent echo(call: Bytes) -> Bytes:\n    for segment in scribe.transcribe(call):\n        return narrator.speak(segment.text)\n    return narrator.speak(\"nothing was said\")\n");
    assert_eq!(errors(&tainted), Vec::<String>::new());
}

/// Native local models NL-3c: a native build speaks through the runtime's
/// own `speak`. A run recorded on the interpreter against the provider
/// replays in the native binary, which gives back the very same audio
/// without calling the provider.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_native_build_speaks_and_replays_the_recorded_audio() {
    let source = format!("traces: none\n\n{MODELS}agent main() -> Bytes:\n    return narrator.speak(\"The river runs north.\")\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).unwrap();
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(mp3()).await;
    let runtime = runtime_for(&server, Some(dir.path()));
    let audio = run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("speaks");
    let trace = runtime.tracer().path().to_path_buf();
    drop(runtime);

    let built = corvid_driver::build_native_to_disk(&path, &[]).expect("builds");
    assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
    let output = std::process::Command::new(built.output_path.expect("a binary"))
        .env("CORVID_REPLAY_TRACE_PATH", &trace)
        .env("CORVID_TRACE_PATH", dir.path().join("replayed.jsonl"))
        .output()
        .expect("runs");
    assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), audio.to_string(), "the recorded audio, printed as the interpreter prints it");
}
