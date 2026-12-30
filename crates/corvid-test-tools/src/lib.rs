//! Mock `#[tool]` implementations used by the typed-tool parity harness.
//!
//! Every tool here reads its return value from a dedicated env var so
//! the harness can reuse one linked staticlib across fixtures that need
//! different values. Setting env vars per-invocation avoids a rebuild
//! per test — Corvid programs are the only things that change between
//! fixtures, not the Rust tool implementations.
//!
//! The env-var indirection is NOT the mechanism real tools should use
//! at runtime. Real tools compute their return values (e.g. an LLM call,
//! a DB query). These mocks exist purely to keep tests fast + isolated
//! while the typed-ABI dispatch path is exercised end-to-end.

use corvid_macros::tool;

// The archive this one replaces at link time (through
// `CORVID_RUNTIME_STATICLIB_OVERRIDE`) carries the runtime, the
// interpreter and the stamp a native link checks; linking the crate here
// keeps all three in this archive.
pub use corvid_native_runtime;

fn env_i64(key: &str) -> i64 {
    std::env::var(key)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "corvid-test-tools: env var `{key}` is missing or not a valid i64; \
                 set it before spawning the test binary"
            )
        })
}

#[allow(dead_code)]
fn env_bool(key: &str) -> bool {
    match std::env::var(key).ok().as_deref() {
        Some("1") | Some("true") | Some("True") => true,
        Some("0") | Some("false") | Some("False") => false,
        other => panic!(
            "corvid-test-tools: env var `{key}` = {other:?} is not a recognised bool"
        ),
    }
}

#[allow(dead_code)]
fn env_f64(key: &str) -> f64 {
    std::env::var(key)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "corvid-test-tools: env var `{key}` is missing or not a valid f64"
            )
        })
}

#[allow(dead_code)]
fn env_string(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| {
        panic!("corvid-test-tools: env var `{key}` is missing")
    })
}

// ------------------------------------------------------------
// Legacy-compatible mock tools.
// Kept under their original names so the existing parity fixtures
// keep working after the dispatch mechanism flip from env-var-registry
// to typed-ABI-direct-call.
// ------------------------------------------------------------

#[tool("answer")]
async fn answer() -> i64 {
    env_i64("CORVID_TEST_TOOL_ANSWER")
}

#[tool("base")]
async fn base() -> i64 {
    env_i64("CORVID_TEST_TOOL_BASE")
}

#[tool("flag")]
async fn flag() -> i64 {
    env_i64("CORVID_TEST_TOOL_FLAG")
}

#[tool("a")]
async fn a() -> i64 {
    env_i64("CORVID_TEST_TOOL_A")
}

#[tool("b")]
async fn b() -> i64 {
    env_i64("CORVID_TEST_TOOL_B")
}

#[tool("leaf")]
async fn leaf() -> i64 {
    env_i64("CORVID_TEST_TOOL_LEAF")
}

// ------------------------------------------------------------
// Mock tools exercising each scalar arg type and mixed shapes.
// ------------------------------------------------------------

#[tool("double_int")]
async fn double_int(n: i64) -> i64 {
    n * 2
}

#[tool("negate_bool")]
async fn negate_bool(b: bool) -> bool {
    !b
}

#[tool("triple_float")]
async fn triple_float(x: f64) -> f64 {
    x * 3.0
}

#[tool("echo_string")]
async fn echo_string(s: String) -> String {
    s
}

#[tool("grounded_echo")]
async fn grounded_echo(s: String) -> String {
    s
}

#[tool("greet_string")]
async fn greet_string(name: String) -> String {
    format!("hi {name}")
}

/// Fails with a message when `name` is empty, as a tool whose service
/// is down does: the `Err` reaches Corvid as a failed call, an outage.
/// Takes a secret as a `Secret`, which wipes its text on drop, and
/// answers only its length: the tool reads the text without holding a
/// plain copy.
#[tool("secret_length")]
async fn secret_length(key: corvid_runtime::corvid_crypto::Secret) -> i64 {
    key.expose_text().map(|text| text.chars().count() as i64).unwrap_or(-1)
}

/// Answers `ms` after waiting `ms` milliseconds: a call slow enough for
/// a `try ... timeout` to cut off.
#[tool("slow_answer")]
async fn slow_answer(ms: i64) -> i64 {
    tokio::time::sleep(std::time::Duration::from_millis(ms.max(0) as u64)).await;
    ms
}

#[tool("lookup_or_fail")]
async fn lookup_or_fail(name: String) -> Result<i64, String> {
    if name.is_empty() {
        Err("the lookup service is down".to_string())
    } else {
        Ok(name.chars().count() as i64)
    }
}

#[tool("string_len")]
async fn string_len(s: String) -> i64 {
    s.chars().count() as i64
}

#[tool("add_two")]
async fn add_two(a: i64, b: i64) -> i64 {
    a + b
}

/// A tool of the program's own with structured arguments and answer
/// (native scalar boundaries B2b). It answers with the ticket's severity,
/// the budget it was given and the ticket's title, so a test can see the
/// public JSON each tier sent it.
#[tool("assign_ticket")]
async fn assign_ticket(
    ticket: corvid_runtime::serde_json::Value,
    budget: corvid_runtime::serde_json::Value,
) -> corvid_runtime::serde_json::Value {
    corvid_runtime::serde_json::json!({
        "owner": ticket["owner"],
        "severity": ticket["severity"],
        "budget": budget,
        "title": ticket["title"],
    })
}

/// A tool of the program's own that takes and answers untyped JSON
/// (`JsonValue`): it answers the JSON it was given under `got`, with the
/// note it was given, so a test can see the JSON each engine sent it.
#[tool("file_order")]
async fn file_order(
    order: corvid_runtime::serde_json::Value,
    note: String,
) -> corvid_runtime::serde_json::Value {
    corvid_runtime::serde_json::json!({ "got": order, "note": note })
}
