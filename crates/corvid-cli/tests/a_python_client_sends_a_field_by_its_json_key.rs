//! The generated Python client sends a form's and a query's fields by their
//! JSON keys, as it does a JSON body's, and as the TypeScript client does.
//! A server still reads a field sent under its Corvid name, so most fields
//! would arrive either way. `Swapped` has two fields whose keys are each
//! other's names: it comes back as it was sent only when the keys are sent.

mod serve_support;

use std::process::Command;

const BLOG: &str = r#"type Mood:
    | Calm
    | Cross

type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank
    @json(key: "reply-to")
    reply_to: Option<Int>
    @json(key: "how")
    mood: Mood

type Swapped:
    @json(key: "second")
    first: String
    @json(key: "first")
    second: String

@json(case: camel)
type Search:
    first_word: String
    per_page: Option<Int> where between(1, 100)

traces: none

server blog:
    route POST "/comments" form NewComment -> json NewComment:
        return body

    route POST "/swapped" form Swapped -> json Swapped:
        return body

    route GET "/swapped" query Swapped -> json Swapped:
        return query

    route GET "/search" query Search -> json Search:
        return query
"#;

const CALLS: &str = r#"
import os
from models import CorvidClient, CorvidHTTPError, Mood, NewComment, Search, Swapped

client = CorvidClient(os.environ["APP_URL"])

comment = NewComment(name="Ana & Bo", captcha="tok-1", reply_to=7, mood=Mood.Calm())
assert client.post_comments(comment) == comment
unanswered = NewComment(name="Ana", captcha="tok-2", reply_to=None, mood=Mood.Cross())
assert client.post_comments(unanswered) == unanswered

swapped = Swapped(first="a", second="b")
assert client.post_swapped(swapped) == swapped, client.post_swapped(swapped)
assert client.get_swapped(swapped) == swapped, client.get_swapped(swapped)

search = Search(first_word="red fox", per_page=5)
assert client.get_search(search) == search
assert client.get_search(Search(first_word="red", per_page=None)) == Search(first_word="red", per_page=None)

try:
    client.post_comments(NewComment(name="Ana", captcha=" ", reply_to=None, mood=Mood.Calm()))
except CorvidHTTPError as error:
    assert error.status == 400, error.status
    assert [refused["path"] for refused in error.body["refused"]] == ['["cf-turnstile-response"]'], error.body
else:
    raise AssertionError("a blank token was accepted")
"#;

fn every_field_arrives(build: bool) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), BLOG).unwrap();
    let cli = env!("CARGO_BIN_EXE_corvid");
    let generated = Command::new(cli)
        .args(["generate", "sdk", "main.cor", "--language", "python", "--out", "sdk"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(generated.status.success(), "{}", String::from_utf8_lossy(&generated.stderr));
    let mut server = if build {
        serve_support::built_server(dir.path())
    } else {
        let mut command = Command::new(cli);
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
        command
    };
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut server);
    let called = Command::new(if cfg!(windows) { "python" } else { "python3" })
        .current_dir(dir.path().join("sdk"))
        .env("APP_URL", format!("http://127.0.0.1:{port}"))
        .args(["-c", CALLS])
        .output();
    let _ = child.kill();
    let _ = child.wait();
    let called = called.expect("Python runs");
    assert!(called.status.success(), "{}", String::from_utf8_lossy(&called.stderr));
}

#[test]
fn corvid_serve_reads_every_field_the_client_sends() {
    every_field_arrives(false);
}

#[test]
fn a_built_server_reads_every_field_the_client_sends() {
    every_field_arrives(true);
}
