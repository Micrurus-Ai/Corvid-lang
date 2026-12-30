//! A route that is both `form` and `verified` takes a provider's signed
//! form on both servers: a chat service signs a slash command and posts it
//! as a form. `corvid serve` and a built server check the signature over
//! the bytes the provider signed, then the media type, then read the form,
//! and answer every delivery alike. A delivery that is refused never
//! reaches the handler.
//!
//! A built server hands its route runner a form after a line with the
//! request's media type. The signature was once checked over that line and
//! the body together, so a built server refused every signed form.

mod serve_support;

use corvid_crypto::{hmac_sha256, Bytes, HmacKey};
use serde_json::{json, Value};
use std::process::{Child, Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const GITHUB_KEY: &str = "corvid-signed-form-github-key";
const SLACK_KEY: &str = "corvid-signed-form-slack-key";

/// Each handler keeps the text it was given in a file of its own, so a test
/// sees whether it ran.
const PROGRAM: &str = r#"import "std:io" use io_write_text

type Command:
    text: Option<String>

agent keep(name: String, text: String) -> String:
    return match io_write_text(name, text):
        Ok(_) -> "kept " + text
        Err(message) -> message

traces: none

server chat:
    route POST "/github" form Command verified github(secret: "GITHUB_FORM_SECRET", replays: accepted) -> json String:
        return keep("github.txt", body.text.unwrap_or("nothing"))

    route POST "/slack" form Command verified slack(secret: "SLACK_FORM_SECRET", within: 5 minutes) -> json String:
        return keep("slack.txt", body.text.unwrap_or("nothing"))
"#;

struct Running {
    child: Child,
    port: u16,
    dir: tempfile::TempDir,
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Running {
    fn start(build: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
        let mut command = if build {
            serve_support::built_server(dir.path())
        } else {
            let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
            command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
            command
        };
        command.stderr(Stdio::null()).env("GITHUB_FORM_SECRET", GITHUB_KEY).env("SLACK_FORM_SECRET", SLACK_KEY).env("CORVID_IO_ROOT", dir.path());
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        Running { child, port, dir }
    }

    /// What the provider's handler last kept, or nothing when it never ran.
    fn kept(&self, provider: &str) -> Option<String> {
        std::fs::read_to_string(self.dir.path().join(format!("{provider}.txt"))).ok()
    }
}

fn hmac_hex(key: &str, message: &str) -> String {
    hmac_sha256(&Bytes::new(message.as_bytes()), HmacKey::Bytes(&Bytes::from_utf8_text(key))).to_hex()
}

/// The headers `provider` signs `body` with.
fn signed(provider: &str, body: &str) -> Vec<(String, String)> {
    let header = |name: &str, value: String| (name.to_string(), value);
    match provider {
        "github" => vec![header("X-Hub-Signature-256", format!("sha256={}", hmac_hex(GITHUB_KEY, body))), header("X-GitHub-Delivery", "d-1".to_string())],
        _ => {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            vec![header("X-Slack-Signature", format!("v0={}", hmac_hex(SLACK_KEY, &format!("v0:{now}:{body}")))), header("X-Slack-Request-Timestamp", now.to_string())]
        }
    }
}

const FORM: &str = "application/x-www-form-urlencoded";

#[test]
fn a_providers_signed_form_is_taken_on_both_servers() {
    let servers = [("corvid serve", Running::start(false)), ("the built server", Running::start(true))];
    for provider in ["github", "slack"] {
        let genuine = "text=ship+it";
        let other = "text=hold+it";
        // What is sent, and the status, the answer and what the handler has
        // kept by then: a refused delivery leaves it as it was.
        type Case<'a> = (&'a str, &'a str, Vec<(String, String)>, &'a str, u16, Value, Option<&'a str>);
        let cases: Vec<Case> = vec![
            ("signed", FORM, signed(provider, genuine), genuine, 200, json!("kept ship it"), Some("ship it")),
            ("unsigned", FORM, Vec::new(), genuine, 401, json!("webhook_signature_invalid"), Some("ship it")),
            ("signed, then changed", FORM, signed(provider, genuine), other, 401, json!("webhook_signature_invalid"), Some("ship it")),
            ("not signed as sent, of another media type", "application/json", signed(provider, genuine), other, 401, json!("webhook_signature_invalid"), Some("ship it")),
            ("signed, of another media type", "application/json", signed(provider, genuine), genuine, 415, json!("unsupported_media_type"), Some("ship it")),
            ("signed, its media type with a charset", "application/x-www-form-urlencoded; charset=utf-8", signed(provider, other), other, 200, json!("kept hold it"), Some("hold it")),
            ("changed after one was taken", FORM, signed(provider, other), genuine, 401, json!("webhook_signature_invalid"), Some("hold it")),
            ("signed and empty", FORM, signed(provider, ""), "", 200, json!("kept nothing"), Some("nothing")),
        ];
        for (what, content_type, headers, body, status, said, kept) in cases {
            for (server, running) in &servers {
                let (answered, _, answer) =
                    serve_support::request_as(running.port, "POST", &format!("/{provider}"), content_type, body, &headers).expect("the server answers");
                let what = format!("{server}, {provider}: {what}");
                let answer = if status == 200 { answer } else { answer["error"].clone() };
                assert_eq!((answered, answer), (status, said.clone()), "{what}");
                assert_eq!(running.kept(provider).as_deref(), kept, "{what}: what the handler kept");
            }
        }
    }
}
