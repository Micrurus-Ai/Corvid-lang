//! A built program reads its database's rows (`db_query_rows`) and untyped
//! JSON (`json_parse`, `json_get_*`) by the interpreter's own code, and
//! gives the same answers. A build used to refuse both, because a
//! `JsonValue` had no native form (readiness 382).
//! (`docs/proposals/a-built-program-reads-untyped-json.md`)

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = r#"import "std:db" use db_open, db_execute, db_query_rows, db_param_int, db_param_text, db_param_float, db_param_bool
import "std:json" use json_parse, json_get_int, json_get_float, json_get_string, json_get_bool, json_get_object, json_get_array

type Kept:
    label: String
    value: JsonValue

agent int_of(value: JsonValue, field: String) -> String:
    return match json_get_int(value, field):
        Ok(n) -> n.to_string()
        Err(why) -> "err: " + why

agent text_of(value: JsonValue, field: String) -> String:
    return match json_get_string(value, field):
        Ok(s) -> s
        Err(why) -> "err: " + why

agent float_of(value: JsonValue, field: String) -> String:
    return match json_get_float(value, field):
        Ok(f) -> f.to_string()
        Err(why) -> "err: " + why

agent bool_of(value: JsonValue, field: String) -> String:
    return match json_get_bool(value, field):
        Ok(b) -> b.to_string()
        Err(why) -> "err: " + why

agent parsed(text: String) -> JsonValue:
    return match json_parse(text):
        Ok(value) -> value
        Err(why) -> parsed("{\"error\": \"" + why + "\"}")

agent listed(rows: List<JsonValue>) -> String:
    text = ""
    for row in rows:
        text = text + " | " + int_of(row, "id") + " " + text_of(row, "customer") + " " + float_of(row, "total") + " " + int_of(row, "paid")
    return text

agent rows_read() -> String:
    return match db_open(":memory:"):
        Ok(handle) -> rows_of(handle)
        Err(why) -> "refused: " + why

agent rows_of(handle: DbHandle) -> String:
    made = match db_execute(handle, "create table orders (id integer, customer text, total real, paid integer)", []):
        Ok(done) -> "made"
        Err(why) -> "refused: " + why
    for id in [1, 2]:
        db_execute(handle, "insert into orders (id, customer, total, paid) values (?1, ?2, ?3, ?4)", [db_param_int(id), db_param_text("c" + id.to_string()), db_param_float(2.5 * id), db_param_bool(id == 2)])
    text = match db_query_rows(handle, "select id, customer, total, paid from orders order by id", []):
        Ok(rows) -> made + listed(rows)
        Err(why) -> made + " | refused: " + why
    bad = match db_query_rows(handle, "select nonsense from", []):
        Ok(rows) -> "no error"
        Err(why) -> "refused"
    return text + " | " + bad

agent main() -> String:
    doc = parsed("{\"name\": \"ada\", \"age\": 36, \"ratio\": 0.5, \"admin\": true, \"team\": {\"name\": \"core\"}, \"tags\": [{\"t\": \"a\"}, {\"t\": \"b\"}]}")
    lines = [
        rows_read(),
        text_of(doc, "name") + " " + int_of(doc, "age") + " " + float_of(doc, "ratio") + " " + bool_of(doc, "admin"),
        int_of(doc, "missing"),
        int_of(doc, "name"),
        bool_of(doc, "age"),
    ]
    team = match json_get_object(doc, "team"):
        Ok(t) -> text_of(t, "name")
        Err(why) -> "err: " + why
    tags = match json_get_array(doc, "tags"):
        Ok(items) -> items.length().to_string() + " " + text_of(items[0], "t") + text_of(items[1], "t")
        Err(why) -> "err: " + why
    bad = match json_parse("{not json"):
        Ok(v) -> "parsed"
        Err(why) -> "err: " + why
    same = parsed("{\"a\": 1, \"b\": [2, 3]}") == parsed("{\"b\": [2, 3], \"a\": 1}")
    other = parsed("{\"a\": 1}") != parsed("{\"a\": 2}")
    kept = [Kept("first", doc), Kept("second", parsed("{\"name\": \"bo\"}"))]
    names = ""
    for k in kept:
        names = names + k.label + "=" + text_of(k.value, "name") + " "
    lines = lines + [team, tags, bad, same.to_string() + " " + other.to_string(), names]
    text = ""
    for line in lines:
        text = text + line + "\n"
    return text
"#;

fn run(dir: &Path, target: &str, trace: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .env("CORVID_TRACE_PATH", trace)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Each event a trace holds, as its kind and the tool it names, sorted.
fn events(trace: &Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(trace).unwrap_or_else(|err| panic!("{}: {err}", trace.display()));
    let mut events: Vec<(String, String)> = text
        .lines()
        .map(|line| {
            let event: serde_json::Value = serde_json::from_str(line).unwrap();
            let field = |name: &str| event.get(name).and_then(|v| v.as_str()).unwrap_or_default().to_string();
            (field("kind"), field("tool"))
        })
        .collect();
    events.sort();
    events
}

/// The interpreter's trace, which `corvid run` keeps under `target/trace`.
fn interpreter_trace(dir: &Path) -> std::path::PathBuf {
    let traces = dir.join("target").join("trace");
    let mut found: Vec<_> = std::fs::read_dir(&traces).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(found.len(), 1, "one interpreter trace in {}", traces.display());
    found.remove(0)
}

#[test]
fn untyped_json_and_database_rows_read_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let native_trace = dir.path().join("native.jsonl");
    let interpreted = run(dir.path(), "interp", &native_trace);
    assert!(interpreted.status.success(), "{}", String::from_utf8_lossy(&interpreted.stderr));
    let answer = String::from_utf8_lossy(&interpreted.stdout).to_string();
    assert!(answer.contains("made | 1 c1 2.5 0 | 2 c2 5.0 1 | refused"), "{answer}");
    assert!(answer.contains("ada 36 0.5 true"), "{answer}");
    assert!(answer.contains("true true"), "two values with their keys in another order are equal: {answer}");
    let interpreted_events = events(&interpreter_trace(dir.path()));
    let built = run(dir.path(), "native", &native_trace);
    assert!(built.status.success(), "a built program reads untyped JSON: {}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(String::from_utf8_lossy(&built.stdout), answer, "a built program answers what the interpreter answers");
    // std:json's reads are pure, so neither engine records them, and both
    // record the same std:db calls.
    let built_events = events(&native_trace);
    assert_eq!(built_events, interpreted_events, "both engines record the same events");
    assert!(built_events.iter().any(|(_, tool)| tool == "db_query_rows"), "{built_events:?}");
    assert!(!built_events.iter().any(|(_, tool)| tool.starts_with("json_")), "{built_events:?}");
}
