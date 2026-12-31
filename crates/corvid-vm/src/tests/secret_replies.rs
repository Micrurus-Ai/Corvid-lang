//! What is written down of a reply whose tool may answer a `Secret`.
//!
//! No JSON can make a `Secret`, so a reply that holds one never fits the
//! type its tool declares. The trace used to hold that reply as it came,
//! the secret in plain text. It holds what the declared type names, or the
//! failure alone, and so does the record a held request or a durable job
//! keeps.

use super::*;
use corvid_runtime::held_record::{CallRecordStore, HeldRecord};
use std::collections::HashMap;
use std::sync::Mutex;

const TEXT: &str = "obviously-fake-password";

/// A program whose agent calls `fetch`, declared to return `returns`.
fn program(returns: &str) -> String {
    format!(
        r#"
type Login:
    name: String
    password: Secret

type Account:
    name: String
    password: Option<Secret>

type Entry:
    | Closed
    | Open(login: Login)

type Checked:
    code: String where not_blank
    size: Int where between(1, 9)
    password: Option<Secret>

type Renamed:
    @json(key: "by-key")
    by_key: Map<String, Int>
    password: Option<Secret>

type Scored:
    answer: Uncertain<Secret>

type Plain:
    name: String
    pages: Int

tool fetch() -> {returns}

agent main() -> String:
    got = fetch()
    return "used"
"#
    )
}

fn answering(reply: serde_json::Value) -> corvid_runtime::RuntimeBuilder {
    Runtime::builder().tool("fetch", move |_| {
        let reply = reply.clone();
        async move { Ok(reply) }
    })
}

#[derive(Default)]
struct Kept(Mutex<HashMap<String, serde_json::Value>>);

impl CallRecordStore for Kept {
    fn recorded(&self, _key: &str) -> Result<HashMap<String, serde_json::Value>, String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn record(&self, _key: &str, label: &str, result: &serde_json::Value) -> Result<(), String> {
        self.0.lock().unwrap().insert(label.to_string(), result.clone());
        Ok(())
    }
}

struct Ran {
    outcome: Result<String, String>,
    trace: String,
    kept: String,
}

fn told(outcome: Result<Value, InterpError>) -> Result<String, String> {
    outcome.map(|value| format!("{value:?}")).map_err(|error| error.to_string())
}

/// Runs the program, then replays its trace with no tool registered, which
/// must end the same way.
async fn ran(returns: &str, reply: serde_json::Value) -> Ran {
    let ir = ir_of(&program(returns));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("run.jsonl");
    let store = Arc::new(Kept::default());
    let outcome = {
        let runtime = answering(reply)
            .tracer(corvid_runtime::tracing::Tracer::open_path(&path, "r-secret"))
            .build()
            .with_held_record(Arc::new(HeldRecord::first_run(store.clone(), "k")));
        told(run_agent(&ir, "main", vec![], &runtime).await)
    };
    let replay = Runtime::builder().replay_from(&path).build();
    assert_eq!(told(run_agent(&ir, "main", vec![], &replay).await), outcome, "a replay of {returns} ends as the run did");
    let kept = format!("{:?}", store.0.lock().unwrap());
    Ran { outcome, trace: std::fs::read_to_string(&path).unwrap(), kept }
}

#[tokio::test]
async fn a_secret_in_a_reply_is_written_nowhere() {
    let login = json!({"name": "ana", "password": TEXT});
    let cases = [
        ("Option<Secret>", json!(TEXT)),
        ("Option<Secret>", json!([TEXT])),
        ("Option<Login>", login.clone()),
        ("Option<Login>", json!([login])),
        ("Option<Login>", json!(TEXT)),
        ("Option<Login>", json!({"name": 7, "password": TEXT})),
        ("Option<Login>", json!({"name": {"password": TEXT}})),
        ("Option<Login>", json!({(TEXT): "ana"})),
        ("Option<Secret>", json!(TEXT)),
        ("List<Login>", json!([login])),
        ("List<Login>", json!(login)),
        ("Map<String, Secret>", json!({"key": TEXT})),
        ("Map<String, Login>", json!({(TEXT): 5})),
        ("Checked", json!({"code": TEXT, "password": null})),
        ("Checked", json!({"code": "abc", "size": 5551234, "password": null})),
        ("Result<Secret, String>", json!({"tag": "ok", "ok": TEXT})),
        ("Result<Secret, String>", json!({"tag": TEXT})),
        ("Result<Login, String>", json!({"tag": "ok", "ok": login})),
        ("Entry", json!({"variant": "Open", "fields": [login]})),
        ("Entry", json!({"variant": TEXT})),
        ("Entry", json!({"tag": TEXT, "variant": "Closed"})),
        ("Conflict<Login>", json!({"variant": "Changed", "fields": [login]})),
        ("Conflict<Login>", json!(TEXT)),
        ("Option<Scored>", json!({"answer": {"value": null, "confidence": 0.5, (TEXT): true}})),
        ("List<Scored>", json!([{"answer": {"value": null, "confidence": 0.5, (TEXT): true}}])),
        ("Option<Scored>", json!({"answer": {"value": TEXT, "confidence": 0.5}})),
        ("Option<Scored>", json!({"answer": {"value": null, "confidence": TEXT}})),
        ("Map<String, Map<String, Login>>", json!({"name": {(TEXT): {"name": 7}}})),
    ];
    for (returns, reply) in cases {
        let ran = ran(returns, reply.clone()).await;
        let error = ran.outcome.expect_err("no JSON makes a secret");
        assert!(error.contains("unusable reply: tool `fetch`"), "{returns} {reply}: {error}");
        assert!(!error.contains(TEXT) && !error.contains("5551234"), "the failure of {returns} {reply} quotes it: {error}");
        assert!(!ran.trace.contains(TEXT), "the trace of {returns} {reply} holds it: {}", ran.trace);
        assert_eq!(ran.kept, "{}", "a failed call is not kept, for {returns} {reply}");
    }
}

/// The place is named as far as the program's own types name it. A map's
/// key and a field no type names are the tool's words, so it stops there.
#[tokio::test]
async fn the_failure_says_what_was_expected_and_where() {
    let not_shown = |returns: &str| format!("; what it sent is not shown, because `{returns}` can hold a `Secret`");
    for (returns, reply, problem) in [
        ("Entry", json!({"variant": TEXT}), "at `variant`: expected one of Closed, Open"),
        ("List<Login>", json!([{"name": "ana", "password": TEXT}]), "at `[0].password`: expected a type with a JSON form (`Secret` has none)"),
        ("Option<Scored>", json!({"answer": {"value": null, "confidence": 0.5, (TEXT): 1}}), "inside `answer`: expected an object with `value` and `confidence`"),
        ("Renamed", json!({"by-key": {(TEXT): "five"}, "password": null}), "inside `[\"by-key\"]`: expected Int"),
        ("Map<String, Login>", json!({(TEXT): {"name": 7}}), "expected String"),
    ] {
        let error = ran(returns, reply.clone()).await.outcome.unwrap_err();
        let wanted = format!("unusable reply: tool `fetch`: {problem}{}", not_shown(returns));
        assert!(error.ends_with(&wanted), "{returns} {reply}: {error}");
    }
}

/// The decoder passes over a field the type does not name, so such a reply
/// fits its type with the secret still in it.
#[tokio::test]
async fn a_field_the_type_does_not_name_is_not_written() {
    for (returns, reply) in [
        ("Account", json!({"name": "ana", "password": null, "passwrod": TEXT})),
        ("Account", json!({"name": "ana", "pass": {"old": TEXT}})),
        ("List<Account>", json!([{"name": "ana", "pass": TEXT}])),
        ("Result<Account, String>", json!({"tag": "ok", "ok": {"name": "ana", "pass": TEXT}})),
    ] {
        let ran = ran(returns, reply.clone()).await;
        assert!(ran.outcome.is_ok(), "{returns} {reply}: {:?}", ran.outcome);
        assert!(ran.trace.contains("\"ana\"") && ran.kept.contains("ana"), "what the type names is written: {}", ran.trace);
        assert!(!ran.trace.contains(TEXT), "the trace of {returns} {reply} holds it: {}", ran.trace);
        assert!(!ran.kept.contains(TEXT), "the record of {returns} {reply} holds it: {}", ran.kept);
    }
}

/// An answer with no secret in it works, and is written as it came.
#[tokio::test]
async fn an_answer_without_a_secret_is_written_and_replayed() {
    for (returns, reply) in [
        ("Option<Secret>", json!(null)),
        ("List<Secret>", json!([])),
        ("Result<Secret, String>", json!({"tag": "err", "err": "no such key"})),
        ("Entry", json!({"variant": "Closed"})),
        ("Conflict<Login>", json!({"variant": "Deleted"})),
    ] {
        let ran = ran(returns, reply.clone()).await;
        assert!(ran.outcome.is_ok(), "{returns} {reply}: {:?}", ran.outcome);
        assert_eq!(ran.kept.matches("call/tool/").count(), 1, "{}", ran.kept);
    }
}

/// A type that holds no secret keeps its reply as the tool sent it, so a
/// developer sees what did not fit.
#[tokio::test]
async fn a_reply_of_a_type_without_a_secret_is_written_as_it_came() {
    let ran = ran("Plain", json!({"name": "ana", "pages": "seven", "note": "sent too"})).await;
    let error = ran.outcome.expect_err("`pages` is not a number");
    assert!(error.contains("pages"), "{error}");
    assert!(ran.trace.contains("seven") && ran.trace.contains("sent too"), "{}", ran.trace);
}
