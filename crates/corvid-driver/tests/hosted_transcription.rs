//! AI breadth B1: a declared model that `transcribes: true` turns a
//! recording into the same `Stream<Segment>` a local speech model streams,
//! through its provider. The call is traced with the recording's SHA-256,
//! never the audio, and with the model's identity; a replay serves the
//! recorded segments without calling the provider. `@budget` charges the
//! model's declared effects. A model has only the methods it declares, and
//! a provider answer without segment times is refused by name.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODELS: &str = "effect transcription_call:\n    cost: $0.006\n\n\
                      model scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: transcription_call\n\n";

const PROGRAM: &str = "agent heard(call: Bytes) -> List<String>:\n    said: List<String> = []\n    for segment in scribe.transcribe(call):\n        said.append(trusted(segment.text) + \" @\" + segment.start.to_string())\n    return said\n";

/// A WAV file's first bytes: enough for the format to be recognised.
fn recording() -> Value {
    let mut bytes = b"RIFF\x24\0\0\0WAVEfmt ".to_vec();
    bytes.extend_from_slice(&[0u8; 32]);
    Value::Bytes(corvid_crypto::Bytes::new(&bytes))
}

async fn provider(answer: serde_json::Value) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .and(header("authorization", "Bearer sk-test"))
        .respond_with(ResponseTemplate::new(200).set_body_json(answer))
        .mount(&server)
        .await;
    server
}

fn verbose_answer() -> serde_json::Value {
    json!({
        "text": "The river runs north. Then it turns.",
        "segments": [
            { "id": 0, "start": 0.0, "end": 2.5, "text": " The river runs north." },
            { "id": 1, "start": 2.5, "end": 4.0, "text": " Then it turns." }
        ]
    })
}

fn runtime_for(server: &MockServer, traces: Option<&std::path::Path>) -> corvid_runtime::Runtime {
    let mut builder = corvid_runtime::Runtime::builder();
    if let Some(dir) = traces {
        builder = builder.trace_to(dir);
    }
    let runtime = builder.build();
    let transcriber = corvid_runtime::OpenAiTranscriber::new("sk-test", "whisper-1").with_base_url(server.uri());
    runtime.set_transcriber("scribe", "openai", "whisper-1", Arc::new(transcriber));
    runtime
}

fn texts(value: Value) -> Vec<String> {
    let Value::List(list) = value else { panic!("expected a list, got {value:?}") };
    list.iter_cloned()
        .into_iter()
        .map(|item| match item {
            Value::String(text) => text.to_string(),
            other => panic!("expected text, got {other:?}"),
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hosted_transcript_streams_segments_traced_by_the_audios_hash_and_replays_without_the_provider() {
    let source = format!("{MODELS}{PROGRAM}");
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(verbose_answer()).await;
    let traces = tempfile::tempdir().unwrap();
    let runtime = runtime_for(&server, Some(traces.path()));
    let said = texts(run_ir_with_runtime(&ir, Some("heard"), vec![recording()], &runtime).await.expect("transcribes"));
    assert_eq!(said, ["The river runs north. @PT0S", "Then it turns. @PT2.5S"]);

    // The provider was sent the recording as a WAV file, with segment times asked for.
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let body = String::from_utf8_lossy(&requests[0].body);
    assert!(body.contains("filename=\"audio.wav\"") && body.contains("verbose_json") && body.contains("whisper-1"), "{body}");

    // Traced by the recording's hash and the model's identity, never the audio.
    let trace = runtime.tracer().path().to_path_buf();
    let events = read_events_from_path(&trace).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, inputs, sha256, backend, .. } if model == "scribe.transcribe" => Some((inputs.clone(), sha256.clone(), backend.clone())),
        _ => None,
    });
    let (inputs, identity, backend) = call.expect("the call is traced as `scribe.transcribe`");
    assert!(inputs[0]["audio_sha256"].as_str().is_some_and(|sha| sha.len() == 64), "{inputs:?}");
    assert_eq!(identity, corvid_runtime::embedding_column::model_identity("openai", "whisper-1"));
    assert_eq!(backend.as_deref(), Some("openai:whisper-1"));
    let result = events.iter().find_map(|event| match event {
        TraceEvent::ModelResult { model, outputs, .. } if model == "scribe.transcribe" => Some(outputs[0].clone()),
        _ => None,
    });
    let result = result.expect("the transcript is recorded");
    assert_eq!(result["end"], "complete");
    assert_eq!(result["segments"].as_array().unwrap().len(), 2);
    drop(runtime);

    // A replay serves the recorded segments; the provider is not asked again.
    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = texts(run_ir_with_runtime(&ir, Some("heard"), vec![recording()], &replay).await.expect("replays"));
    assert_eq!(replayed, said);
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the replay asked no provider");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_without_segment_times_or_audio_of_another_kind_is_refused_by_name() {
    let source = format!("{MODELS}{PROGRAM}");
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));

    let server = provider(json!({ "text": "The river runs north." })).await;
    let error = run_ir_with_runtime(&ir, Some("heard"), vec![recording()], &runtime_for(&server, None)).await.expect_err("no times");
    assert!(format!("{error}").contains("without segment times"), "{error}");

    let server = provider(verbose_answer()).await;
    let pdf = Value::Bytes(corvid_crypto::Bytes::new(b"%PDF-1.7 not a recording"));
    let error = run_ir_with_runtime(&ir, Some("heard"), vec![pdf], &runtime_for(&server, None)).await.expect_err("not audio");
    assert!(format!("{error}").contains("audio/wav"), "{error}");
    assert!(server.received_requests().await.unwrap().is_empty(), "nothing that is not audio is sent");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_transcription_model_without_its_providers_key_names_the_key() {
    let source = format!("{MODELS}{PROGRAM}");
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    // Registered with no key in the environment: the key is named.
    runtime.set_transcriber("unused", "openai", "whisper-1", Arc::new(corvid_runtime::OpenAiTranscriber::new("x", "whisper-1")));
    let declared = corvid_runtime::model_declarations::model_declarations(&ir);
    let scribe = declared.iter().find(|d| d.name == "scribe").expect("the model is declared");
    assert!(scribe.transcribes);
    if std::env::var("OPENAI_API_KEY").is_err() {
        runtime.register_model_declaration(scribe);
        let error = run_ir_with_runtime(&ir, Some("heard"), vec![recording()], &runtime).await.expect_err("no key");
        assert!(format!("{error}").contains("OPENAI_API_KEY"), "{error}");
    }
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_model_has_only_the_methods_it_declares() {
    let embedder = "effect embedding_call:\n    cost: $0.00002\n\nmodel text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 2\n    effects: embedding_call\n\n";
    for (source, expected) in [
        (
            format!("{embedder}agent f(a: Bytes) -> Stream<Segment>:\n    return text_small.transcribe(a)\n"),
            "it is not a transcription model: `transcribe(audio)` needs `transcribes: true`; it has `embed(text)`",
        ),
        (format!("{MODELS}agent f(t: String) -> Int:\n    v = scribe.embed(t)\n    return 1\n"), "it is not an embedding model: `embed(text)` needs `embeds: N`; it has `transcribe(audio)`"),
        (format!("{MODELS}agent f(a: String) -> Stream<Segment>:\n    return scribe.transcribe(a)\n"), "`Upload<Audio>` or `Bytes`"),
        (
            format!("{}agent f(a: Bytes) -> Stream<Segment>:\n    return scribe.transcribe(a)\n", MODELS.replace("    effects: transcription_call\n", "")),
            "what a `transcribe` call costs is unknown",
        ),
        (MODELS.replace("transcribes: true", "transcribes: 3"), "it is `true` or `false`"),
    ] {
        let found = errors(&source);
        assert!(found.iter().any(|e| e.contains(expected)), "{source}\n{found:#?}");
    }
}

#[test]
fn a_transcripts_words_are_untrusted_and_a_budget_is_charged() {
    let untrusted = format!("{MODELS}agent first(a: Bytes) -> String:\n    for segment in scribe.transcribe(a):\n        return segment.text\n    return \"\"\n");
    assert!(!errors(&untrusted).is_empty(), "a transcript's text is Tainted");

    let within = format!("{MODELS}@budget($0.01)\nagent once(a: Bytes) -> Stream<Segment>:\n    return scribe.transcribe(a)\n");
    assert_eq!(errors(&within), Vec::<String>::new());
    let over = format!("{MODELS}@budget($0.005)\nagent once(a: Bytes) -> Stream<Segment>:\n    return scribe.transcribe(a)\n");
    let found = errors(&over);
    assert!(found.iter().any(|e| e.contains("budget") && e.contains("scribe.transcribe ($0.006)")), "the call is charged its model's $0.006: {found:#?}");
}
