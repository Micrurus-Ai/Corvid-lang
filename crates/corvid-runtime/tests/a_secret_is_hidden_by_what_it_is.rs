//! A secret is hidden because of what it is, not because of what its
//! environment variable is called (readiness 635).
//!
//! Before, a value was replaced only when its variable's name ended in
//! `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD`. A database address that
//! holds a password, or a credential kept under another name, was written
//! to a trace and to a stopped job's record as it was, and several calls
//! printed a network library's error unchanged, address and all.
//!
//! Each test here fails one kind of call, or writes one kind of record,
//! with a secret in it, and reads what came out. Every secret is a fake
//! made for the test, and no assertion prints the text it searched: it
//! names the place that leaked.

use std::net::TcpListener;
use std::time::Duration;

use corvid_runtime::http_trust::HttpTrust;
use corvid_runtime::jwt_verify::{JwksFetcher, ReqwestJwksFetcher};
use corvid_runtime::sign_in::identity::ProviderGateway;
use corvid_runtime::sign_in::net::HttpProviderGateway;
use corvid_runtime::{HttpClient, HttpRequest, RedactionSet, SecretRuntime, TraceEvent, Tracer};

const PASSWORD: &str = "fake-password-for-a-test";
const KEY: &str = "fake-key-for-a-test";
const REPLACED: &str = "<redacted>";

/// A port nothing listens on.
fn closed_port() -> u16 {
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    port
}

/// An HTTP address nothing listens on, with a password before its host
/// and a key in its query.
fn closed_address() -> String {
    format!("http://someone:{PASSWORD}@127.0.0.1:{}/v1/items?api_key={KEY}", closed_port())
}

/// `text` holds neither fake secret. The message names `place` only.
fn assert_no_secret(place: &str, text: &str) {
    assert!(!text.contains(PASSWORD), "{place} printed the password");
    assert!(!text.contains(KEY), "{place} printed the key");
}

/// What a trace file holds after `event` is written to it by a tracer
/// opened as every command opens one.
fn written_to_a_trace(args: Vec<serde_json::Value>) -> String {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.jsonl");
    let tracer = Tracer::open_path(&path, "run");
    tracer.emit(TraceEvent::ToolCall { ts_ms: 1, run_id: "run".into(), tool: "charge".into(), args });
    tracer.close();
    std::fs::read_to_string(&path).unwrap()
}

/// A database address in a variable whose name says nothing: the password
/// in it is replaced in a trace, and the host and database stay.
#[test]
fn a_trace_does_not_hold_the_password_of_a_database_address() {
    let address = format!("postgres://app:{PASSWORD}@127.0.0.1:1/orders");
    std::env::set_var("CORVID_TEST_635_ORDERS_DATABASE", &address);
    let trace = written_to_a_trace(vec![serde_json::json!(format!("cannot open {address}")), serde_json::json!({ "password": PASSWORD })]);
    std::env::remove_var("CORVID_TEST_635_ORDERS_DATABASE");
    assert_no_secret("the trace", &trace);
    assert!(trace.contains(&format!("postgres://app:{REPLACED}@127.0.0.1:1/orders")), "the trace keeps the host and the database");
}

/// The password of an address the runtime has never seen is replaced too:
/// the shape of an address says which part is the password.
#[test]
fn a_trace_does_not_hold_the_password_of_an_address_it_has_not_seen() {
    let trace = written_to_a_trace(vec![serde_json::json!("redis://worker:fake-unseen-password-for-a-test@cache.internal:6379/0")]);
    assert!(!trace.contains("fake-unseen-password-for-a-test"), "the trace printed a password inside an address");
    assert!(trace.contains(&format!("redis://worker:{REPLACED}@cache.internal:6379/0")), "the trace keeps the host");
}

/// A secret the program read is replaced whatever its variable is called,
/// in a trace that was already open when it was read.
#[test]
fn a_trace_does_not_hold_a_secret_read_under_any_name() {
    const CREDENTIAL: &str = "fake-credential-for-a-test";
    std::env::set_var("CORVID_TEST_635_PAYMENTS_CREDENTIAL", CREDENTIAL);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.jsonl");
    let tracer = Tracer::open_path(&path, "run");
    let read = SecretRuntime::new().read_env("CORVID_TEST_635_PAYMENTS_CREDENTIAL").unwrap();
    std::env::remove_var("CORVID_TEST_635_PAYMENTS_CREDENTIAL");
    assert!(read.present);
    tracer.emit(TraceEvent::ToolCall { ts_ms: 1, run_id: "run".into(), tool: "charge".into(), args: vec![serde_json::json!(format!("Bearer {CREDENTIAL}"))] });
    tracer.close();
    let trace = std::fs::read_to_string(&path).unwrap();
    assert!(!trace.contains(CREDENTIAL), "the trace printed a secret the program read");
    assert!(trace.contains(&format!("Bearer {REPLACED}")), "the trace says a secret was there");
    // What a failure's message shows a fallback, and what a stopped
    // job's record keeps, are made the same way.
    assert!(!tracer.redact_text(&format!("refused: {CREDENTIAL}")).contains(CREDENTIAL), "a failure's message printed a secret the program read");
    let stopped = corvid_runtime::stopped_program_output(format!("error: refused {CREDENTIAL}").as_bytes(), 200, &RedactionSet::from_env());
    assert!(!stopped.said.contains(CREDENTIAL), "a stopped job's record printed a secret the program read");
}

/// A stopped job's record keeps the end of what the program printed: the
/// password inside an address there is replaced.
#[test]
fn a_stopped_jobs_record_does_not_hold_the_password_of_an_address() {
    let output = format!("error: cannot connect to postgres://app:{PASSWORD}@db.internal/orders");
    let stopped = corvid_runtime::stopped_program_output(output.as_bytes(), 200, &RedactionSet::from_env());
    assert_no_secret("a stopped job's record", &stopped.said);
    assert!(stopped.said.contains("db.internal/orders"), "the record keeps the host and the database");
}

/// `std:http`: a request that cannot be sent names the server it was
/// sent to, without the password or the query.
#[tokio::test]
async fn a_failed_request_names_the_server_without_its_credentials() {
    let address = closed_address();
    let request = HttpRequest::new("GET", &address, Duration::from_secs(5), corvid_runtime::http::RedirectPolicy::Never);
    let error = HttpClient::new().send(&request).await.expect_err("nothing listens there").to_string();
    assert_no_secret("a failed request's error", &error);
    assert!(error.contains("127.0.0.1"), "the error names the server");
}

/// Tables on Postgres: a connection that cannot be made names no password.
#[tokio::test]
async fn a_failed_database_connection_does_not_print_the_password() {
    let address = format!("postgres://app:{PASSWORD}@127.0.0.1:{}/orders?connect_timeout=2", closed_port());
    let error = match corvid_runtime::tables::PostgresTables::connect(&address, false).await {
        Ok(_) => panic!("nothing listens there"),
        Err(error) => error.to_string(),
    };
    assert_no_secret("a failed database connection's error", &error);
    assert!(error.contains("cannot connect to the Postgres database"), "the error says what failed");
}

/// Sign-in: fetching a provider's signing keys from an address that
/// cannot be reached.
#[test]
fn a_failed_signing_key_fetch_does_not_print_its_address_credentials() {
    let fetcher = ReqwestJwksFetcher::new(&HttpTrust::built_in_only()).unwrap();
    let error = fetcher.fetch(&closed_address()).expect_err("nothing listens there");
    // Both forms: a log line may hold either.
    let error = format!("{error} {error:?}");
    assert_no_secret("a failed signing-key fetch", &error);
}

/// Sign-in: asking a provider who the person is, at an address that
/// cannot be reached.
#[test]
fn a_failed_sign_in_call_does_not_print_its_address_credentials() {
    let gateway = HttpProviderGateway::new(&HttpTrust::built_in_only()).unwrap();
    let error = gateway.fetch_userinfo(&closed_address(), "fake-access-token-for-a-test").expect_err("nothing listens there");
    assert_no_secret("a failed sign-in call", &error);
    assert!(!error.contains("fake-access-token-for-a-test"), "a failed sign-in call printed the access token");
}

/// `std:http`: a failure the runtime words itself names the address the
/// program gave. The password inside it is replaced; the rest stays, since
/// it is the program's own request.
#[tokio::test]
async fn a_refused_request_names_its_address_without_the_password() {
    let address = format!("http://someone:{PASSWORD}@[not-a-host/v1/items?page=2");
    let request = HttpRequest::new("GET", &address, Duration::from_secs(5), corvid_runtime::http::RedirectPolicy::Never);
    let error = HttpClient::new().send(&request).await.expect_err("the address is not one").to_string();
    assert!(!error.contains(PASSWORD), "a refused request's error printed the password");
    assert!(error.contains(&format!("someone:{REPLACED}@")), "the error says a password was there");
    assert!(error.contains("page=2"), "the error keeps the rest of the address");
}

/// The one function every call uses: an address in a library's error
/// keeps its host and path and loses its credentials, and a secret the
/// process read is replaced wherever the library echoed it.
#[test]
fn a_library_error_is_made_into_text_without_credentials() {
    corvid_runtime::known_secrets::note("fake-secret-a-library-echoed-back");
    let written = format!("error sending request for url (https://someone:{PASSWORD}@api.internal:8443/v1/items?api_key={KEY}): refused fake-secret-a-library-echoed-back");
    let shown = corvid_runtime::library_error::message(&written);
    assert_no_secret("a library's error", &shown);
    assert_eq!(shown, format!("error sending request for url (https://api.internal:8443/v1/items): refused {REPLACED}"));
}
