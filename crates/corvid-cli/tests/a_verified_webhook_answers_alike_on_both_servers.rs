//! A `verified` route on both servers: `corvid serve` and the server
//! `corvid build --target server` makes check a provider's signature over
//! the bytes that arrived, by one check (`corvid_runtime::webhook_route`),
//! and answer every delivery alike. A genuine delivery runs the handler;
//! a forged, changed or unsigned one, and one whose signed time is outside
//! the route's declared window, is refused 401 before the handler runs. A
//! server whose secret is not set refuses to start, by the same sentence.
//! The secret is never in an answer, a log line or a trace.
//!
//! Both servers record each delivery alike
//! (`docs/proposals/a-webhook-check-is-traced-alike.md`): a verified one
//! as `webhook.verified` directly after its run's `route.request`, a
//! refused one as a line in the day's record of refused deliveries, with
//! no run of its own. A verified delivery whose body is then refused is a
//! run: its request and its check, and no handler.

mod serve_support;

use corvid_crypto::{hmac_sha256, Bytes, HmacKey};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const STRIPE_KEY: &str = "whsec_corvid_pair_test_7rT2kQ9vXc4Lm8Np";
const GITHUB_KEY: &str = "corvid-github-pair-test-key";

const PROGRAM: &str = r#"type PaymentEvent:
    id: String

traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server payments:
    route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return "received " + body.id
    route POST "/webhooks/github" body Bytes verified github(secret: "GITHUB_WEBHOOK_SECRET", replays: accepted) -> json Int:
        return body.length()
"#;

/// The provider's payload carries fields the program does not declare.
const EVENT: &str = r#"{"id":"evt_1QZ","object":"event","type":"payment_intent.succeeded","data":{"amount":2000}}"#;

/// A payload that gives a key twice. A provider writes its own payload and
/// signs every byte, so it is read as it was, its last value kept, and
/// not refused as a caller's body is.
const EVENT_WITH_A_KEY_TWICE: &str = r#"{"id":"evt_1","id":"evt_2","object":"event"}"#;

/// A payload the provider signs that does not decode as a `PaymentEvent`.
const NOT_AN_EVENT: &str = r#"{"object":"event","type":"ping"}"#;

struct Running {
    child: Child,
    port: u16,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    /// Stop the server and give back what it wrote on standard error.
    fn stop(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let mut said = String::new();
        if let Some(mut stderr) = self.child.stderr.take() {
            let _ = stderr.read_to_string(&mut said);
        }
        said
    }
}

fn with_secret(command: &mut Command, dir: &Path, traces: &Path, secret: Option<&str>) {
    command.env_remove("STRIPE_WEBHOOK_SECRET").env_remove("GITHUB_WEBHOOK_SECRET").env("CORVID_TEST_TRACE_DIR", traces).current_dir(dir);
    if let Some(secret) = secret {
        command.env("STRIPE_WEBHOOK_SECRET", secret).env("GITHUB_WEBHOOK_SECRET", GITHUB_KEY);
    }
}

fn served(dir: &Path, traces: &Path, secret: Option<&str>) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE");
    with_secret(&mut command, dir, traces, secret);
    command
}

fn built(dir: &Path, traces: &Path, secret: Option<&str>) -> Command {
    let mut command = serve_support::built_server(dir);
    with_secret(&mut command, dir, traces, secret);
    command
}

fn start(mut command: Command) -> Running {
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::piped()));
    Running { child, port }
}

fn hmac_hex(key: &str, message: &[u8]) -> String {
    hmac_sha256(&Bytes::new(message), HmacKey::Bytes(&Bytes::from_utf8_text(key))).to_hex()
}

fn now_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn stripe_signature(timestamp: u64, body: &str) -> String {
    format!("t={timestamp},v1={}", hmac_hex(STRIPE_KEY, format!("{timestamp}.{body}").as_bytes()))
}

/// The status and body of one Stripe delivery.
fn deliver(port: u16, signature: Option<&str>, body: &str) -> (u16, String) {
    deliver_to(port, "/webhooks/stripe", &signature.map(|signature| ("Stripe-Signature", signature)).into_iter().collect::<Vec<_>>(), body)
}

/// The status and body of one delivery to `path`, with its signature
/// and delivery headers.
fn deliver_to(port: u16, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let mut head = format!("POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(body.as_bytes()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let status = raw.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0);
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or_default();
    // A chunked answer's body sits between its size lines.
    let reply = if raw.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        reply.lines().filter(|line| !line.is_empty() && !line.chars().all(|c| c.is_ascii_hexdigit())).collect::<Vec<_>>().join("")
    } else {
        reply.to_string()
    };
    (status, reply)
}

/// Every delivery, signed every way, and what the server answered.
fn answers(port: u16) -> Vec<(&'static str, u16, String)> {
    // One day's record is read after.
    serve_support::with_the_day_ahead();
    let fresh = now_s();
    let genuine = stripe_signature(fresh, EVENT);
    let tampered = EVENT.replacen("2000", "9000", 1);
    let other_key = format!("t={fresh},v1={}", hmac_hex("whsec_someone_elses_key", format!("{fresh}.{EVENT}").as_bytes()));
    // Signed correctly, but ten minutes ago: outside the declared five.
    let stale = stripe_signature(fresh - 600, EVENT);
    // Signed four minutes ago: inside the window.
    let recent = stripe_signature(fresh - 240, EVENT);
    // Signed by the provider, but not a `PaymentEvent`: it has no `id`.
    let signed_not_an_event = stripe_signature(fresh, NOT_AN_EVENT);
    let signed_with_a_key_twice = stripe_signature(fresh, EVENT_WITH_A_KEY_TWICE);
    let cases: Vec<(&'static str, Option<&str>, &str)> = vec![
        ("signed, a key given twice", Some(&signed_with_a_key_twice), EVENT_WITH_A_KEY_TWICE),
        ("genuine", Some(&genuine), EVENT),
        ("recent", Some(&recent), EVENT),
        ("signed, not an event", Some(&signed_not_an_event), NOT_AN_EVENT),
        ("changed body", Some(&genuine), &tampered),
        ("another key", Some(&other_key), EVENT),
        ("unsigned", None, EVENT),
        ("stale", Some(&stale), EVENT),
    ];
    let mut answered: Vec<(&'static str, u16, String)> = cases.into_iter().map(|(case, signature, body)| {
        let (status, reply) = deliver(port, signature, body);
        (case, status, reply)
    }).collect();
    // GitHub signs the raw body and no time; its route takes `Bytes`.
    let github = format!("sha256={}", hmac_hex(GITHUB_KEY, EVENT.as_bytes()));
    let (status, reply) = deliver_to(port, "/webhooks/github", &[("X-Hub-Signature-256", &github), ("X-GitHub-Delivery", "gh-genuine-1")], EVENT);
    answered.push(("github genuine", status, reply));
    let (status, reply) = deliver_to(port, "/webhooks/github", &[("X-Hub-Signature-256", &github), ("X-GitHub-Delivery", "gh-changed-2")], &tampered);
    answered.push(("github changed body", status, reply));
    answered
}

/// Every file under `dir`, read as text.
fn all_text(dir: &Path) -> String {
    let mut text = String::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            text.push_str(&all_text(&path));
        } else {
            text.push_str(&String::from_utf8_lossy(&std::fs::read(&path).unwrap_or_default()));
        }
    }
    text
}

/// The trace at `path`, every event.
fn trace_events(path: &Path) -> Vec<TraceEvent> {
    read_events_from_path(path).unwrap_or_else(|error| panic!("{} does not read as a trace: {error}", path.display()))
}

/// The host events of `events`, by name and payload.
fn host_events_of(events: &[TraceEvent]) -> Vec<(String, serde_json::Value)> {
    events
        .iter()
        .filter_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } => Some((name.clone(), payload.clone())),
            _ => None,
        })
        .collect()
}

/// What a server's traces directory records about the deliveries: each
/// run's `webhook.verified` payload, sorted, the day's record's
/// `webhook.refused` payloads, in the order they came, and the host
/// events of each run whose handler never started, sorted. Each run
/// starts with its request and then the check.
type Recorded = (Vec<serde_json::Value>, Vec<serde_json::Value>, Vec<Vec<(String, serde_json::Value)>>);

fn recorded_deliveries(server: &str, traces: &Path) -> Recorded {
    let mut verified = Vec::new();
    let mut refused = Vec::new();
    let mut not_handled = Vec::new();
    let mut records = 0;
    for entry in std::fs::read_dir(traces).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "jsonl") {
            continue;
        }
        let all = trace_events(&path);
        let events = host_events_of(&all);
        if path.file_name().unwrap().to_string_lossy().starts_with("refused-deliveries-") {
            records += 1;
            assert!(events.iter().all(|(name, _)| name == "webhook.refused"), "{server}: the day's record holds {events:?}");
            refused.extend(events.into_iter().map(|(_, payload)| payload));
            continue;
        }
        let names: Vec<&str> = events.iter().take(2).map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["route.request", "webhook.verified"], "{server}: a run starts with its request, then the check: {events:?}");
        assert!(events.iter().all(|(name, _)| name != "webhook.refused"), "{server}: a refusal recorded in a run: {events:?}");
        verified.push(events[1].1.clone());
        if !all.iter().any(|event| matches!(event, TraceEvent::RunStarted { .. })) {
            not_handled.push(events);
        }
    }
    assert_eq!(records, 1, "{server}: one day's record of refused deliveries");
    verified.sort_by_key(|payload| payload.to_string());
    not_handled.sort_by_key(|events| format!("{events:?}"));
    (verified, refused, not_handled)
}

#[test]
fn both_servers_answer_every_delivery_alike_and_never_say_the_secret() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let (serve_traces, built_traces) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

    let serve = start(served(dir.path(), serve_traces.path(), Some(STRIPE_KEY)));
    let from_serve = answers(serve.port);
    let serve_said = serve.stop();
    let server = start(built(dir.path(), built_traces.path(), Some(STRIPE_KEY)));
    let from_built = answers(server.port);
    let built_said = server.stop();

    let expected: Vec<(&str, u16, &str)> = vec![
        ("genuine", 200, "received evt_1QZ"),
        ("recent", 200, "received evt_1QZ"),
        ("signed, a key given twice", 200, "received evt_2"),
        ("signed, not an event", 400, "invalid_body"),
        ("changed body", 401, "webhook_signature_invalid"),
        ("another key", 401, "webhook_signature_invalid"),
        ("unsigned", 401, "webhook_signature_invalid"),
        ("stale", 401, "webhook_expired"),
        ("github genuine", 200, "90"),
        ("github changed body", 401, "webhook_signature_invalid"),
    ];
    for (case, status, said) in &expected {
        let serve = from_serve.iter().find(|(name, ..)| name == case).unwrap();
        assert_eq!((serve.1, serve.2.contains(said)), (*status, true), "corvid serve, {case}: {}", serve.2);
    }
    assert_eq!(from_built, from_serve, "the built server answers every delivery as corvid serve does");

    let (serve_verified, serve_refused, serve_not_handled) = recorded_deliveries("corvid serve", serve_traces.path());
    let stripe = |error: &str| serde_json::json!({ "route": "/webhooks/stripe", "scheme": "stripe", "delivery_id": null, "error": error });
    let github = |error: &str| serde_json::json!({ "route": "/webhooks/github", "scheme": "github", "delivery_id": "gh-changed-2", "error": error });
    assert_eq!(
        serve_refused,
        vec![
            stripe("webhook_signature_invalid"),
            stripe("webhook_signature_invalid"),
            stripe("webhook_signature_invalid"),
            stripe("webhook_expired"),
            github("webhook_signature_invalid"),
        ],
        "corvid serve records each refusal, and only route, scheme, delivery id and error"
    );
    let verified = |route: &str, scheme: &str, delivery: Option<&str>| serde_json::json!({ "route": route, "scheme": scheme, "delivery_id": delivery });
    assert_eq!(
        serve_verified,
        vec![
            verified("/webhooks/github", "github", Some("gh-genuine-1")),
            verified("/webhooks/stripe", "stripe", None),
            verified("/webhooks/stripe", "stripe", None),
            verified("/webhooks/stripe", "stripe", None),
            verified("/webhooks/stripe", "stripe", None),
        ],
        "corvid serve records each verified check in the run that handles it, a body it then refuses included"
    );
    // The signed delivery whose body did not decode is a run of its own:
    // its request, its check, and its refusal by status and code (item
    // 399), and the handler never started.
    assert_eq!(
        serve_not_handled,
        vec![vec![
            ("route.request".to_string(), serde_json::json!({ "method": "POST", "route": "/webhooks/stripe" })),
            ("webhook.verified".to_string(), verified("/webhooks/stripe", "stripe", None)),
            ("request.refused".to_string(), serde_json::json!({ "status": 400, "error": "invalid_body" })),
        ]],
        "corvid serve records the signed delivery it refused for its body as a run"
    );
    assert_eq!(
        recorded_deliveries("the built server", built_traces.path()),
        (serve_verified, serve_refused, serve_not_handled),
        "the built server records every delivery as corvid serve does"
    );

    for (server, said, traces) in [("corvid serve", &serve_said, serve_traces.path()), ("the built server", &built_said, built_traces.path())] {
        let recorded = all_text(traces);
        for key in [STRIPE_KEY, GITHUB_KEY] {
            for (case, _, reply) in from_serve.iter().chain(&from_built) {
                assert!(!reply.contains(key), "{server} answered {case} with a secret");
            }
            assert!(!said.contains(key), "{server} logged a secret");
            assert!(!recorded.contains(key), "{server} traced a secret");
        }
    }
}

#[test]
fn both_servers_refuse_to_start_without_the_secret_by_the_same_sentence() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let traces = tempfile::tempdir().unwrap();
    let refusal = |mut command: Command| {
        let out = command.stdin(Stdio::null()).output().unwrap();
        assert!(!out.status.success(), "a server without its secret started");
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    let sentence = "route `POST /webhooks/stripe` is verified with `stripe`, but the secret `STRIPE_WEBHOOK_SECRET` is not set";
    let serve = refusal(served(dir.path(), traces.path(), None));
    let built = refusal(built(dir.path(), traces.path(), None));
    assert!(serve.contains(sentence), "corvid serve: {serve}");
    assert!(built.contains(sentence), "the built server: {built}");
}
