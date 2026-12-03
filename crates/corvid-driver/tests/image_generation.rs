//! AI breadth B3: a declared model that `draws:` a format at a declared
//! `size:` turns a prompt into an image as `Bytes`, through its provider.
//! The answer is checked against the declared format; the call is traced
//! with the prompt and the model's identity, and a replay gives back the
//! recorded image without calling the provider. A prompt instructs a model,
//! so text someone else wrote reaches it only through `trusted(...)`.

use corvid_driver::{compile_to_ir, run_ir_with_runtime};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use corvid_vm::Value;
use serde_json::json;
use std::sync::Arc;
use wiremock::matchers::{body_partial_json, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODELS: &str = "effect image_call:\n    cost: $0.04\n\n\
                      model painter:\n    provider: openai\n    name: \"gpt-image-1\"\n    draws: png\n    size: \"1024x1024\"\n    quality: low\n    effects: image_call\n\n";

const PROGRAM: &str = "agent picture(idea: String) -> Bytes:\n    return painter.draw(idea)\n";

fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(b"\0\0\0\rIHDR rest of a picture");
    bytes
}

async fn provider(image: &[u8]) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .and(header("authorization", "Bearer sk-test"))
        .and(body_partial_json(json!({ "model": "gpt-image-1", "size": "1024x1024", "n": 1, "quality": "low", "output_format": "png" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "b64_json": corvid_crypto::Bytes::new(image).to_base64() }] })))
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
    let painter = corvid_runtime::OpenAiPainter::new("sk-test", "gpt-image-1").with_base_url(server.uri());
    runtime.set_painter("painter", "openai", "gpt-image-1", "png", "1024x1024", "low", Arc::new(painter));
    runtime
}

fn prompt(text: &str) -> Value {
    Value::String(text.into())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_comes_back_in_the_declared_format_traced_and_replayed_without_the_provider() {
    let ir = compile_to_ir(&format!("{MODELS}{PROGRAM}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(&png()).await;
    let traces = tempfile::tempdir().unwrap();
    let runtime = runtime_for(&server, Some(traces.path()));
    let image = run_ir_with_runtime(&ir, Some("picture"), vec![prompt("a river running north")], &runtime).await.expect("draws");
    assert_eq!(image, Value::Bytes(corvid_crypto::Bytes::new(&png())));

    let requests = server.received_requests().await.unwrap();
    let sent: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(sent["prompt"], "a river running north");

    let trace = runtime.tracer().path().to_path_buf();
    let events = read_events_from_path(&trace).unwrap();
    let call = events.iter().find_map(|event| match event {
        TraceEvent::ModelCall { model, inputs, format, .. } if model == "painter.draw" => Some((inputs.clone(), format.clone())),
        _ => None,
    });
    let (inputs, format) = call.expect("the call is traced as `painter.draw`");
    assert_eq!(inputs, vec![json!({ "prompt": "a river running north" })]);
    assert_eq!(format, "image");
    let result = events.iter().find_map(|event| match event {
        TraceEvent::ModelResult { model, outputs, .. } if model == "painter.draw" => Some(outputs[0].clone()),
        _ => None,
    });
    assert_eq!(result.expect("the image is recorded")["media_type"], "image/png");
    drop(runtime);

    let replay = corvid_runtime::Runtime::builder().replay_from(&trace).build();
    let replayed = run_ir_with_runtime(&ir, Some("picture"), vec![prompt("a river running north")], &replay).await.expect("replays");
    assert_eq!(replayed, image, "the replay gives back the recorded image");
    assert_eq!(server.received_requests().await.unwrap().len(), 1, "the replay asked no provider");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_in_another_format_is_refused_by_name() {
    let ir = compile_to_ir(&format!("{MODELS}{PROGRAM}")).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0]).await;
    let error = run_ir_with_runtime(&ir, Some("picture"), vec![prompt("a river")], &runtime_for(&server, None)).await.expect_err("JPEG, not PNG");
    assert!(format!("{error}").contains("answered `image/jpeg`, and the model declares `draws: png`"), "{error}");

    let server = provider(b"not a picture").await;
    let error = run_ir_with_runtime(&ir, Some("picture"), vec![prompt("a river")], &runtime_for(&server, None)).await.expect_err("not an image");
    assert!(format!("{error}").contains("something that is not an image"), "{error}");
}

fn errors(source: &str) -> Vec<String> {
    match compile_to_ir(source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn an_image_model_names_its_format_and_size_and_a_prompt_is_trusted() {
    for (source, expected) in [
        (MODELS.replace("draws: png", "draws: gif"), "it names the image format the model gives: png, jpeg, webp"),
        (MODELS.replace("    size: \"1024x1024\"\n", ""), "names its size as width by height"),
        (MODELS.replace("1024x1024", "large"), "names its size as width by height"),
        (MODELS.replace("    quality: low\n", ""), "it sets what each drawing costs"),
        (format!("{MODELS}agent f(t: String) -> Int:\n    v = painter.embed(t)\n    return 1\n"), "it has `draw(prompt)`"),
        (
            format!("{}{PROGRAM}", MODELS.replace("    effects: image_call\n", "")),
            "what a `draw` call costs is unknown",
        ),
    ] {
        let found = errors(&source);
        assert!(found.iter().any(|e| e.contains(expected)), "{source}\n{found:#?}");
    }

    // A transcript's words instruct the image model only through `trusted`.
    let scribe = "effect transcription_call:\n    cost: $0.006\n\nmodel scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: transcription_call\n\n";
    let untrusted = format!("{MODELS}{scribe}agent sketch(call: Bytes) -> Bytes:\n    for segment in scribe.transcribe(call):\n        return painter.draw(segment.text)\n    return painter.draw(\"nothing\")\n");
    assert!(errors(&untrusted).iter().any(|e| e.contains("only through `trusted(...)`")), "{:#?}", errors(&untrusted));
    let trusted = untrusted.replace("painter.draw(segment.text)", "painter.draw(trusted(segment.text))");
    assert_eq!(errors(&trusted), Vec::<String>::new());

    let over = format!("{MODELS}@budget($0.01)\n{PROGRAM}");
    assert!(errors(&over).iter().any(|e| e.contains("painter.draw ($0.040)")), "{:#?}", errors(&over));
}

/// Native local models NL-3c: a native build draws through the runtime's
/// own `draw`. A run recorded on the interpreter against the provider
/// replays in the native binary, which gives back the very same image
/// without calling the provider.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_native_build_draws_and_replays_the_recorded_image() {
    let source = format!("traces: none\n\n{MODELS}agent main() -> Bytes:\n    return painter.draw(\"a river at dawn\")\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, &source).unwrap();
    let ir = corvid_driver::compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = provider(&png()).await;
    let runtime = runtime_for(&server, Some(dir.path()));
    let image = corvid_driver::run_ir_with_runtime(&ir, Some("main"), vec![], &runtime).await.expect("draws");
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
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), image.to_string(), "the recorded image, printed as the interpreter prints it");
}
