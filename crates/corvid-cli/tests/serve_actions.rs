//! B10-2 — `corvid serve` answers `POST /actions/<name>` for every
//! `action`. Each test starts a real server. The order is checked from
//! the outside: who may call comes before the input is read, and the
//! body never runs for a refused caller or a refused input.

mod serve_support;

use serde_json::{json, Value};
use serve_support::{seed_actor_with as seed_actor, CSRF_SECRET};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;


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

/// Serve `source`, after `seed` has prepared the durable state directory.
fn serve(source: &str, seed: impl FnOnce(&Path)) -> ServedApp {
    serve_with_model(source, &json!({}), seed)
}

/// [`serve`], with the test stand-in as the model: `replies` is each
/// prompt's answer by name.
fn serve_with_model(source: &str, replies: &Value, seed: impl FnOnce(&Path)) -> ServedApp {
    serve_with_slow_model(source, replies, &json!({}), seed)
}

/// [`serve_with_model`], where `latency_ms` is how long the stand-in
/// takes to answer each prompt by name, to keep a request busy.
fn serve_with_slow_model(source: &str, replies: &Value, latency_ms: &Value, seed: impl FnOnce(&Path)) -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    seed(&data);
    std::fs::write(&src, source).unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve").arg("--for-tests")
            .arg(&src)
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_PUBLIC_URL", "http://localhost")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_MODEL", "mock-1")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_REPLIES", replies.to_string())
            .env("CORVID_TEST_MOCK_LLM_LATENCY_MS", latency_ms.to_string())
            .current_dir(dir.path()),
    );
    ServedApp { child, port, _dir: dir }
}


fn post_json(app: &ServedApp, path: &str, body: &Value, headers: &[(String, String)]) -> (u16, Value) {
    request(app.port, "POST", path, "application/json", &body.to_string(), headers).expect("request completes")
}

fn post_form(app: &ServedApp, path: &str, body: &str) -> (u16, Value) {
    request(app.port, "POST", path, "application/x-www-form-urlencoded", body, &[]).expect("request completes")
}

const BOARD: &str = r#"type Column:
    | Todo
    | Done

type MoveCard:
    card: Int
    to: Column
    position: Int where between(0, 500)

type Moved:
    card: Int
    position: Int

action move_card(move: MoveCard) -> Moved requires anyone:
    return Moved(move.card, move.position)

action rename(card: Int, title: String) -> String requires anyone:
    return title + " #" + card.to_string()

action ping() -> String requires anyone:
    return "pong"

action label(card: Int, labels: List<String>, note: Option<String>) -> String requires anyone:
    shown = match note:
        Some(text) -> text
        None -> "no note"
    return card.to_string() + ": " + labels.join(", ") + " (" + shown + ")"

action nudge(card: Int, move: MoveCard) -> Int requires anyone:
    return card + move.position
"#;

#[test]
fn an_action_without_a_server_block_is_served_and_reads_json_and_forms() {
    let app = serve(BOARD, |_| {});

    let (status, reply) = post_json(&app, "/actions/move_card", &json!({"card": 3, "to": {"tag": "variant", "type": "Column", "variant": "Done", "fields": []}, "position": 7}), &[]);
    assert_eq!((status, &reply), (200, &json!({"card": 3, "position": 7})), "one record is the whole input");

    let (status, reply) = post_form(&app, "/actions/move_card", "card=4&to=Todo&position=9");
    assert_eq!((status, &reply), (200, &json!({"card": 4, "position": 9})), "a form posts the record's fields");

    let (status, reply) = post_json(&app, "/actions/rename", &json!({"card": 3, "title": "Ship"}), &[]);
    assert_eq!((status, &reply), (200, &json!("Ship #3")), "several parameters are one field each");

    let (status, reply) = post_json(&app, "/actions/ping", &json!({}), &[]);
    assert_eq!((status, &reply), (200, &json!("pong")));
}

/// A form a person posted to an action and the server refused comes back
/// to them (docs/proposals/a-refused-form-comes-back.md, slice 2): the
/// action's form again holding what they typed, every refused field
/// marked and tied to the sentence under it, focus on the first, and a
/// list at the top that links to each. A program sending the same form
/// is answered the refusal's JSON, as before.
#[test]
fn a_refused_form_comes_back_holding_what_was_typed() {
    let app = serve(BOARD, |_| {});
    let browser = vec![("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/board".to_string())];
    let page = raw_request(app.port, "/actions/move_card", "card=four&to=Done&position=900", &browser);
    assert!(page.starts_with("HTTP/1.1 400"), "the status stays 400: {page}");
    assert!(page.contains("<h1>Move card: two things to fix</h1>"), "{page}");
    // The form again, posting where it did, holding what was typed.
    assert!(page.contains("<form method=\"POST\" action=\"/actions/move_card\""), "{page}");
    assert!(page.contains("name=\"card\" value=\"four\""), "{page}");
    assert!(page.contains("<option selected>Done</option>"), "an accepted choice stays chosen: {page}");
    assert!(page.contains("name=\"position\" value=\"900\""), "{page}");
    // Each refused field is marked and tied to its sentence; the first is
    // where focus starts. A field that was accepted is not marked.
    assert!(page.contains(r#"id="corvid-field-card" aria-invalid="true" aria-describedby="corvid-refused-card" autofocus data-corvid-unreadable="Write a whole number." name="card""#), "{page}");
    assert!(page.contains(r#"id="corvid-field-position" aria-invalid="true" aria-describedby="corvid-refused-position" data-corvid-refused="Write a number between 0 and 500." data-corvid-unreadable="Write a whole number." name="position""#), "{page}");
    assert!(page.contains(r#"<p id="corvid-refused-card" class="corvid-refused">"#) && page.contains(r#"<p id="corvid-refused-position" class="corvid-refused">"#), "{page}");
    assert!(!page.contains("corvid-field-to"), "{page}");
    // The list at the top names each refused field and links to it.
    assert!(page.contains("<a href=\"#corvid-field-card\">Card: ") && page.contains("<a href=\"#corvid-field-position\">Position: "), "{page}");
    // Nothing only a program reads: no code marks, no rule's name.
    for hidden in ["`", "between(0, 500)", "form param"] {
        assert!(!page.contains(hidden), "a person is shown `{hidden}`: {page}");
    }
    assert!(page.contains("<a href=\"/board\">Back</a>"), "{page}");
    // The form drawn again says the page it came from, so that corrected
    // and accepted it returns there. It returned to its own address,
    // `/actions/move_card`, which answers `405`.
    assert!(page.contains("<input type=\"hidden\" name=\"corvid_back\" value=\"/board\">"), "{page}");
    let from_the_form_drawn_again = vec![("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/actions/move_card".to_string())];
    let corrected = raw_request(app.port, "/actions/move_card", "corvid_back=%2Fboard&card=4&to=Done&position=9", &from_the_form_drawn_again);
    assert!(corrected.starts_with("HTTP/1.1 303"), "{corrected}");
    assert!(corrected.to_ascii_lowercase().contains("location: /board#corvid-done\r\n"), "{corrected}");
    // Refused again, it still says the first page.
    let again = raw_request(app.port, "/actions/move_card", "corvid_back=%2Fboard&card=four&to=Done&position=9", &from_the_form_drawn_again);
    assert!(again.starts_with("HTTP/1.1 400") && again.contains("name=\"corvid_back\" value=\"/board\"") && again.contains("<a href=\"/board\">Back</a>"), "{again}");

    // A program sending the same form is answered the JSON, every field.
    let (status, reply) = post_form(&app, "/actions/move_card", "card=four&to=Done&position=900");
    assert_eq!((status, reply["error"].as_str(), reply["refused"].as_array().map(Vec::len)), (400, Some("invalid_form"), Some(2)), "{reply}");
}

const LENDING: &str = r#"action lend(days: Int) -> Result<String, String> requires anyone:
    if days > 30:
        return Err("a loan is 30 days at most")
    return Ok("lent for " + days.to_string() + " days")
"#;

/// An action that returns `Err` ran, and refused: the status says so, and
/// the body is the value it returned, as it was when the status was 200.
/// An AI tester's program had to read the body to learn a call failed.
#[test]
fn an_action_that_returns_an_error_says_so_in_its_status() {
    let app = serve(LENDING, |_| {});

    let (status, lent) = post_json(&app, "/actions/lend", &json!({"days": 7}), &[]);
    assert_eq!(status, 200, "{lent}");
    assert_eq!(lent["ok"], json!("lent for 7 days"), "{lent}");

    let (status, refused) = post_json(&app, "/actions/lend", &json!({"days": 90}), &[]);
    assert_eq!(status, 422, "the action's own rule refused a well formed request: {refused}");
    assert_eq!(refused["err"], json!("a loan is 30 days at most"), "the body is the value returned: {refused}");

    // A body that does not fit the input is still a 400: that is a
    // different refusal, before the action runs.
    let (status, unread) = post_json(&app, "/actions/lend", &json!({"days": "many"}), &[]);
    assert_eq!(status, 400, "{unread}");
}

#[test]
fn an_input_the_types_refuse_is_a_400_naming_the_field() {
    let app = serve(BOARD, |_| {});

    let (status, reply) = post_form(&app, "/actions/move_card", "card=4&to=Todo&position=900");
    assert_eq!(status, 400, "{reply}");
    assert!(reply["detail"].as_str().unwrap().contains("position"), "the refinement names its field: {reply}");

    let (status, reply) = post_json(&app, "/actions/rename", &json!({"card": "three", "title": "Ship"}), &[]);
    assert_eq!((status, reply["parameter"].as_str()), (400, Some("card")), "{reply}");

    // A parameter left out is told it is required, as a record's field
    // left out is: it is not read as `null` and called the wrong type.
    let (status, reply) = post_json(&app, "/actions/rename", &json!({"card": 3}), &[]);
    assert_eq!((status, reply["parameter"].as_str()), (400, Some("title")), "{reply}");
    let entry = &reply["refused"][0];
    assert_eq!((entry["path"].as_str(), entry["message"].as_str(), entry["found"].as_str(), entry["missing"].as_bool()), (Some("title"), Some("Fill this in."), Some("nothing"), Some(true)), "{reply}");
    assert!(!reply["detail"].as_str().unwrap().contains("null"), "{reply}");

    let (status, reply) = post_json(&app, "/actions/rename", &json!({"card": 3, "title": "Ship", "owner": "x"}), &[]);
    assert_eq!(status, 400, "an undeclared field is refused: {reply}");

    let (status, reply) = post_form(&app, "/actions/rename", "card=three&title=Ship");
    assert_eq!(status, 400, "a form field that does not read as its type: {reply}");
    assert!(reply["detail"].as_str().unwrap().contains("card"), "{reply}");

    let (status, reply) = post_form(&app, "/actions/nudge", "card=1&move=x");
    assert_eq!(status, 415, "a record parameter beside others cannot come from one form field: {reply}");
}

/// Actions whose own parameters carry a rule, and one that takes a record
/// whose fields carry the same rules under the same names.
const RULED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

type Tip:
    copies: Int where between(1, 9)
    title: String where len_between(2, 8)
    tag: String where not_blank
    amount: Decimal where between(0.50, 20.00)

action tip_record(tip: Tip) -> String requires anyone:
    return tip.title

action tip(copies: Int where between(1, 9), note: String) -> String requires anyone:
    return note + " x" + copies.to_string()

action name_it(title: String where len_between(2, 8), tag: String where not_blank) -> String requires anyone:
    return title + "/" + tag

action charge(amount: Decimal where between(0.50, 20.00), note: String) -> String requires anyone:
    return note + " " + amount.to_string()

action archive(card: Int where between(1, 9)) -> Int requires anyone:
    return card

action pick(tags: List<String> where len_between(1, 2), note: String) -> String requires anyone:
    return tags.join(", ")

action offer(copies: Int where between(1, 9), note: String) -> String requires permission("board.edit"):
    assistants: allow "Offer copies."
    return note + " x" + copies.to_string()
"#;

/// A rule written on an action's own parameter refuses a value that breaks
/// it as a record's field refuses it: `400`, naming the parameter, with the
/// entry the field gets (readiness 236). Before, the parameter was read
/// without its rule and the check where the call starts stopped it, which
/// the caller was told as `500 handler_failed`.
#[test]
fn a_ruled_parameter_refuses_json_with_the_entry_a_records_field_gets() {
    let app = serve(RULED, |_| {});
    let call = |action: &str, body: Value| post_json(&app, &format!("/actions/{action}"), &body, &[]);

    // What a record's fields answer for the same values under the same names.
    let (status, record) = call("tip_record", json!({"copies": 30, "title": "x", "tag": "  ", "amount": "20.01"}));
    assert_eq!(status, 400, "{record}");
    let of_record = |path: &str| record["refused"].as_array().unwrap().iter().find(|entry| entry["path"] == path).unwrap_or_else(|| panic!("no `{path}` in {record}")).clone();

    // A value inside the rule runs the action.
    let (status, reply) = call("tip", json!({"copies": 9, "note": "x"}));
    assert_eq!((status, &reply), (200, &json!("x x9")), "{reply}");

    let (status, reply) = call("tip", json!({"copies": 30, "note": "x"}));
    assert_eq!(status, 400, "{reply}");
    assert_eq!(
        reply,
        json!({
            "error": "invalid_input",
            "detail": "`copies`: Write a number between 1 and 9.",
            "parameter": "copies",
            "path": "copies",
            "rule": "between(1, 9)",
            "message": "Write a number between 1 and 9.",
            "expected": "a number between 1 and 9",
            "found": "30",
            "refused": [{"path": "copies", "in": "body", "label": "Copies", "rule": "between(1, 9)", "message": "Write a number between 1 and 9.", "found": "30", "value": 30, "missing": false}],
        })
    );
    assert_eq!(reply["refused"][0], of_record("copies"), "{reply}");

    // Every refused parameter is named at once, each by its own rule.
    let (status, reply) = call("name_it", json!({"title": "x", "tag": "  "}));
    assert_eq!((status, reply["error"].as_str(), reply["parameter"].as_str()), (400, Some("invalid_input"), Some("title")), "{reply}");
    assert_eq!(reply["refused"], json!([of_record("title"), of_record("tag")]), "{reply}");
    assert_eq!((reply["refused"][0]["rule"].as_str(), reply["refused"][1]["rule"].as_str()), (Some("len_between(2, 8)"), Some("not_blank")), "{reply}");
    let (status, reply) = call("name_it", json!({"title": "xy", "tag": "a"}));
    assert_eq!((status, &reply), (200, &json!("xy/a")), "{reply}");

    // A `Decimal` is compared by its digits, each bound as it was written.
    for inside in ["0.50", "20.00"] {
        let (status, reply) = call("charge", json!({"amount": inside, "note": "x"}));
        assert_eq!((status, &reply), (200, &json!(format!("x {inside}"))), "{reply}");
    }
    for outside in ["0.49", "20.01"] {
        let (status, reply) = call("charge", json!({"amount": outside, "note": "x"}));
        assert_eq!((status, reply["parameter"].as_str(), reply["expected"].as_str()), (400, Some("amount"), Some("a number between 0.50 and 20.00")), "{reply}");
        assert_eq!(
            reply["refused"],
            json!([{"path": "amount", "in": "body", "label": "Amount", "rule": "between(0.50, 20.00)", "message": "Write a number between 0.50 and 20.00.", "found": format!("\"{outside}\""), "value": outside, "missing": false}]),
            "{reply}"
        );
    }
    assert_eq!(call("charge", json!({"amount": "20.01", "note": "x"})).1["refused"][0], of_record("amount"));

    // An action's one parameter of a plain type is read as one of several.
    let (status, reply) = call("archive", json!({"card": 0}));
    assert_eq!((status, reply["error"].as_str(), reply["parameter"].as_str()), (400, Some("invalid_input"), Some("card")), "{reply}");
    assert_eq!(
        reply["refused"],
        json!([{"path": "card", "in": "body", "label": "Card", "rule": "between(1, 9)", "message": "Write a number between 1 and 9.", "found": "0", "value": 0, "missing": false}]),
        "{reply}"
    );
    let (status, reply) = call("archive", json!({"card": 1}));
    assert_eq!((status, &reply), (200, &json!(1)), "{reply}");

    // A list is measured, and found by its length.
    let (status, reply) = call("pick", json!({"tags": ["a", "b", "c"], "note": "x"}));
    assert_eq!((status, reply["parameter"].as_str()), (400, Some("tags")), "{reply}");
    let entry = &reply["refused"][0];
    assert_eq!((entry["path"].as_str(), entry["rule"].as_str(), entry["found"].as_str(), &entry["value"]), (Some("tags"), Some("len_between(1, 2)"), Some("a list of 3 items"), &json!(["a", "b", "c"])), "{reply}");

    // A value not of its type is still refused by its type, and one left
    // out is still required: the rule is asked only of a value that read.
    let (status, reply) = call("tip", json!({"copies": "many"}));
    assert_eq!(status, 400, "{reply}");
    let rules: Vec<&str> = reply["refused"].as_array().unwrap().iter().filter_map(|entry| entry["rule"].as_str()).collect();
    assert_eq!(rules, ["Int", "String"], "{reply}");
}

/// The same parameters sent as a form are refused the same way, in the
/// words request text is refused in, and a browser's form comes back.
#[test]
fn a_ruled_parameter_refuses_a_form_with_the_entry_a_records_field_gets() {
    let app = serve(RULED, |_| {});
    let form = |action: &str, body: &str| post_form(&app, &format!("/actions/{action}"), body);

    let (status, record) = form("tip_record", "copies=30&title=x&tag=++&amount=20.01");
    assert_eq!(status, 400, "{record}");
    let of_record = |path: &str| record["refused"].as_array().unwrap().iter().find(|entry| entry["path"] == path).unwrap_or_else(|| panic!("no `{path}` in {record}")).clone();

    let (status, reply) = form("tip", "copies=9&note=x");
    assert_eq!((status, &reply), (200, &json!("x x9")), "{reply}");

    let (status, reply) = form("tip", "copies=30&note=x");
    assert_eq!(status, 400, "{reply}");
    assert_eq!(
        reply,
        json!({
            "error": "invalid_form",
            "detail": "`copies`: Write a number between 1 and 9.",
            "path": "copies",
            "rule": "between(1, 9)",
            "message": "Write a number between 1 and 9.",
            "expected": "a number between 1 and 9",
            "found": "30",
            "refused": [{"path": "copies", "in": "body", "label": "Copies", "rule": "between(1, 9)", "message": "Write a number between 1 and 9.", "found": "30", "value": "30", "missing": false}],
        })
    );
    assert_eq!(reply["refused"][0], of_record("copies"), "{reply}");

    let (status, reply) = form("name_it", "title=x&tag=++");
    assert_eq!((status, reply["error"].as_str()), (400, Some("invalid_form")), "{reply}");
    assert_eq!(reply["refused"], json!([of_record("title"), of_record("tag")]), "{reply}");
    assert_eq!((reply["refused"][0]["rule"].as_str(), reply["refused"][1]["rule"].as_str()), (Some("len_between(2, 8)"), Some("not_blank")), "{reply}");

    for outside in ["0.49", "20.01"] {
        let (status, reply) = form("charge", &format!("amount={outside}&note=x"));
        assert_eq!(status, 400, "{reply}");
        assert_eq!(reply["detail"], "`amount`: Write a number between 0.50 and 20.00.", "{reply}");
        assert_eq!(
            reply["refused"],
            json!([{"path": "amount", "in": "body", "label": "Amount", "rule": "between(0.50, 20.00)", "message": "Write a number between 0.50 and 20.00.", "found": outside, "value": outside, "missing": false}]),
            "{reply}"
        );
    }
    assert_eq!(form("charge", "amount=20.01&note=x").1["refused"][0], of_record("amount"));
    let (status, reply) = form("charge", "amount=20.00&note=x");
    assert_eq!((status, &reply), (200, &json!("x 20.00")), "{reply}");

    let (status, reply) = form("archive", "card=0");
    assert_eq!(status, 400, "{reply}");
    assert_eq!(
        reply["refused"],
        json!([{"path": "card", "in": "body", "label": "Card", "rule": "between(1, 9)", "message": "Write a number between 1 and 9.", "found": "0", "value": "0", "missing": false}]),
        "{reply}"
    );

    // A list is measured as a whole.
    let (status, reply) = form("pick", "tags=a&tags=b&tags=c&note=x");
    assert_eq!(status, 400, "{reply}");
    let entry = &reply["refused"][0];
    assert_eq!((entry["path"].as_str(), entry["rule"].as_str(), entry["found"].as_str(), &entry["value"]), (Some("tags"), Some("len_between(1, 2)"), Some("a list of 3 items"), &json!(["a", "b", "c"])), "{reply}");

    // A browser is brought its form back, holding what was typed, with
    // the sentence and none of a program's words.
    let browser = vec![("Accept".to_string(), "text/html".to_string()), ("Referer".to_string(), "http://localhost/board".to_string())];
    let page = raw_request(app.port, "/actions/tip", "copies=30&note=x", &browser);
    assert!(page.starts_with("HTTP/1.1 400"), "{page}");
    assert!(page.contains("name=\"copies\" value=\"30\""), "{page}");
    assert!(page.contains(">Write a number between 1 and 9.</p>") && page.contains(">Copies: Write a number between 1 and 9.</a>"), "{page}");
    assert!(!page.contains("handler_failed") && !page.contains("between(1, 9)"), "{page}");
}

/// An assistant's call is refused with the same entry, as a tool error it
/// can correct, and the action does not run.
#[test]
fn a_ruled_parameter_refuses_an_assistants_call_with_the_entry() {
    let mut editor = Vec::new();
    let app = serve(RULED, |data| editor = seed_actor(data, "editor-1", Some("editor")));
    let call = |arguments: Value| mcp(&app, json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "offer", "arguments": arguments}}), &editor);

    let (_, done) = call(json!({"copies": 9, "note": "x"}));
    assert_eq!(done["result"]["structuredContent"], json!({"status": "done", "result": "x x9"}), "{done}");

    let (status, refused) = call(json!({"copies": 30, "note": "x"}));
    assert_eq!((status, &refused["result"]["isError"]), (200, &json!(true)), "{refused}");
    let said = refused["result"].to_string();
    assert!(said.contains("invalid_input") && said.contains("a number between 1 and 9") && said.contains("between(1, 9)"), "{refused}");
    assert!(!said.contains("handler_failed"), "{refused}");
}

#[test]
fn a_form_posts_one_field_per_parameter() {
    let app = serve(BOARD, |_| {});
    let (status, reply) = post_form(&app, "/actions/rename", "card=3&title=Ship+it");
    assert_eq!((status, &reply), (200, &json!("Ship it #3")));

    let (status, reply) = post_form(&app, "/actions/label", "card=3&labels=urgent&labels=blocked");
    assert_eq!((status, &reply), (200, &json!("3: urgent, blocked (no note)")), "a repeated name fills a list; an optional may be left out");
    let (status, reply) = post_form(&app, "/actions/label", "card=3&note=soon");
    assert_eq!((status, &reply), (200, &json!("3:  (soon)")));
}


const GUARDED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

action archive(card: Int) -> Int requires permission("board.edit"):
    return card

action claim(card: Int, by: Caller) -> String requires authenticated:
    return by.tenant + "/" + by.id + " claims " + card.to_string()

action retire(card: Int, by: Caller) -> Int requires permission("board.edit"):
    return card

traces: none

server board:
    route POST "/cards/{card: Int}/retire" -> json Int requires authenticated:
        return retire(path.card, actor)
"#;

const ASSISTED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        admin: "board.admin"

action tag_card(card: Int, label: String, by: Caller) -> String requires permission("board.edit"):
    assistants: confirm "Add a label to a card."
    return by.id + " tagged " + card.to_string() + " " + label

action wipe_board(board: Int) -> Int requires permission("board.edit"):
    return board

action audit(board: Int) -> Int requires permission("board.admin"):
    assistants: confirm "Audit a board."
    return board
"#;

/// Actions whose input is one record, one of them holding another record
/// and a choice.
const RECORDS: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"

choice Column:
    Planned
    Done

type Place:
    column: Column
    position: Int where between(0, 500)

type MoveCard:
    card: Int shown as "Card number"
    place: Place

type NewCard:
    title: String where len_between(1, 80)

action move_card(move: MoveCard) -> Int requires permission("board.edit"):
    assistants: allow "Move a card."
    return move.card

action add_card(new: NewCard) -> String requires permission("board.edit"):
    assistants: allow "Add a card."
    return new.title

action count_cards(by: Caller) -> Int requires permission("board.edit"):
    assistants: allow "Count the cards."
    return 0
"#;

/// The Model Context Protocol requires a tool's input schema to be an
/// object schema at its top level, and a model's provider refuses a tool
/// whose schema is only a reference. Found by the first run of the measure
/// against a real model, which the provider answered with
/// `tools.0.custom.input_schema.type: Field required`.
#[test]
fn every_offered_tool_has_an_object_schema_at_its_top_level() {
    let mut editor = Vec::new();
    let app = serve(RECORDS, |data| editor = seed_actor(data, "editor-1", Some("editor")));
    let (_, listed) = mcp(&app, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), &editor);
    let tools = listed["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 3, "{listed}");
    for tool in tools {
        let schema = &tool["inputSchema"];
        assert_eq!(schema["type"], "object", "`{}` has no object schema at its top level: {schema}", tool["name"]);
        assert!(schema.get("$ref").is_none(), "`{}` is only a reference: {schema}", tool["name"]);
        assert!(schema["properties"].is_object(), "`{}`: {schema}", tool["name"]);
    }
    let by_name = |name: &str| tools.iter().find(|tool| tool["name"] == name).unwrap()["inputSchema"].clone();
    // The record's own fields and rules are the tool's input.
    let moved = by_name("move_card");
    // A field's label is its title; its description is left to its rule.
    assert_eq!(moved["properties"]["card"]["title"], "Card number");
    assert!(moved["properties"]["card"].get("description").is_none(), "{moved}");
    assert_eq!(moved["required"], json!(["card", "place"]), "{moved}");
    assert_eq!(moved["properties"]["card"]["type"], "integer", "{moved}");
    // A record inside it is a reference into `$defs`, where JSON Schema
    // keeps definitions and a model's provider looks for them; and what
    // that record refers to in turn is carried too.
    assert_eq!(moved["properties"]["place"]["$ref"], "#/$defs/Place", "{moved}");
    assert_eq!(moved["$defs"]["Place"]["type"], "object", "{moved}");
    assert_eq!(moved["$defs"]["Place"]["properties"]["column"]["$ref"], "#/$defs/Column", "{moved}");
    assert!(moved["$defs"]["Column"]["oneOf"].is_array(), "{moved}");
    // A plain choice is its option's name, the first form the schema
    // gives, and then the object for each option, which is still read.
    assert_eq!(moved["$defs"]["Column"]["oneOf"][0], json!({"type": "string", "enum": ["Planned", "Done"]}), "{moved}");
    assert_eq!(moved["$defs"]["Column"]["oneOf"].as_array().map(Vec::len), Some(3), "{moved}");
    let text = moved.to_string();
    assert!(!text.contains("#/components/") && moved.get("components").is_none(), "a reference a provider does not follow: {moved}");
    // Only what the tool reaches is carried: `add_card` reaches no other type.
    assert_eq!(moved["$defs"].as_object().unwrap().len(), 2, "{moved}");
    let added = by_name("add_card");
    assert_eq!(added["properties"]["title"]["maxLength"], 80, "{added}");
    assert!(added.get("$defs").is_none() && added.get("components").is_none(), "{added}");

    // What the schema describes is what the action takes.
    let call = |name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
    let (_, done) = mcp(&app, call("move_card", json!({"card": 7, "place": {"column": {"variant": "Done"}, "position": 2}})), &editor);
    assert_eq!(done["result"]["structuredContent"], json!({"status": "done", "result": 7}), "{done}");
    let (_, refused) = mcp(&app, call("add_card", json!({"title": ""})), &editor);
    assert_eq!(refused["result"]["isError"], true, "{refused}");

    // A plain choice is also read from its name, which is what a model or
    // a person writes (docs/proposals/a-plain-choice-is-its-name-in-json.md).
    // In the measure's pilot a model sent `"Done"` and was refused.
    let (_, named) = mcp(&app, call("move_card", json!({"card": 8, "place": {"column": "Done", "position": 2}})), &editor);
    assert_eq!(named["result"]["structuredContent"], json!({"status": "done", "result": 8}), "{named}");
    let (status, direct) = post_json(&app, "/actions/move_card", &json!({"card": 9, "place": {"column": "Planned", "position": 0}}), &editor);
    assert_eq!((status, &direct), (200, &json!(9)), "{direct}");
    // A name that is not an option is refused, naming the options.
    let (_, unknown) = mcp(&app, call("move_card", json!({"card": 8, "place": {"column": "Finished", "position": 2}})), &editor);
    assert_eq!(unknown["result"]["isError"], true, "{unknown}");
    assert!(unknown.to_string().contains("one of Planned, Done"), "{unknown}");
}

fn mcp(app: &ServedApp, body: Value, headers: &[(String, String)]) -> (u16, Value) {
    post_json(app, "/mcp", &body, headers)
}

#[test]
fn an_assistant_sees_and_calls_only_what_its_person_may_and_the_person_confirms() {
    let mut editor = Vec::new();
    let mut viewer = Vec::new();
    let app = serve(ASSISTED, |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        viewer = seed_actor(data, "viewer-1", None);
    });
    let call = |name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": arguments}});

    let (status, _) = mcp(&app, json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}), &[]);
    assert_eq!(status, 401, "an assistant acts only inside a signed-in session");

    let (_, listed) = mcp(&app, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), &editor);
    let names: Vec<&str> = listed["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["tag_card"], "only offered actions this person may call: {listed}");
    let schema = &listed["result"]["tools"][0]["inputSchema"];
    assert_eq!(schema["required"], json!(["card", "label"]), "the caller is never input: {schema}");

    for hidden in ["wipe_board", "audit"] {
        let (_, reply) = mcp(&app, call(hidden, json!({"board": 1})), &editor);
        assert_eq!(reply["error"]["code"], -32602, "`{hidden}` is unknown, never refused: {reply}");
    }
    let (_, refused) = mcp(&app, call("tag_card", json!({"card": "x", "label": "urgent"})), &editor);
    assert_eq!(refused["result"]["isError"], true, "{refused}");

    let (_, proposed) = mcp(&app, call("tag_card", json!({"card": 3, "label": "urgent"})), &editor);
    let pending = &proposed["result"]["structuredContent"];
    assert_eq!(pending["status"], "confirmation_required", "the action does not run yet: {proposed}");
    let confirm = pending["confirm"].as_str().unwrap().to_string();

    let (status, _) = post_json(&app, &confirm, &json!({}), &viewer);
    assert_eq!(status, 403, "only the person the assistant acts for confirms");
    let (status, result) = post_json(&app, &confirm, &json!({}), &editor);
    assert_eq!((status, &result), (200, &json!("editor-1 tagged 3 urgent")), "confirming runs it as that person");
    let (status, _) = post_json(&app, &confirm, &json!({}), &editor);
    assert_eq!(status, 404, "a confirmation runs once");

    let (_, proposed) = mcp(&app, call("tag_card", json!({"card": 4, "label": "later"})), &editor);
    let decline = proposed["result"]["structuredContent"]["decline"].as_str().unwrap().to_string();
    let (status, declined) = post_json(&app, &decline, &json!({}), &editor);
    assert_eq!((status, declined["status"].as_str()), (200, Some("declined")));
}

/// A server with a data directory and no `CORVID_CSRF_SECRET` keeps its
/// CSRF secret in the data directory, so a signed-in person's write still
/// passes after a restart (readiness 192). The test puts the secret its
/// sessions are signed with into that file and starts the server without
/// the variable: before, the server made a new secret at each start and
/// refused the write with 403.
#[test]
fn a_restart_keeps_the_csrf_secret_a_signed_in_person_writes_with() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let editor = seed_actor(&data, "ana", Some("editor"));
    // Kept as the server keeps it: readable by its own user alone, or the
    // server refuses it.
    corvid_runtime::private_file::write_private(&data.join("csrf-secret"), CSRF_SECRET.as_bytes()).unwrap();
    std::fs::write(&src, GUARDED).unwrap();
    let start = || {
        serve_support::serve_on_its_own_port(
            Command::new(env!("CARGO_BIN_EXE_corvid"))
                .arg("serve").arg("--for-tests")
                .arg(&src)
                .arg("--listen")
                .arg("127.0.0.1:0")
                .env("CORVID_SERVE_DATA_DIR", &data)
                .env_remove("CORVID_CSRF_SECRET")
                .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
                .env("CORVID_PUBLIC_URL", "http://localhost")
                .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
                .current_dir(dir.path()),
        )
    };
    for start_number in 1..=2 {
        let (mut child, port) = start();
        let answer = request(port, "POST", "/actions/archive", "application/json", &json!({"card": 3}).to_string(), &editor);
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(answer, Some((200, json!(3))), "start {start_number}: the write passes with the kept secret");
    }
    assert_eq!(std::fs::read_to_string(data.join("csrf-secret")).unwrap(), CSRF_SECRET, "the kept secret is not replaced");
}

/// What `corvid serve` lists when it starts, up to its `/openapi.json` line.
fn start_up_list(source: &str) -> String {
    use std::io::BufRead;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    std::fs::write(&src, source).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("serve").arg("--for-tests")
        .arg(&src)
        .arg("--listen")
        .arg("127.0.0.1:0")
        .env("CORVID_CSRF_SECRET", CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://localhost")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
        .current_dir(dir.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("start corvid serve");
    let lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut listed = Vec::new();
    for line in lines.map_while(Result::ok) {
        let last = line.contains("/openapi.json");
        listed.push(line);
        if last {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    listed.join("\n")
}

/// The start-up list says what can wait for approval, an action as well
/// as a route, and lists the approval addresses only for a program whose
/// requests can wait for one (readiness items 156 and 175).
#[test]
fn the_start_up_list_says_what_can_wait_for_approval() {
    let listed = start_up_list(APPROVED);
    assert!(
        listed.lines().any(|line| line.contains("/actions/wipe_column") && line.contains("can wait for approval")),
        "an action that can wait for approval is marked: {listed}"
    );
    assert!(listed.contains("/__approvals"), "{listed}");

    let listed = start_up_list(BOARD);
    assert!(!listed.contains("/__approvals"), "a program with no approvals lists no approval addresses: {listed}");
    assert!(!listed.contains("can wait for approval"), "{listed}");
    assert!(listed.contains("/actions/move_card"), "{listed}");
}

const APPROVED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

@approval(role: "reviewer", risk: "board_change", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)
action wipe_column(column: Int) -> Int requires permission("board.edit"):
    approve WipeColumn(column)
    return column
"#;

#[test]
fn an_action_that_reaches_approve_queues_it_for_the_declared_reviewer() {
    let mut editor = Vec::new();
    let mut reviewer = Vec::new();
    let app = serve(APPROVED, |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        reviewer = seed_actor(data, "reviewer-1", Some("reviewer"));
    });
    let (status, queued) = post_json(&app, "/actions/wipe_column", &json!({"column": 2}), &editor);
    assert_eq!(status, 202, "the approve queues instead of being denied: {queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();

    let (status, decided) =
        request(app.port, "POST", &format!("/__approvals/{id}/approve"), "application/json", "", &reviewer).unwrap();
    assert_eq!(status, 200, "{decided}");
    assert_eq!(decided["result"], json!(2), "approving runs the action: {decided}");

    let (_, contract) = request(app.port, "GET", "/.well-known/corvid", "application/json", "", &[]).unwrap();
    assert_eq!(contract["actions"][0]["approval"]["role"], "reviewer");
}

/// An approval past its expiry never runs its held request: the request's
/// side effect cannot be undone, so the queue's own rule is checked before
/// the run, not only when the decision is recorded after it.
#[test]
fn an_expired_approval_does_not_run_its_request() {
    let mut editor = Vec::new();
    let mut reviewer = Vec::new();
    // Long enough that the approval is still open when it is queued (an
    // already-expired contract is refused at creation), short enough to
    // lapse before the reviewer decides.
    let app = serve(&APPROVED.replace("expires_ms: 900000", "expires_ms: 400"), |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        reviewer = seed_actor(data, "reviewer-1", Some("reviewer"));
    });
    let (status, queued) = post_json(&app, "/actions/wipe_column", &json!({"column": 2}), &editor);
    assert_eq!(status, 202, "{queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    std::thread::sleep(std::time::Duration::from_millis(800));

    let (status, decided) =
        request(app.port, "POST", &format!("/__approvals/{id}/approve"), "application/json", "", &reviewer).unwrap();
    assert_eq!(status, 410, "{decided}");
    assert_eq!(decided["error"], "approval_expired");
    assert!(decided.get("result").is_none(), "the request did not run: {decided}");

    let (status, again) =
        request(app.port, "POST", &format!("/__approvals/{id}/approve"), "application/json", "", &reviewer).unwrap();
    assert_eq!(status, 409, "the approval is now expired, never pending again: {again}");
}

#[test]
fn a_route_cannot_lend_its_caller_to_an_action_that_requires_more() {
    let mut editor = Vec::new();
    let mut viewer = Vec::new();
    let app = serve(GUARDED, |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        viewer = seed_actor(data, "viewer-1", None);
    });
    let (status, reply) = post_json(&app, "/cards/5/retire", &json!({}), &viewer);
    assert_eq!((status, reply["error"].as_str()), (403, Some("insufficient_authority")), "{reply}");
    let (status, reply) = post_json(&app, "/cards/5/retire", &json!({}), &editor);
    assert_eq!((status, &reply), (200, &json!(5)));
}

#[test]
fn an_action_reads_its_verified_caller_and_a_sent_one_is_refused() {
    let mut editor = Vec::new();
    let app = serve(GUARDED, |data| editor = seed_actor(data, "editor-1", Some("editor")));

    let (status, reply) = post_json(&app, "/actions/claim", &json!({"card": 3}), &editor);
    assert_eq!((status, &reply), (200, &json!("public/editor-1 claims 3")));

    let forged = json!({"card": 3, "by": {"id": "someone-else", "tenant": "other"}});
    let (status, reply) = post_json(&app, "/actions/claim", &forged, &editor);
    assert_eq!(status, 400, "the caller is never read from the input: {reply}");
}

#[test]
fn who_may_call_is_checked_before_the_input_is_read() {
    let mut editor = Vec::new();
    let mut viewer = Vec::new();
    let app = serve(GUARDED, |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        viewer = seed_actor(data, "viewer-1", None);
    });

    let (status, _) = post_json(&app, "/actions/archive", &json!({"card": "not a number"}), &[]);
    assert_eq!(status, 401, "an anonymous caller is refused before its bad input is even read");

    let (status, _) = post_json(&app, "/actions/archive", &json!({"card": 3}), &viewer);
    assert_eq!(status, 403, "a caller without the permission is refused");

    let without_csrf: Vec<(String, String)> = editor.iter().filter(|(name, _)| name == "Cookie").cloned().collect();
    let (status, _) = post_json(&app, "/actions/archive", &json!({"card": 3}), &without_csrf);
    assert_eq!(status, 403, "a cookie session must send the CSRF token");

    let (status, reply) = post_json(&app, "/actions/archive", &json!({"card": 3}), &editor);
    assert_eq!((status, &reply), (200, &json!(3)));
}

#[test]
fn openapi_publishes_each_action_with_its_input_and_caller() {
    let app = serve(GUARDED, |_| {});
    let (_, spec) = request(app.port, "GET", "/openapi.json", "application/json", "", &[]).unwrap();
    let archive = &spec["paths"]["/actions/archive"]["post"];
    let input = &archive["requestBody"]["content"]["application/json"]["schema"];
    assert_eq!(input["required"], json!(["card"]), "{archive}");
    assert_eq!(input["additionalProperties"], json!(false));
    assert_eq!(archive["security"], json!([{"corvidSession": ["permission:board.edit"]}]));
    let (_, contract) = request(app.port, "GET", "/.well-known/corvid", "application/json", "", &[]).unwrap();
    assert_eq!(contract["actions"][0]["name"], "archive");
}

/// The raw reply to a request: status line, headers and body.
fn raw_request(port: u16, path: &str, body: &str, headers: &[(String, String)]) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connects");
    stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    write!(stream, "{head}\r\n{body}").unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    raw
}

/// B10-2b-5 — a plain browser form posted to an action. It carries the
/// CSRF token in the reserved `corvid_csrf` field, checked by the same
/// double-submit rule as the header, and gets a page back: `303` to the
/// page it came from on success, or a page naming the refusal.
#[test]
fn a_browser_form_carries_its_token_in_a_field_and_returns_to_its_page() {
    let mut editor = Vec::new();
    let app = serve(GUARDED, |data| editor = seed_actor(data, "ana", Some("editor")));
    let cookie: Vec<(String, String)> = editor.iter().filter(|(name, _)| name == "Cookie").cloned().collect();
    let csrf = editor.iter().find(|(name, _)| name == "X-CSRF-Token").unwrap().1.clone();
    let browser = |referer: &str| {
        let mut headers = cookie.clone();
        headers.push(("Accept".into(), "text/html,application/xhtml+xml".into()));
        headers.push(("Referer".into(), referer.into()));
        headers
    };

    let done = raw_request(app.port, "/actions/archive", &format!("card=3&corvid_csrf={csrf}"), &browser("http://localhost/board/7?tab=open"));
    assert!(done.starts_with("HTTP/1.1 303"), "success returns to the page: {done}");
    // With the mark that lets the page say the form was sent.
    assert!(done.to_ascii_lowercase().contains("location: /board/7?tab=open#corvid-done\r\n"), "{done}");

    let elsewhere = raw_request(app.port, "/actions/archive", &format!("card=3&corvid_csrf={csrf}"), &browser("https://evil.example/phish"));
    assert!(elsewhere.to_ascii_lowercase().contains("location: /#corvid-done\r\n"), "another site is never a destination: {elsewhere}");

    let no_token = raw_request(app.port, "/actions/archive", "card=3&corvid_csrf=", &browser("http://localhost/board"));
    assert!(no_token.starts_with("HTTP/1.1 403"), "an empty field fails closed: {no_token}");
    // A person is told to reload, with a way back; a developer's note on
    // the token is folded away after it.
    assert!(no_token.contains("<h1>This was not sent</h1>") && no_token.contains("reload the page") && no_token.contains("href=\"/board\""), "a page with a way back: {no_token}");
    assert!(no_token.contains("<summary>For the app's developer</summary>"), "{no_token}");

    let refused = raw_request(app.port, "/actions/archive", &format!("card=three&corvid_csrf={csrf}"), &browser("http://localhost/board"));
    assert!(refused.starts_with("HTTP/1.1 400") && refused.contains("<a href=\"#corvid-field-card\">Card: "), "the page names the refused field as its form labels it: {refused}");
    assert!(refused.contains("Archive: one thing to fix"), "{refused}");
    assert!(refused.contains("name=\"card\" value=\"three\""), "the form comes back holding what was typed: {refused}");

    // A form that does not ask for a page gets the action's own answer.
    let (status, body) = request(app.port, "POST", "/actions/archive", "application/x-www-form-urlencoded", &format!("card=3&corvid_csrf={csrf}"), &cookie)
        .expect("request completes");
    assert_eq!((status, body), (200, json!(3)));
}

const ALLOWED: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
    delegation: up_to 8 hours

action pin_card(card: Int, by: Caller) -> String requires permission("board.edit"):
    assistants: allow "Pin a card to the top of its column."
    return by.id + " pinned " + card.to_string()

action tag_card(card: Int, label: String, by: Caller) -> String requires permission("board.edit"):
    assistants: confirm "Add a label to a card."
    return by.id + " tagged " + card.to_string() + " " + label
"#;

/// B11-1 — `assistants: allow`: inside the person's own session an
/// assistant runs the action without asking each time, as that person,
/// while a `confirm` action still waits for them.
#[test]
fn an_allowed_action_runs_in_the_persons_session_without_confirmation() {
    let mut editor = Vec::new();
    let mut viewer = Vec::new();
    let app = serve(ALLOWED, |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        viewer = seed_actor(data, "viewer-1", None);
    });
    let call = |name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": arguments}});

    let (_, ran) = mcp(&app, call("pin_card", json!({"card": 3})), &editor);
    let done = &ran["result"]["structuredContent"];
    assert_eq!(done["status"], "done", "no confirmation is asked: {ran}");
    assert_eq!(done["result"], "editor-1 pinned 3", "it runs as the person: {ran}");

    let (_, waits) = mcp(&app, call("tag_card", json!({"card": 3, "label": "urgent"})), &editor);
    assert_eq!(waits["result"]["structuredContent"]["status"], "confirmation_required", "`confirm` keeps its meaning: {waits}");

    let (_, unknown) = mcp(&app, call("pin_card", json!({"card": 3})), &viewer);
    assert_eq!(unknown["error"]["code"], -32602, "allow never widens what the person may do: {unknown}");
}

/// B11-2b and B11-3 — a person grants an assistant authority, and the
/// assistant acts with the grant's bearer token: only where the grant, the
/// source and the person agree, and never after the grant is revoked.
#[test]
fn a_grant_lets_an_assistant_act_for_its_person_until_it_is_revoked() {
    let mut editor = Vec::new();
    let app = serve(ALLOWED, |data| editor = seed_actor(data, "editor-1", Some("editor")));
    let grant = |body: Value| post_json(&app, "/__delegations", &body, &editor);

    let (status, beyond) = grant(json!({"label": "Desk assistant", "actions": [{"action": "pin_card", "mode": "allow"}], "expires_in_secs": 9 * 3600}));
    assert_eq!((status, beyond["error"].as_str()), (400, Some("expiry_beyond_cap")), "the cap is `up_to 8 hours`: {beyond}");
    let (status, widened) = grant(json!({"label": "Desk assistant", "actions": [{"action": "tag_card", "mode": "allow"}], "expires_in_secs": 3600}));
    assert_eq!((status, widened["error"].as_str()), (400, Some("mode_beyond_source")), "a grant cannot widen the source: {widened}");

    let (status, made) = grant(json!({
        "label": "Desk assistant",
        "actions": [{"action": "pin_card", "mode": "allow"}, {"action": "tag_card", "mode": "confirm"}],
        "expires_in_secs": 3600,
    }));
    assert_eq!(status, 201, "{made}");
    let token = made["token"].as_str().expect("the token is shown once").to_string();
    let id = made["id"].as_str().unwrap().to_string();
    let bearer = vec![("Authorization".to_string(), format!("Bearer {token}"))];

    // On `/mcp`, with the grant alone: no session cookie, no CSRF.
    let (_, listed) = mcp(&app, json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}), &bearer);
    let names: Vec<&str> = listed["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["pin_card", "tag_card"], "{listed}");
    let call = |name: &str, arguments: Value| json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
    let (_, ran) = mcp(&app, call("pin_card", json!({"card": 5})), &bearer);
    assert_eq!(ran["result"]["structuredContent"]["result"], "editor-1 pinned 5", "it runs as the person: {ran}");
    let (_, waits) = mcp(&app, call("tag_card", json!({"card": 5, "label": "x"})), &bearer);
    assert_eq!(waits["result"]["structuredContent"]["status"], "confirmation_required", "{waits}");

    // On `/actions/<name>`: `allow` runs, a narrower mode points to `/mcp`.
    let (status, body) = post_json(&app, "/actions/pin_card", &json!({"card": 6}), &bearer);
    assert_eq!((status, body), (200, json!("editor-1 pinned 6")));
    let (status, body) = post_json(&app, "/actions/tag_card", &json!({"card": 6, "label": "x"}), &bearer);
    assert_eq!((status, body["error"].as_str()), (403, Some("confirmation_required")), "{body}");

    // The person lists and revokes it; the token stops at once.
    let (status, mine) = request(app.port, "GET", "/__delegations", "application/json", "", &editor).expect("lists");
    assert_eq!(status, 200);
    assert_eq!(mine["delegations"][0]["status"], "live", "{mine}");
    assert!(mine.to_string().find(&token).is_none(), "a token is never shown again: {mine}");
    let (status, _) = request(app.port, "DELETE", &format!("/__delegations/{id}"), "application/json", "", &editor).expect("revokes");
    assert_eq!(status, 204);
    let (status, _) = post_json(&app, "/actions/pin_card", &json!({"card": 7}), &bearer);
    assert_eq!(status, 401, "a revoked grant authorizes nothing");
}

#[test]
fn without_a_delegation_line_no_grant_can_be_made() {
    let mut editor = Vec::new();
    let app = serve(GUARDED, |data| editor = seed_actor(data, "ana", Some("editor")));
    let (status, _) = post_json(&app, "/__delegations", &json!({"label": "x", "actions": [], "expires_in_secs": 60}), &editor);
    assert_eq!(status, 404, "the grant routes are not served");
}

/// The reply's status and body, without its headers.
fn request(port: u16, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]) -> Option<(u16, Value)> {
    serve_support::request_as(port, method, path, content_type, body, headers).map(|(status, _, body)| (status, body))
}

/// CV-6b: an action declared `-> Uncertain<T>` answers with the value and
/// how sure the model was, the shape its contract and TypeScript caller
/// already describe. A value the program wrote itself is a sure one.
#[test]
fn an_action_answers_an_uncertain_value_with_its_confidence() {
    let source = r#"effect unsure:
    confidence: 0.70

prompt classify(ticket: String) -> String uses unsure:
    "Classify {ticket}."

action priority(ticket: String) -> Uncertain<String> requires anyone:
    return classify(ticket)

action fixed(ticket: String) -> Uncertain<String> requires anyone:
    return "low"
"#;
    let app = serve_with_model(source, &json!({ "classify": "urgent" }), |_| {});

    let (status, reply) = post_json(&app, "/actions/priority", &json!({ "ticket": "the site is down" }), &[]);
    assert_eq!((status, &reply), (200, &json!({ "value": "urgent", "confidence": 0.7 })));

    let (status, reply) = post_json(&app, "/actions/fixed", &json!({ "ticket": "x" }), &[]);
    assert_eq!((status, &reply), (200, &json!({ "value": "low", "confidence": 1.0 })));
}

/// CV-6b: an action's input and a route's body declared `Uncertain<T>`
/// are sent as the value with its confidence, and the program reads the
/// confidence that was sent. A bare value is a 400 naming the shape.
#[test]
fn an_action_and_a_route_body_read_an_uncertain_value_with_its_confidence() {
    let source = r#"action how_sure(guess: Uncertain<String>) -> Float requires anyone:
    return guess.confidence()

traces: none

server desk:
    route POST "/how-sure" body Uncertain<String> -> json Float:
        return body.confidence()
"#;
    let app = serve(source, |_| {});
    let pair = json!({ "value": "urgent", "confidence": 0.4 });

    let (status, reply) = post_json(&app, "/actions/how_sure", &json!({ "guess": pair }), &[]);
    assert_eq!((status, &reply), (200, &json!(0.4)));

    let (status, reply) = post_json(&app, "/actions/how_sure", &json!({ "guess": "urgent" }), &[]);
    assert_eq!(status, 400, "{reply}");
    assert!(reply.to_string().contains("`value` and `confidence`"), "{reply}");

    let (status, reply) = post_json(&app, "/how-sure", &pair, &[]);
    assert_eq!((status, &reply), (200, &json!(0.4)));

    let (status, reply) = post_json(&app, "/how-sure", &json!("urgent"), &[]);
    assert_eq!(status, 400, "{reply}");
}

/// A held request runs for one decision only. Approving runs it before
/// the queue records the decision, so two approvals arriving together
/// both used to find it pending and both ran it, and a denial could land
/// while an approval was running it. While one decision is being made, a
/// second on the same approval is a 409 that says so.
#[test]
fn a_held_request_runs_for_one_decision_only() {
    let source = APPROVED.replace(
        "    approve WipeColumn(column)\n    return column\n",
        "    approve WipeColumn(column)\n    note = describe(\"the column\")\n    return column\n",
    ) + "\nprompt describe(text: String) -> String:\n    \"Describe {text}.\"\n";
    assert!(source.contains("note = describe"), "the action calls the slow prompt");
    let mut editor = Vec::new();
    let mut reviewer = Vec::new();
    let app = serve_with_slow_model(&source, &json!({ "describe": "wiped" }), &json!({ "describe": 2500 }), |data| {
        editor = seed_actor(data, "editor-1", Some("editor"));
        reviewer = seed_actor(data, "reviewer-1", Some("reviewer"));
    });
    let (status, queued) = post_json(&app, "/actions/wipe_column", &json!({"column": 2}), &editor);
    assert_eq!(status, 202, "{queued}");
    let id = queued["approval_id"].as_str().expect("an approval id").to_string();
    let decide = |verb: &str| request(app.port, "POST", &format!("/__approvals/{id}/{verb}"), "application/json", "", &reviewer).unwrap();

    std::thread::scope(|scope| {
        // The first approval runs the request, which takes over two seconds.
        let first = scope.spawn(|| decide("approve"));
        std::thread::sleep(Duration::from_millis(700));

        let (status, second) = decide("approve");
        assert_eq!((status, second["error"].as_str()), (409, Some("decision_in_progress")), "{second}");
        let (status, denied) = decide("deny");
        assert_eq!((status, denied["error"].as_str()), (409, Some("decision_in_progress")), "{denied}");

        let (status, approved) = first.join().unwrap();
        assert_eq!(status, 200, "{approved}");
        assert_eq!(approved["result"], json!(2), "{approved}");
    });

    // Decided: a later approval is refused as already decided, not run.
    let (status, late) = decide("approve");
    assert_eq!(status, 409, "{late}");
    assert_ne!(late["error"].as_str(), Some("decision_in_progress"), "{late}");
}
