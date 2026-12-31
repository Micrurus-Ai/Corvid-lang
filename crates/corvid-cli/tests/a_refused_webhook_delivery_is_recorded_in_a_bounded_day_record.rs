//! What each server's traces record about a `verified` route's
//! deliveries (`docs/proposals/a-webhook-check-is-traced-alike.md`).
//!
//! A verified delivery's check is recorded in the run that handles it,
//! directly after its `route.request`. A refused delivery is not a run: it
//! leaves no run trace, only one line in the day's record of refused
//! deliveries, which holds route, scheme, delivery id and error, never the
//! payload or the signature. Anyone can send a forged delivery, so the
//! record is bounded: past its daily cap the file stops growing and one
//! line counts the rest.
//!
//! The same program runs on `corvid serve` and on the built server, and
//! each is held to the same record.

mod serve_support;

use corvid_crypto::{hmac_sha256, Bytes, HmacKey};
use corvid_runtime::refused_deliveries::{MORE_REFUSED_EVENT, MOST_RECORDED_PER_DAY, REFUSED_EVENT};
use corvid_trace_schema::{read_events_from_path, TraceEvent};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

const KEY: &str = "corvid-github-bounded-record-key";

const PROGRAM: &str = r#"traces:
    location: env("CORVID_TEST_TRACE_DIR")
    keep: 720 hours

server hooks:
    route POST "/webhooks/github" body Bytes verified github(secret: "GITHUB_WEBHOOK_SECRET", replays: accepted) -> json Int:
        return body.length()
"#;

/// A payload no record may hold.
const PAYLOAD: &str = r#"{"action":"opened","secret_marker":"payload-must-not-be-recorded-9f3e"}"#;

fn signature(body: &str) -> String {
    format!("sha256={}", hmac_sha256(&Bytes::new(body.as_bytes()), HmacKey::Bytes(&Bytes::from_utf8_text(KEY))).to_hex())
}

fn deliver(port: u16, signature: &str, delivery: &str) -> u16 {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let head = format!(
        "POST /webhooks/github HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nX-Hub-Signature-256: {signature}\r\nX-GitHub-Delivery: {delivery}\r\nConnection: close\r\n\r\n",
        PAYLOAD.len()
    );
    stream.write_all(head.as_bytes()).unwrap();
    stream.write_all(PAYLOAD.as_bytes()).unwrap();
    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    raw.split_whitespace().nth(1).and_then(|status| status.parse().ok()).unwrap_or(0)
}

fn host_events(path: &Path) -> Vec<(String, serde_json::Value)> {
    read_events_from_path(path)
        .unwrap_or_else(|error| panic!("{} does not read as a trace: {error}", path.display()))
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } => Some((name, payload)),
            _ => None,
        })
        .collect()
}

/// A run that starts in a day's last two minutes waits for the next day.
#[test]
fn the_record_is_of_one_day_whenever_the_test_runs() {
    let midnight = 86_400 * 20_818;
    assert_eq!(serve_support::left_of_a_short_day(midnight - 30), Some(30));
    assert_eq!(serve_support::left_of_a_short_day(midnight - 121), None);
    assert_eq!(serve_support::left_of_a_short_day(midnight), None);
}

#[test]
fn a_built_server_records_a_verified_check_in_its_run_and_refusals_in_one_bounded_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    records_a_verified_check_in_its_run_and_refusals_in_one_bounded_file(serve_support::built_server(dir.path()));
}

#[test]
fn corvid_serve_records_a_verified_check_in_its_run_and_refusals_in_one_bounded_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .args(["serve", "main.cor", "--listen", "127.0.0.1:0"])
        .env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE")
        .current_dir(dir.path());
    records_a_verified_check_in_its_run_and_refusals_in_one_bounded_file(command);
}

fn records_a_verified_check_in_its_run_and_refusals_in_one_bounded_file(mut command: std::process::Command) {
    let traces = tempfile::tempdir().unwrap();
    command.env("GITHUB_WEBHOOK_SECRET", KEY).env("CORVID_TEST_TRACE_DIR", traces.path()).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);

    serve_support::with_the_day_ahead();
    assert_eq!(deliver(port, &signature(PAYLOAD), "genuine-1"), 200);
    let forged = signature("a different body");
    let past_the_cap = 40;
    for n in 0..MOST_RECORDED_PER_DAY + past_the_cap {
        assert_eq!(deliver(port, &forged, &format!("forged-{n}")), 401);
    }
    let _ = child.kill();
    let _ = child.wait();

    let files: Vec<PathBuf> = std::fs::read_dir(traces.path())
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
        .collect();
    let (records, runs): (Vec<&PathBuf>, Vec<&PathBuf>) =
        files.iter().partition(|path| path.file_name().unwrap().to_string_lossy().starts_with("refused-deliveries-"));
    assert_eq!(records.len(), 1, "one record for the day: {files:?}");
    assert_eq!(runs.len(), 1, "only the genuine delivery is a run; a refused one leaves no run trace: {files:?}");

    let run = host_events(runs[0]);
    assert_eq!(run[0].0, "route.request", "{run:?}");
    assert_eq!(run[1].0, "webhook.verified", "the check comes directly after the request: {run:?}");
    assert_eq!(run[1].1, serde_json::json!({ "route": "/webhooks/github", "scheme": "github", "delivery_id": "genuine-1" }));

    let record = host_events(records[0]);
    let refused: Vec<_> = record.iter().filter(|(name, _)| name == REFUSED_EVENT).collect();
    assert_eq!(refused.len() as u64, MOST_RECORDED_PER_DAY, "the record holds the cap's refusals one by one");
    assert_eq!(
        refused[0].1,
        serde_json::json!({ "route": "/webhooks/github", "scheme": "github", "delivery_id": "forged-0", "error": "webhook_signature_invalid" })
    );
    let (last, counted) = record.last().unwrap();
    assert_eq!(last, MORE_REFUSED_EVENT);
    assert_eq!(counted["not_recorded_one_by_one"], past_the_cap, "one line counts the rest");

    let text = std::fs::read_to_string(records[0]).unwrap();
    assert!(!text.contains("payload-must-not-be-recorded"), "the record holds a payload");
    assert!(!text.contains(forged.trim_start_matches("sha256=")), "the record holds a signature");
    assert!(!text.contains(KEY), "the record holds the secret");
    assert!(text.len() < 400 * (MOST_RECORDED_PER_DAY as usize + 2), "the record is {} bytes", text.len());
}
