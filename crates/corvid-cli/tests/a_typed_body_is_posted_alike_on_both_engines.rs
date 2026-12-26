//! A connector operation that posts a typed record as JSON to a URL known
//! at run time (`POST url body message`) sends the provider the same
//! request from the interpreter and from a built program: the same request
//! line, the same headers and the same body bytes, and both read the
//! provider's typed answer to the same value.

mod outgoing_http;

use outgoing_http::{lines, project, reply, run_on_both, Provider};

const PROGRAM: &str = r#"
effect http_write:
    cost: 1.0
    reversible: false
    trust: autonomous

type Message:
    text: String
    count: Int

type Receipt:
    id: Int

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation send(url: String, message: Message) -> Receipt uses http_write:
        POST url body message

agent main(url: String) -> Int uses http_write:
    return send(url, Message("hello, world", 3)).id
"#;

#[test]
fn a_typed_body_is_posted_alike_on_both_engines() {
    let provider = Provider::start(|_| reply("201 Created", &[("content-type", "application/json")], r#"{"id":7}"#));
    let project = project(PROGRAM, "[http]\nallow = [\"api.example.com\"]\n");
    let both = run_on_both(project.path(), &provider, &["http://api.example.com/messages"]);
    let context = "the built program, then the interpreter";

    assert_eq!(both.built, both.interpreted, "{context}");
    assert!(both.interpreted.succeeded, "{context}: {:?}", both.interpreted);
    assert_eq!(both.interpreted.printed, "7", "{context}");

    assert_eq!(lines(&both.sent_by_interpreter), ["POST http://api.example.com/messages HTTP/1.1"], "{context}");
    assert_eq!(both.sent_by_built.len(), 1, "{context}: {:?}", both.sent_by_built);
    let (built, interpreted) = (&both.sent_by_built[0], &both.sent_by_interpreter[0]);
    assert_eq!(built.line, interpreted.line, "{context}: the request line");
    assert_eq!(
        String::from_utf8_lossy(&built.body),
        String::from_utf8_lossy(&interpreted.body),
        "{context}: the body bytes"
    );
    let body: serde_json::Value = serde_json::from_slice(&interpreted.body).expect("the body is JSON");
    assert_eq!(body, serde_json::json!({ "text": "hello, world", "count": 3 }), "{context}");
    assert_eq!(interpreted.header("content-type"), Some("application/json"), "{context}");

    let mut built_headers = built.headers.clone();
    let mut interpreted_headers = interpreted.headers.clone();
    built_headers.sort();
    interpreted_headers.sort();
    assert_eq!(built_headers, interpreted_headers, "{context}: the headers");
}
