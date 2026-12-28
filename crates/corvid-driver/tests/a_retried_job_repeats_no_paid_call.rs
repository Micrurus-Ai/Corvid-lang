//! A durable job that runs again pays for nothing twice: each kind of call
//! to a model that is not a prompt (an embedding, speech, an image, a
//! transcript, a reranking, a local model file's run), and a streamed
//! connector call, is recorded in the job's journal when it is made and
//! served from it when the job runs again. Each test fails a job after one
//! kind of call, runs it again, and counts what the provider was asked.
//! A job whose journal an earlier release wrote, with none of these calls
//! in it, still resumes: what it holds is served, and the rest is made once.
//! With local models, one test runs the interpreter and a built program
//! on one job, and each is served what the other recorded.

use corvid_driver::{compile_to_ir, compile_to_ir_with_config_at_path, run_ir_with_runtime};
use corvid_runtime::queue::{DurableQueueRuntime, JobCheckpointKind};
use corvid_runtime::{Runtime, RuntimeBuilder};
use corvid_vm::Value;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A step after the paid call, which fails the first time it runs.
const FLAKY: &str = "tool flaky() -> Int\n\n";

fn with_flaky(builder: RuntimeBuilder, attempts: &Arc<AtomicUsize>) -> RuntimeBuilder {
    let attempts = attempts.clone();
    builder.tool("flaky", move |_args| {
        let attempts = attempts.clone();
        async move {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(corvid_runtime::RuntimeError::ToolFailed { tool: "flaky".into(), message: "not yet".into() })
            } else {
                Ok(json!(7))
            }
        }
    })
}

struct Job {
    queue: Arc<DurableQueueRuntime>,
    id: String,
}

impl Job {
    fn new() -> Self {
        let queue = Arc::new(DurableQueueRuntime::open_in_memory().expect("queue"));
        let id = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue").id;
        Self { queue, id }
    }

    /// A job in a queue kept in a file, which a built program can open.
    #[cfg(feature = "local-models")]
    fn at(path: &std::path::Path) -> Self {
        let queue = Arc::new(DurableQueueRuntime::open(path).expect("queue"));
        let id = queue.enqueue("main", json!([]), 0, 0.0, None, None).expect("enqueue").id;
        Self { queue, id }
    }

    fn bind(&self, runtime: Runtime) -> Runtime {
        runtime.with_durable_job(self.queue.clone(), self.id.clone())
    }

    /// The labels of the calls the job's journal holds, in the order they
    /// were recorded.
    fn journaled(&self) -> Vec<String> {
        self.queue.resume_state(&self.id).unwrap().checkpoints.into_iter().filter(|c| c.kind == JobCheckpointKind::CallResult).map(|c| c.label).collect()
    }

    /// Write `change`d over what the journal holds for the one call of
    /// `kind`, as a later record of the same call, so a run that is served
    /// the journal's answer shows it.
    #[cfg(feature = "local-models")]
    fn rewrite(&self, kind: &str, change: impl Fn(&mut serde_json::Value)) {
        let prefix = format!("call/{kind}/");
        let checkpoints = self.queue.resume_state(&self.id).unwrap().checkpoints;
        let mut held = checkpoints.into_iter().filter(|c| c.kind == JobCheckpointKind::CallResult && c.label.starts_with(&prefix));
        let recorded = held.next().unwrap_or_else(|| panic!("the journal holds no `{kind}` call"));
        assert!(held.next().is_none(), "one `{kind}` call was made");
        let mut payload = recorded.payload;
        change(&mut payload["result"]);
        self.queue.record_checkpoint(&self.id, JobCheckpointKind::CallResult, recorded.label, payload, None).unwrap();
    }
}

/// Run the job, which fails at `flaky`; run it again, which finishes. Each
/// attempt runs on a runtime of its own, as each attempt of a job does.
async fn fails_then_runs_again(ir: &corvid_ir::IrFile, args: Vec<Value>, job: &Job, runtime: impl Fn() -> Runtime) -> Value {
    let first = run_ir_with_runtime(ir, None, args.clone(), &job.bind(runtime())).await;
    let error = first.expect_err("the first attempt fails at `flaky`").to_string();
    assert!(error.contains("not yet"), "{error}");
    run_ir_with_runtime(ir, None, args, &job.bind(runtime())).await.expect("the second attempt finishes")
}

async fn requests(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

const EMBEDDING_MODEL: &str = "effect embedding_call:\n    cost: $0.00002\n\n\
                               model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 3\n    effects: embedding_call\n\n";

async fn embeddings_server() -> MockServer {
    let server = MockServer::start().await;
    // Numbers no short decimal holds exactly, so a vector that came back
    // changed by its trip through the journal would show.
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "index": 0, "embedding": [0.1, -0.333_333_34, 1.0e-7] }] })))
        .mount(&server)
        .await;
    server
}

fn embedding_runtime(builder: RuntimeBuilder, server: &MockServer) -> Runtime {
    let runtime = builder.build();
    let embedder = corvid_runtime::rag::OpenAiEmbedder::new("sk-test", "text-embedding-3-small").with_base_url(server.uri());
    runtime.set_embedder("text_small", "openai", "text-embedding-3-small", 3, Arc::new(embedder));
    runtime
}

fn compile_at_path(source: &str) -> (tempfile::TempDir, corvid_ir::IrFile) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, source).unwrap();
    let ir = compile_to_ir_with_config_at_path(source, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
    (dir, ir)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_embedding_is_asked_for_once() {
    let source = format!("{EMBEDDING_MODEL}{FLAKY}agent main() -> String:\n    meaning = text_small.embed(\"milk\")\n    step = flaky()\n    return meaning.values().to_json()\n");
    let (_dir, ir) = compile_at_path(&source);
    let server = embeddings_server().await;

    // What a run outside a job answers, to hold the job's answer to.
    let asked = run_ir_with_runtime(&ir, None, vec![], &embedding_runtime(with_flaky(Runtime::builder(), &Arc::new(AtomicUsize::new(1))), &server)).await.expect("runs");
    assert_eq!(requests(&server).await, 1);

    let (job, attempts) = (Job::new(), Arc::default());
    let answer = fails_then_runs_again(&ir, vec![], &job, || embedding_runtime(with_flaky(Runtime::builder(), &attempts), &server)).await;
    assert_eq!(requests(&server).await, 2, "the job's two attempts asked the provider once between them");
    assert_eq!(answer, asked, "the vector the journal served is the one the provider gave, to the bit");
    let journaled = job.journaled();
    assert!(journaled.len() == 2 && journaled[0].starts_with("call/embedding/") && journaled[1].starts_with("call/tool/"), "{journaled:?}");
}

/// The same text embedded twice is two calls, each with its own record.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_embedding_made_twice_is_recorded_twice_and_asked_for_twice() {
    let source = format!(
        "{EMBEDDING_MODEL}{FLAKY}agent main() -> String:\n    first = text_small.embed(\"milk\")\n    second = text_small.embed(\"milk\")\n    step = flaky()\n    return first.values().to_json() + second.values().to_json()\n"
    );
    let (_dir, ir) = compile_at_path(&source);
    let server = embeddings_server().await;
    let (job, attempts) = (Job::new(), Arc::default());
    fails_then_runs_again(&ir, vec![], &job, || embedding_runtime(with_flaky(Runtime::builder(), &attempts), &server)).await;
    assert_eq!(requests(&server).await, 2, "two calls, each made once");
    let journaled = job.journaled();
    assert!(journaled[0].ends_with("/1") && journaled[1].ends_with("/2"), "{journaled:?}");
}

/// A call that fails records nothing, so the job's next run makes it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_embedding_that_failed_is_asked_for_again() {
    let source = format!("{EMBEDDING_MODEL}agent main() -> String:\n    return text_small.embed(\"milk\").values().to_json()\n");
    let (_dir, ir) = compile_at_path(&source);
    let down = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(500)).mount(&down).await;
    let job = Job::new();
    run_ir_with_runtime(&ir, None, vec![], &job.bind(embedding_runtime(Runtime::builder(), &down))).await.expect_err("the provider is down");
    assert_eq!(job.journaled(), Vec::<String>::new(), "a failure is not an answer");

    let server = embeddings_server().await;
    run_ir_with_runtime(&ir, None, vec![], &job.bind(embedding_runtime(Runtime::builder(), &server))).await.expect("runs");
    assert_eq!(requests(&server).await, 1);
}

/// A journal an earlier release wrote holds the job's tool calls and none
/// of its embeddings. The job resumes on it: the tool call it holds is
/// served, the embedding is made once and recorded, and a later run makes
/// neither.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_journal_written_before_embeddings_were_recorded_still_resumes() {
    let source = format!(
        "{EMBEDDING_MODEL}tool record_visit(name: String) -> Int\n\n\
         agent main() -> String:\n    visits = record_visit(\"ana\")\n    meaning = text_small.embed(\"milk\")\n    return visits.to_string() + \" \" + meaning.values().to_json()\n"
    );
    let (_dir, ir) = compile_at_path(&source);
    let server = embeddings_server().await;
    let visits = Arc::new(AtomicUsize::new(0));
    let runtime = || {
        let visits = visits.clone();
        let builder = Runtime::builder().tool("record_visit", move |_args| {
            let visits = visits.clone();
            async move { Ok(json!(visits.fetch_add(1, Ordering::SeqCst) + 1)) }
        });
        embedding_runtime(builder, &server)
    };

    // The earlier release's attempt: it visited, recorded the visit under
    // the name a tool call has always had, embedded, recorded nothing for
    // that, and stopped.
    let job = Job::new();
    let visit = json!({ "kind": "tool", "identity": { "tool": "record_visit", "args": ["ana"] } });
    let label = format!("call/tool/{}/1", corvid_models::sha256_hex(visit.to_string().as_bytes()));
    job.queue.record_checkpoint(&job.id, JobCheckpointKind::CallResult, label, json!({ "result": 41 }), None).unwrap();

    let resumed = run_ir_with_runtime(&ir, None, vec![], &job.bind(runtime())).await.expect("the job resumes");
    let Value::String(resumed) = resumed else { panic!("text") };
    assert!(resumed.starts_with("41 ["), "the visit the journal held is served: {resumed}");
    assert_eq!(visits.load(Ordering::SeqCst), 0, "no visit is made again");
    assert_eq!(requests(&server).await, 1, "the embedding the journal did not hold is made");

    let again = run_ir_with_runtime(&ir, None, vec![], &job.bind(runtime())).await.expect("runs again");
    assert_eq!(again, Value::String(resumed));
    assert_eq!(requests(&server).await, 1, "and it is made once");
    assert_eq!(visits.load(Ordering::SeqCst), 0);
}

/// Outside a durable job nothing is recorded, and each run asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn outside_a_job_each_run_asks_the_provider() {
    let source = format!("{EMBEDDING_MODEL}agent main() -> String:\n    return text_small.embed(\"milk\").values().to_json()\n");
    let (_dir, ir) = compile_at_path(&source);
    let server = embeddings_server().await;
    let runtime = embedding_runtime(Runtime::builder(), &server);
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs");
    run_ir_with_runtime(&ir, None, vec![], &runtime).await.expect("runs again");
    assert_eq!(requests(&server).await, 2);
}

/// An MP3 file's first bytes, with an ID3 header.
fn mp3() -> Vec<u8> {
    let mut bytes = b"ID3\x04\0\0\0\0\0\0".to_vec();
    bytes.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x64, 1, 2, 3, 4]);
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn speech_is_asked_for_once() {
    let source = format!(
        "effect speech_call:\n    cost: $0.015\n\n\
         model narrator:\n    provider: openai\n    name: \"gpt-4o-mini-tts\"\n    speaks: mp3\n    voice: \"alloy\"\n    effects: speech_call\n\n\
         {FLAKY}agent main() -> Bytes:\n    audio = narrator.speak(\"The river runs north.\")\n    step = flaky()\n    return audio\n"
    );
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/audio/speech")).respond_with(ResponseTemplate::new(200).set_body_bytes(mp3())).mount(&server).await;
    let (job, attempts) = (Job::new(), Arc::default());
    let audio = fails_then_runs_again(&ir, vec![], &job, || {
        let runtime = with_flaky(Runtime::builder(), &attempts).build();
        let speaker = corvid_runtime::OpenAiSpeaker::new("sk-test", "gpt-4o-mini-tts").with_base_url(server.uri());
        runtime.set_speaker("narrator", "openai", "gpt-4o-mini-tts", "mp3", "alloy", Arc::new(speaker));
        runtime
    })
    .await;
    assert_eq!(requests(&server).await, 1, "the job's two attempts asked the provider once between them");
    assert_eq!(audio, Value::Bytes(corvid_crypto::Bytes::new(&mp3())), "the audio the journal served is the audio the provider gave");
    assert!(job.journaled()[0].starts_with("call/speech/"), "{:?}", job.journaled());
}

fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(b"\0\0\0\rIHDR rest of a picture");
    bytes
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_image_is_asked_for_once() {
    let source = format!(
        "effect image_call:\n    cost: $0.04\n\n\
         model painter:\n    provider: openai\n    name: \"gpt-image-1\"\n    draws: png\n    size: \"1024x1024\"\n    quality: low\n    effects: image_call\n\n\
         {FLAKY}agent main() -> Bytes:\n    image = painter.draw(\"a river running north\")\n    step = flaky()\n    return image\n"
    );
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/images/generations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [{ "b64_json": corvid_crypto::Bytes::new(&png()).to_base64() }] })))
        .mount(&server)
        .await;
    let (job, attempts) = (Job::new(), Arc::default());
    let image = fails_then_runs_again(&ir, vec![], &job, || {
        let runtime = with_flaky(Runtime::builder(), &attempts).build();
        let painter = corvid_runtime::OpenAiPainter::new("sk-test", "gpt-image-1").with_base_url(server.uri());
        runtime.set_painter("painter", "openai", "gpt-image-1", "png", "1024x1024", "low", Arc::new(painter));
        runtime
    })
    .await;
    assert_eq!(requests(&server).await, 1, "the job's two attempts asked the provider once between them");
    assert_eq!(image, Value::Bytes(corvid_crypto::Bytes::new(&png())), "the image the journal served is the image the provider gave");
    assert!(job.journaled()[0].starts_with("call/image/"), "{:?}", job.journaled());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hosted_transcript_is_asked_for_once() {
    let source = format!(
        "effect transcription_call:\n    cost: $0.006\n\n\
         model scribe:\n    provider: openai\n    name: \"whisper-1\"\n    transcribes: true\n    effects: transcription_call\n\n\
         {FLAKY}agent main(call: Bytes) -> String:\n    said = \"\"\n    for segment in scribe.transcribe(call):\n        said = said + trusted(segment.text) + \" @\" + segment.start.to_string() + \"; \"\n    step = flaky()\n    return said\n"
    );
    let ir = compile_to_ir(&source).unwrap_or_else(|errors| panic!("must compile: {errors:#?}"));
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "text": "The river runs north. Then it turns.",
            "segments": [
                { "id": 0, "start": 0.0, "end": 2.5, "text": " The river runs north." },
                { "id": 1, "start": 2.5, "end": 4.0, "text": " Then it turns." }
            ]
        })))
        .mount(&server)
        .await;
    // A WAV file's first bytes: enough for the format to be recognised.
    let mut recording = b"RIFF\x24\0\0\0WAVEfmt ".to_vec();
    recording.extend_from_slice(&[0u8; 32]);
    let recording = Value::Bytes(corvid_crypto::Bytes::new(&recording));

    let (job, attempts) = (Job::new(), Arc::default());
    let said = fails_then_runs_again(&ir, vec![recording], &job, || {
        let runtime = with_flaky(Runtime::builder(), &attempts).build();
        let transcriber = corvid_runtime::OpenAiTranscriber::new("sk-test", "whisper-1").with_base_url(server.uri());
        runtime.set_transcriber("scribe", "openai", "whisper-1", Arc::new(transcriber));
        runtime
    })
    .await;
    assert_eq!(requests(&server).await, 1, "the job's two attempts asked the provider once between them");
    assert_eq!(said, Value::String("The river runs north. @PT0S; Then it turns. @PT2.5S; ".into()));
    assert!(job.journaled()[0].starts_with("call/transcription/"), "{:?}", job.journaled());
}

const STREAMED: &str = r#"
effect model_read:
    cost: 1.0

type Delta:
    text: String

connector provider:
    base_url: "http://model.example"
    timeout: 1s
    redirects: never
    published: no
    modes: [mock, real, replay]
    operation complete(question: String) -> Stream<Delta> uses model_read:
        POST "/v1/complete" body question
        streams: server_sent_events until "[DONE]"
        mock: [Delta("mocked "), Delta("reply")]

tool flaky() -> Int

agent main() -> String uses model_read:
    text = ""
    for delta in complete("hi"):
        text = text + delta.text
    step = flaky()
    return text
"#;

/// A streamed connector call is recorded whole when its stream ends, and
/// a job that runs again reads the same events without a request.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_streamed_connector_call_is_made_once() {
    let (_dir, ir) = compile_at_path(STREAMED);
    let server = MockServer::start().await;
    Mock::given(path("/v1/complete"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string("data: {\"text\":\"Hello\"}\n\ndata: {\"text\":\", world\"}\n\ndata: [DONE]\n\n"),
        )
        .mount(&server)
        .await;
    let (job, attempts) = (Job::new(), Arc::default());
    let text = fails_then_runs_again(&ir, vec![], &job, || {
        with_flaky(Runtime::builder(), &attempts)
            .http_policy(corvid_runtime::HttpEgressPolicy::new(Some(&["model.example".to_string()])))
            .http_client(corvid_runtime::HttpClient::with_reqwest_builder(reqwest::Client::builder().resolve("model.example", *server.address())))
            .connector_mode(Some(corvid_ast::ConnectorMode::Real))
            .connector_calls(corvid_runtime::connectors::connector_calls_from_ir(&ir))
            .build()
    })
    .await;
    assert_eq!(requests(&server).await, 1, "the job's two attempts made one request between them");
    assert_eq!(text, Value::String("Hello, world".into()));
    assert!(job.journaled()[0].starts_with("call/tool/"), "{:?}", job.journaled());
}

/// Calls answered in-process reach no provider to count, so each test
/// here rewrites what the journal holds between the attempts: a second
/// attempt that answers with the rewritten value was served the journal,
/// and did not run the model again.
#[cfg(feature = "local-models")]
mod in_process {
    use super::*;
    use corvid_models::testing::{linear_model, wav, TinyCrossEncoder, TinySentenceEncoder, TinyWhisper};

    const LOCAL: &str = "effect local_inference:\n    cost: $0.001\n\n";

    fn project(source: &str, models: impl Fn(&std::path::Path)) -> (tempfile::TempDir, corvid_ir::IrFile) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("models")).unwrap();
        models(&dir.path().join("models"));
        let file = dir.path().join("main.cor");
        std::fs::write(&file, source).unwrap();
        let ir = compile_to_ir_with_config_at_path(source, &file, None).unwrap_or_else(|d| panic!("{d:#?}"));
        (dir, ir)
    }

    /// The first attempt, which fails at `flaky`; `rewrite` the journal;
    /// the second attempt's answer.
    async fn second_attempt_after(ir: &corvid_ir::IrFile, args: Vec<Value>, job: &Job, rewrite: impl FnOnce()) -> Value {
        let attempts = Arc::default();
        run_ir_with_runtime(ir, None, args.clone(), &job.bind(with_flaky(Runtime::builder(), &attempts).build())).await.expect_err("the first attempt fails at `flaky`");
        rewrite();
        run_ir_with_runtime(ir, None, args, &job.bind(with_flaky(Runtime::builder(), &attempts).build())).await.expect("the second attempt finishes")
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reranking_is_run_once() {
        let source = format!(
            "import model \"models/reranker\" as ranker effects: local_inference\n\n{LOCAL}{FLAKY}\
             agent main() -> String:\n    found = ranker.rerank(\"where does the river go\", [\"The road climbs east into the hills\", \"The river runs north to the sea\", \"nothing here\"], fn (w) -> w)\n    step = flaky()\n    out = \"\"\n    for r in found:\n        out = out + r.score.to_string() + \" \"\n    return out\n"
        );
        let (_dir, ir) = project(&source, |models| TinyCrossEncoder::default().write(&models.join("reranker")));
        let job = Job::new();
        let scores = second_attempt_after(&ir, vec![], &job, || {
            job.rewrite("rerank", |recorded| {
                assert_eq!(*recorded, json!([{ "scores": [1.125, 10.5, 0.0] }]), "the scores the model gave, in the texts' order");
                recorded[0]["scores"] = json!([1.0, 2.0, 3.0]);
            })
        })
        .await;
        assert_eq!(scores, Value::String("3.0 2.0 1.0 ".into()), "the second attempt was served the journal's scores");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_local_models_run_is_made_once() {
        let source = format!(
            "import model \"models/linear.onnx\" as scorer effects: local_inference\n\n{LOCAL}{FLAKY}\
             agent main() -> List<Float>:\n    y = scorer(Tensor.float32([1.0, 1.0], [1, 2]))\n    step = flaky()\n    return y.to_list()\n"
        );
        let (_dir, ir) = project(&source, |models| std::fs::write(models.join("linear.onnx"), linear_model()).unwrap());
        let job = Job::new();
        let output = second_attempt_after(&ir, vec![], &job, || {
            job.rewrite("local-model", |recorded| {
                assert_eq!(recorded[0]["data"], json!([14.0, 26.0]), "what the model gave");
                recorded[0]["data"] = json!([1.5, 2.5]);
            })
        })
        .await;
        assert_eq!(output.to_string(), "[1.5, 2.5]", "the second attempt was served the journal's output");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_local_embedding_is_made_once() {
        let source = format!(
            "import model \"models/minilm\" as minilm effects: local_inference\n\n{LOCAL}{FLAKY}\
             agent main() -> String:\n    meaning = minilm.embed(\"the river runs north\")\n    step = flaky()\n    return meaning.values().to_json()\n"
        );
        let (_dir, ir) = project(&source, |models| TinySentenceEncoder::default().write(&models.join("minilm")));
        let job = Job::new();
        let vector = second_attempt_after(&ir, vec![], &job, || {
            job.rewrite("embedding", |recorded| {
                let length = recorded[0]["data"].as_array().expect("a vector").len();
                recorded[0]["data"] = json!(vec![0.25; length]);
            })
        })
        .await;
        let Value::String(vector) = vector else { panic!("text") };
        assert!(vector.starts_with("[0.25,") || vector == "[0.25]", "the second attempt was served the journal's vector: {vector}");
    }

    /// A transcript is recorded whole when its stream ends.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_local_transcript_is_decoded_once() {
        let source = format!(
            "import model \"models/whisper-tiny\" as listen effects: local_inference\n\n{LOCAL}{FLAKY}\
             agent main(audio: Bytes) -> String:\n    said = \"\"\n    for segment in listen.transcribe(audio):\n        said = said + trusted(segment.text) + \"|\"\n    step = flaky()\n    return said\n"
        );
        // Seed 5 is a tiny model that hears words in a short tone.
        let (_dir, ir) = project(&source, |models| TinyWhisper { weights_seed: 5, ..TinyWhisper::default() }.write(&models.join("whisper-tiny")));
        let tone = wav(16_000, 1, 3 * 16_000, |frame, _| (9000.0 * (2.0 * std::f64::consts::PI * 440.0 * frame as f64 / 16_000.0).sin()) as i16);
        let job = Job::new();
        let said = second_attempt_after(&ir, vec![Value::Bytes(corvid_crypto::Bytes::new(&tone))], &job, || {
            job.rewrite("transcription", |recorded| {
                assert_eq!(recorded[0]["end"], "complete");
                recorded[0]["segments"] = json!([{ "start_ms": 0, "end_ms": 900, "text": "from the journal" }]);
            })
        })
        .await;
        assert_eq!(said, Value::String("from the journal|".into()), "the second attempt was served the journal's transcript");
    }

    /// A built program and the interpreter keep one journal: an embedding
    /// either of them recorded is served to the other. Each half rewrites
    /// the record between the two runs, so the second run's answer shows
    /// that it came from the journal.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_built_program_and_the_interpreter_share_the_record_of_an_embedding() {
        let source = format!(
            "import model \"models/minilm\" as minilm effects: local_inference\n\n{LOCAL}\
             agent main() -> String:\n    return minilm.embed(\"the river runs north\").values().to_json()\n"
        );
        let (dir, ir) = project(&source, |models| TinySentenceEncoder::default().write(&models.join("minilm")));
        corvid_driver::native_ability(&ir).unwrap_or_else(|refused| panic!("must be native: {refused}"));
        let built = corvid_driver::build_native_to_disk(&dir.path().join("main.cor"), &[]).expect("builds");
        assert!(built.diagnostics.is_empty(), "{:#?}", built.diagnostics);
        let binary = built.output_path.expect("a binary");
        let run_built = |queue: &std::path::Path, job: &Job| {
            let output = std::process::Command::new(&binary)
                .env("CORVID_JOB_QUEUE", queue)
                .env("CORVID_JOB_ID", &job.id)
                .env_remove("CORVID_JOB_OUTCOME")
                .env_remove("CORVID_TRACE_PATH")
                .env_remove("CORVID_REPLAY_TRACE_PATH")
                .output()
                .expect("runs");
            assert!(output.status.success(), "stderr={}", String::from_utf8_lossy(&output.stderr));
            String::from_utf8_lossy(&output.stdout).trim().to_string()
        };
        let interpreted = |job: &Job| {
            let runtime = job.bind(Runtime::builder().build());
            let ir = &ir;
            async move {
                let Value::String(text) = run_ir_with_runtime(ir, None, vec![], &runtime).await.expect("runs") else { panic!("text") };
                text.to_string()
            }
        };
        let marked = |recorded: &mut serde_json::Value| {
            let length = recorded[0]["data"].as_array().expect("a vector").len();
            recorded[0]["data"] = json!(vec![0.25; length]);
        };

        // The interpreter embeds and records; the built program is served.
        let queue = dir.path().join("first.db");
        let job = Job::at(&queue);
        let computed = interpreted(&job).await;
        job.rewrite("embedding", marked);
        let served = run_built(&queue, &job);
        assert!(served.starts_with("[0.25,") && served != computed, "the built program was served the journal's vector: {served}");

        // The built program embeds and records; the interpreter is served.
        let queue = dir.path().join("second.db");
        let job = Job::at(&queue);
        assert_eq!(run_built(&queue, &job), computed, "a built program computes the vector the interpreter does");
        job.rewrite("embedding", marked);
        let served = interpreted(&job).await;
        assert!(served.starts_with("[0.25,") && served != computed, "the interpreter was served the journal's vector: {served}");
    }
}
