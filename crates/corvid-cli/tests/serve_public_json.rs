//! `corvid serve` honours the JSON contract it publishes.
//!
//! Each test starts a real server, reads its live `/openapi.json`, and
//! checks both directions against it: every body the schema accepts is
//! decoded, every reply validates against the response schema, and a
//! body the schema rejects receives a 400 naming the offending path.
//! The validator below covers the JSON Schema keywords Corvid emits.

mod serve_support;

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::Duration;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

struct ServedApp {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for ServedApp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve(source: &str) -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, source).unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(corvid_bin())
            .arg("serve")
            .arg(&src)
            .arg("--listen")
            .arg("127.0.0.1:0")
            .current_dir(dir.path()),
    );
    ServedApp { child, port, _dir: dir }
}

fn request(port: u16, method: &str, path: &str, body: Option<&str>) -> Option<(u16, Value)> {
    request_as(port, method, path, body, "application/json")
}

fn request_as(port: u16, method: &str, path: &str, body: Option<&str>, media: &str) -> Option<(u16, Value)> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
    let body = body.unwrap_or("");
    write!(
        stream,
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .ok()?;
    let mut raw = String::new();
    stream.read_to_string(&mut raw).ok()?;
    let status = raw.lines().next()?.split_whitespace().nth(1)?.parse().ok()?;
    let reply = raw.split("\r\n\r\n").nth(1).unwrap_or("");
    Some((status, serde_json::from_str(reply).unwrap_or(Value::String(reply.to_string()))))
}

fn post(app: &ServedApp, path: &str, body: &Value) -> (u16, Value) {
    request(app.port, "POST", path, Some(&body.to_string())).expect("request completes")
}

fn openapi(app: &ServedApp) -> Value {
    request(app.port, "GET", "/openapi.json", None).expect("openapi").1
}

/// The request and response schemas of `POST path`.
fn route_schemas(spec: &Value, path: &str) -> (Value, Value) {
    let op = &spec["paths"][path]["post"];
    (
        op["requestBody"]["content"]["application/json"]["schema"].clone(),
        op["responses"]["200"]["content"]["application/json"]["schema"].clone(),
    )
}

/// Validate `value` against the subset of JSON Schema 2020-12 that
/// Corvid's OpenAPI emitter produces. Returns the first violation.
fn validate(spec: &Value, schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    if let Some(reference) = schema["$ref"].as_str() {
        let name = reference.strip_prefix("#/components/schemas/").expect("local reference");
        let target = &spec["components"]["schemas"][name];
        assert!(!target.is_null(), "dangling schema reference {reference}");
        return validate(spec, target, value, at);
    }
    for keyword in ["oneOf", "anyOf"] {
        if let Some(options) = schema[keyword].as_array() {
            let passing = options.iter().filter(|s| validate(spec, s, value, at).is_ok()).count();
            let ok = if keyword == "oneOf" { passing == 1 } else { passing >= 1 };
            return if ok { Ok(()) } else { Err(format!("{at}: {passing} of the {keyword} options match {value}")) };
        }
    }
    if let Some(constant) = schema.get("const") {
        if constant != value {
            return Err(format!("{at}: expected {constant}, got {value}"));
        }
    }
    if let Some(allowed) = schema["enum"].as_array() {
        if !allowed.contains(value) {
            return Err(format!("{at}: expected one of {allowed:?}, got {value}"));
        }
    }
    if let Some(kind) = schema.get("type") {
        let kinds: Vec<&str> = match kind {
            Value::String(k) => vec![k.as_str()],
            Value::Array(ks) => ks.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let actual = match value {
            Value::Null => "null",
            Value::Bool(_) => "boolean",
            Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
            Value::Number(_) => "number",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Object(_) => "object",
        };
        let accepted = kinds.contains(&actual) || (actual == "integer" && kinds.contains(&"number"));
        if !accepted {
            return Err(format!("{at}: expected {kinds:?}, got {value}"));
        }
    }
    if let Value::Object(object) = value {
        let properties = schema["properties"].as_object();
        for required in schema["required"].as_array().into_iter().flatten() {
            let key = required.as_str().unwrap();
            if !object.contains_key(key) {
                return Err(format!("{at}: missing required `{key}`"));
            }
        }
        for (key, item) in object {
            match properties.and_then(|p| p.get(key)) {
                Some(property) => validate(spec, property, item, &format!("{at}.{key}"))?,
                None if schema["additionalProperties"] == json!(false) => {
                    return Err(format!("{at}: `{key}` is not allowed"))
                }
                None => {}
            }
        }
    }
    if let Value::Array(items) = value {
        if let Some(prefix) = schema["prefixItems"].as_array() {
            for (i, (s, item)) in prefix.iter().zip(items).enumerate() {
                validate(spec, s, item, &format!("{at}[{i}]"))?;
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (i, item) in items.iter().enumerate() {
                validate(spec, item_schema, item, &format!("{at}[{i}]"))?;
            }
        }
        if let Some(min) = schema["minItems"].as_u64() {
            if (items.len() as u64) < min {
                return Err(format!("{at}: fewer than {min} items"));
            }
        }
        if let Some(max) = schema["maxItems"].as_u64() {
            if items.len() as u64 > max {
                return Err(format!("{at}: more than {max} items"));
            }
        }
    }
    Ok(())
}

const NOTES: &str = r#"type Note:
    title: String
    tag: Option<String>
    rating: Option<Int>

type Line:
    sku: String
    quantity: Int where between(1, 99)

type Order:
    id: Int
    lines: List<Line>
    note: Option<Note>

choice Outcome:
    Saved(shelf: Int)
    Changed(shelf: Int, title: String)

type Receipt:
    order: Order
    outcome: Result<Outcome, String>

traces: none

server notes:
    route POST "/notes" body Note -> json Note:
        return body

    route POST "/orders" body Order -> json Receipt:
        return Receipt(body, Ok(Changed(body.id, "Dune")))
"#;

#[test]
fn bodies_the_contract_accepts_are_decoded_and_replies_match_the_contract() {
    let app = serve(NOTES);
    let spec = openapi(&app);
    let (note_in, note_out) = route_schemas(&spec, "/notes");
    for body in [
        json!({"title": "a", "tag": "x", "rating": 4}),
        json!({"title": "a", "tag": null, "rating": null}),
        json!({"title": "a"}),
    ] {
        validate(&spec, &note_in, &body, "request").unwrap_or_else(|e| panic!("fixture invalid: {e}"));
        let (status, reply) = post(&app, "/notes", &body);
        assert_eq!(status, 200, "{body} -> {reply}");
        validate(&spec, &note_out, &reply, "reply").unwrap_or_else(|e| panic!("{body} -> {reply}: {e}"));
        assert_eq!(reply["title"], "a");
        assert_eq!(reply["tag"], body.get("tag").cloned().unwrap_or(Value::Null));
    }

    let (order_in, order_out) = route_schemas(&spec, "/orders");
    let order = json!({"id": 7, "lines": [{"sku": "b1", "quantity": 2}], "note": {"title": "gift"}});
    validate(&spec, &order_in, &order, "request").unwrap();
    let (status, reply) = post(&app, "/orders", &order);
    assert_eq!(status, 200, "{reply}");
    validate(&spec, &order_out, &reply, "reply").unwrap_or_else(|e| panic!("{reply}: {e}"));
    assert_eq!(reply["order"]["note"], json!({"title": "gift", "tag": null, "rating": null}));
    assert_eq!(
        reply["outcome"],
        json!({"tag": "ok", "ok": {"tag": "variant", "type": "Outcome", "variant": "Changed", "fields": [7, "Dune"]}})
    );
}

#[test]
fn input_refusals_match_the_advertised_response() {
    let app = serve(r#"calc is_ok(word: String) -> Bool:
    return word == "ok"

type Tagged:
    tag: String where is_ok
    count: Int

type Search:
    term: String
    limit: Int

action tag_it(new: Tagged) -> String requires anyone:
    return new.tag

action rename(card: Int, title: String) -> String requires anyone:
    return title

traces: none

server search:
    route POST "/tagged" body Tagged -> json Tagged:
        return body

    route POST "/body" body Search -> json Search:
        return body

    route POST "/apply" form Search -> html:
        return body.term

    route GET "/find" query Search -> json Search:
        return query
"#);
    let spec = openapi(&app);
    let form = "application/x-www-form-urlencoded";
    for (method, path, media, body) in [
        ("POST", "/body", "application/json", "{}"),
        ("POST", "/apply", form, "limit=x"),
        ("GET", "/find?limit=x", form, ""),
        ("POST", "/actions/rename", "application/json", "{}"),
        ("POST", "/actions/rename", form, "card=x"),
        // A parameter of the wrong type, and a rule of the program's own
        // first: the keys beside the list are described for each kind.
        ("POST", "/actions/rename", "application/json", r#"{"card":"x"}"#),
        ("POST", "/tagged", "application/json", r#"{"tag":"no"}"#),
        ("POST", "/actions/tag_it", "application/json", r#"{"tag":"no"}"#),
    ] {
        let route = path.split('?').next().unwrap();
        let op = &spec["paths"][route][method.to_lowercase()];
        let schema = &op["responses"]["400"]["content"]["application/json"]["schema"];
        assert!(schema.is_object(), "{method} {route} lacks a validation response");
        let (status, mut reply) = request_as(app.port, method, path, Some(body), media).unwrap();
        assert_eq!(status, 400, "{path}: {reply}");
        assert_eq!(reply["refused"].as_array().unwrap().len(), 2, "{path}: {reply}");
        validate(&spec, schema, &reply, path).unwrap_or_else(|e| panic!("{path}: {reply}: {e}"));
        for key in ["path", "rule", "message"] {
            assert_eq!(reply[key], reply["refused"][0][key], "{path}: `{key}` beside the list is the first entry's: {reply}");
        }
        reply["refused"][0]["message"] = json!(false);
        assert!(validate(&spec, schema, &reply, path).is_err(), "{path}");
    }
}

#[test]
fn bodies_the_contract_rejects_get_a_located_400() {
    let app = serve(NOTES);
    let spec = openapi(&app);
    let (note_in, _) = route_schemas(&spec, "/notes");
    let (order_in, _) = route_schemas(&spec, "/orders");
    let cases = [
        ("/notes", &note_in, json!({"title": "a", "extra": 1}), "extra"),
        ("/notes", &note_in, json!({"title": "a", "tag": {"tag": "some", "value": "x"}}), "tag"),
        ("/notes", &note_in, json!({"tag": "x"}), "title"),
        ("/notes", &note_in, json!({"title": "a", "rating": 4.5}), "rating"),
        ("/orders", &order_in, json!({"id": 7, "lines": [{"sku": "b1", "quantity": "2"}]}), "lines[0].quantity"),
        ("/orders", &order_in, json!({"id": 7, "lines": [], "note": {"title": 3}}), "note.title"),
    ];
    for (path, schema, body, located) in cases {
        assert!(validate(&spec, schema, &body, "request").is_err(), "the contract should reject {body}");
        let (status, reply) = post(&app, path, &body);
        assert_eq!(status, 400, "{body} -> {reply}");
        assert_eq!(reply["error"], "invalid_body", "{reply}");
        assert_eq!(reply["path"], located, "{body} -> {reply}");
        assert!(reply["detail"].as_str().unwrap().contains(located), "{reply}");
    }
}

#[test]
fn a_refinement_violation_is_located_at_its_field() {
    let app = serve(NOTES);
    let body = json!({"id": 7, "lines": [{"sku": "b1", "quantity": 100}]});
    let (status, reply) = post(&app, "/orders", &body);
    assert_eq!(status, 400, "{reply}");
    assert_eq!(reply["path"], "lines[0].quantity");
    assert_eq!(reply["expected"], "a number between 1 and 99");
    assert_eq!(reply["found"], "100");
}

#[test]
fn a_single_file_service_publishes_schemas_for_its_private_route_types() {
    let app = serve(NOTES);
    let spec = openapi(&app);
    for name in ["Note", "Order", "Line", "Receipt", "Outcome"] {
        assert!(spec["components"]["schemas"][name].is_object(), "missing schema {name}: {spec}");
    }
    assert_eq!(spec["components"]["schemas"]["Note"]["properties"]["tag"]["type"], json!(["string", "null"]));
}

const TRIPS: &str = r#"choice Season:
    Spring
    Summer

choice Leg:
    Rest
    Ride(far: Int)

type Trip:
    season: Season
    leg: Leg

type Find:
    season: Season

action book(trip: Trip) -> Trip requires anyone:
    return trip

action turn(season: Season, days: Int) -> Season requires anyone:
    return season

traces: none

server trips:
    route POST "/trips" body Trip -> json Trip:
        return body

    route GET "/find" query Find -> json Season:
        return query.season

    route GET "/seasons/{season: Season}" -> json Season:
        return path.season
"#;

/// A choice whose options carry no data is sent by its option's name or
/// as the object, and the published schema of a request says both, the
/// name first. An answer is the object with its four keys, and the
/// schema of an answer says that alone. A choice with an option that
/// carries data has the one form, the object, both ways. Every body the
/// request's schema allows is taken, and every body it forbids is
/// refused.
#[test]
fn a_choice_is_sent_as_the_schema_says_and_answered_as_the_schema_says() {
    let app = serve(TRIPS);
    let spec = openapi(&app);
    let summer = json!({"tag": "variant", "type": "Season", "variant": "Summer", "fields": []});
    let whens = [json!("Summer"), json!({"variant": "Summer"}), json!({"variant": "Summer", "fields": []}), summer.clone()];
    let legs = [
        (json!({"variant": "Rest"}), json!({"tag": "variant", "type": "Leg", "variant": "Rest", "fields": []})),
        (json!({"variant": "Ride", "fields": [3]}), json!({"tag": "variant", "type": "Leg", "variant": "Ride", "fields": [3]})),
        (json!({"tag": "variant", "type": "Leg", "variant": "Ride", "fields": [3]}), json!({"tag": "variant", "type": "Leg", "variant": "Ride", "fields": [3]})),
    ];
    let refused = [
        (json!("Winter"), legs[0].0.clone()),
        (json!("summer"), legs[0].0.clone()),
        (json!({"variant": "Winter"}), legs[0].0.clone()),
        (json!({"variant": "Summer", "fields": [1]}), legs[0].0.clone()),
        (json!({"variant": "Summer", "type": "Leg"}), legs[0].0.clone()),
        (json!(["Summer"]), legs[0].0.clone()),
        // A choice with data is never its name alone.
        (json!("Summer"), json!("Rest")),
        (json!("Summer"), json!({"variant": "Ride"})),
        (json!("Summer"), json!({"variant": "Ride", "fields": ["far"]})),
        (json!("Summer"), json!({"variant": "Rest", "fields": [1]})),
    ];
    for path in ["/trips", "/actions/book"] {
        let (sent, answered) = route_schemas(&spec, path);
        assert_ne!(sent, answered, "{path}: a request may send what an answer never writes");
        // The name is the first form a reader of the schema meets.
        let season = &spec["components"]["schemas"]["Season.request"];
        assert_eq!(season["oneOf"][0], json!({"type": "string", "enum": ["Spring", "Summer"]}), "{season}");
        for when in &whens {
            for (leg, leg_answered) in &legs {
                let body = json!({"season": when, "leg": leg});
                validate(&spec, &sent, &body, "request").unwrap_or_else(|e| panic!("{path}: the schema forbids {body}: {e}"));
                let (status, reply) = post(&app, path, &body);
                assert_eq!(status, 200, "{path}: {body} -> {reply}");
                assert_eq!(reply, json!({"season": summer, "leg": leg_answered}), "{path}: {body}");
                validate(&spec, &answered, &reply, "reply").unwrap_or_else(|e| panic!("{path}: {reply}: {e}"));
                // What was answered can be sent back.
                validate(&spec, &sent, &reply, "request").unwrap_or_else(|e| panic!("{path}: {reply} sent back: {e}"));
            }
        }
        // An answer is never the name alone, and its schema says so.
        assert!(validate(&spec, &answered, &json!({"season": "Summer", "leg": legs[0].1}), "reply").is_err(), "{answered}");
        for (when, leg) in &refused {
            let body = json!({"season": when, "leg": leg});
            assert!(validate(&spec, &sent, &body, "request").is_err(), "{path}: the schema should forbid {body}");
            let (status, reply) = post(&app, path, &body);
            assert_eq!(status, 400, "{path}: {body} -> {reply}");
        }
    }

    // An action's parameters, as JSON and as a form, which sends the name.
    let turn = &spec["paths"]["/actions/turn"]["post"];
    let (turn_sent, turn_answered) = route_schemas(&spec, "/actions/turn");
    assert_eq!(turn["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"], turn_sent);
    for season in &whens {
        let body = json!({"season": season, "days": 2});
        validate(&spec, &turn_sent, &body, "request").unwrap_or_else(|e| panic!("{body}: {e}"));
        let (status, reply) = post(&app, "/actions/turn", &body);
        assert_eq!((status, &reply), (200, &summer), "{body}");
        validate(&spec, &turn_answered, &reply, "reply").unwrap();
    }
    validate(&spec, &turn_sent, &json!({"season": "Summer", "days": 2}), "form").unwrap();
    let form = "application/x-www-form-urlencoded";
    assert_eq!(request_as(app.port, "POST", "/actions/turn", Some("season=Summer&days=2"), form).unwrap(), (200, summer.clone()));
    assert_eq!(request_as(app.port, "POST", "/actions/turn", Some("season=Winter&days=2"), form).unwrap().0, 400);

    // A query's field and a path's segment are text: the name.
    let find = &spec["paths"]["/find"]["get"];
    validate(&spec, &find["parameters"][0]["schema"], &json!({"season": "Summer"}), "query").unwrap_or_else(|e| panic!("{find}: {e}"));
    assert_eq!(request(app.port, "GET", "/find?season=Summer", None).unwrap(), (200, summer.clone()));
    assert_eq!(request(app.port, "GET", "/find?season=Winter", None).unwrap().0, 400);
    let by_path = &spec["paths"]["/seasons/{season}"]["get"];
    validate(&spec, &by_path["parameters"][0]["schema"], &json!("Summer"), "path").unwrap_or_else(|e| panic!("{by_path}: {e}"));
    assert!(validate(&spec, &by_path["parameters"][0]["schema"], &json!("Winter"), "path").is_err());
    let (status, reply) = request(app.port, "GET", "/seasons/Summer", None).unwrap();
    assert_eq!((status, &reply), (200, &summer));
    validate(&spec, &by_path["responses"]["200"]["content"]["application/json"]["schema"], &reply, "reply").unwrap();
    assert_eq!(request(app.port, "GET", "/seasons/Winter", None).unwrap().0, 400);
}
