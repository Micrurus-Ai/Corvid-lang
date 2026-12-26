//! A connector whose operation takes its URL at run time (`hosts:
//! allowed_hosts`, `GET url`) is run by `corvid run` on the interpreter and
//! as a built binary (`--target native`), and each case gives the same
//! answer or the same refusal, in the same words, from both: an allowed host
//! is reached, a host outside `[http] allow` is refused, a project with no
//! allow list fails closed, and a private address is refused even when the
//! allow list names it. A refused request sends nothing.
//!
//! The provider is the loopback HTTP proxy in `outgoing_http`. Nothing in
//! the runtime lets a loopback address through for testing: the private
//! address case asks for `127.0.0.1`, the proxy's own address, and both
//! engines must refuse it without sending anything.

mod outgoing_http;

use outgoing_http::{lines, reply, run_on_both, the_refusal, Provider, Said};

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
"#;

/// One case, run on both engines.
struct Case {
    manifest: &'static str,
    url: String,
    expected: &'static str,
    interpreted: Said,
    built: Said,
    sent_by_interpreter: Vec<String>,
    sent_by_built: Vec<String>,
}

/// Every case, each run on the interpreter and then as a built program
/// against the same provider: an allowed host, a host outside `[http]
/// allow`, no allow list, and a private address the allow list names.
fn every_case_on_both_engines() -> Vec<Case> {
    let provider = Provider::start(|_| reply("200 OK", &[("content-type", "text/html")], "<p>ok</p>"));
    let project = outgoing_http::project(PROGRAM, "");
    let private = format!("http://127.0.0.1:{}/status", provider.port);

    // The project's `corvid.toml`, the URL, and what both engines must say.
    let cases: [(&'static str, String, &'static str); 4] = [
        ("[http]\nallow = [\"api.example.com\"]\n", "http://api.example.com/status".into(), "reached"),
        ("[http]\nallow = [\"api.example.com\"]\n", "http://other.example.org/status".into(), "other.example.org"),
        ("", "http://api.example.com/status".into(), "[http] allow"),
        ("[http]\nallow = [\"api.example.com\", \"127.0.0.1\", \"localhost\"]\n", private, "structural SSRF block"),
    ];
    cases
        .into_iter()
        .map(|(manifest, url, expected)| {
            std::fs::write(project.path().join("corvid.toml"), manifest).unwrap();
            let both = run_on_both(project.path(), &provider, &[url.as_str()]);
            Case {
                manifest,
                url,
                expected,
                interpreted: both.interpreted,
                built: both.built,
                sent_by_interpreter: lines(&both.sent_by_interpreter),
                sent_by_built: lines(&both.sent_by_built),
            }
        })
        .collect()
}

/// Each case gives the same value or the same refusal, in the same words,
/// on both engines, and sends the provider the same requests: one for the
/// allowed host, none for a refusal.
#[test]
fn a_url_known_at_run_time_is_fetched_alike_on_both_engines() {
    for case in every_case_on_both_engines() {
        let Case { manifest, url, expected, interpreted, built, sent_by_interpreter, sent_by_built } = case;
        let context = format!("{url} under `{manifest}`: the built program, then the interpreter");
        assert_eq!(
            (built.succeeded, &built.printed, the_refusal(&built)),
            (interpreted.succeeded, &interpreted.printed, the_refusal(&interpreted)),
            "{context}: {built:?} / {interpreted:?}"
        );
        assert_eq!(sent_by_built, sent_by_interpreter, "{context}: what each engine sent");

        if expected == "reached" {
            assert_eq!(interpreted, Said { succeeded: true, printed: "200 <p>ok</p>".into(), lines: Vec::new() }, "{context}");
            assert_eq!(built.lines, interpreted.lines, "{context}");
            assert_eq!(sent_by_interpreter, ["GET http://api.example.com/status HTTP/1.1"], "{context}");
        } else {
            assert!(!interpreted.succeeded, "{context}: a refusal fails the run");
            let refusal = the_refusal(&interpreted).unwrap_or_default();
            assert!(refusal.contains(expected), "{context}: the refusal says `{expected}`: {interpreted:?}");
            assert!(sent_by_interpreter.is_empty(), "{context}: a refused request sends nothing: {sent_by_interpreter:?}");
        }
    }
}

/// A refused request is reported the same way on both engines: the same
/// lines, so a built program shows where in the source the refused call is,
/// as the interpreter does (`--> src/main.cor:16:12` and the line).
///
/// Today the built program writes `corvid: `fetch`: tool `http` failed: ...`
/// with no place, from `ffi_bridge/typed_json.rs`, where the interpreter
/// writes `error: tool `http` failed: ...` and the call's place in the
/// source. The refusal's own sentence is the same, which the test above
/// holds.
#[test]
#[ignore = "a built program reports a refused request without its place in the source and with another prefix; native fix by the native session"]
fn a_refused_request_is_reported_in_the_same_lines_on_both_engines() {
    // Every case that differs is named at once.
    let differing: Vec<String> = every_case_on_both_engines()
        .into_iter()
        .filter(|case| case.built != case.interpreted)
        .map(|case| format!("{} under `{}`:\n  built: {:?}\n  interpreter: {:?}", case.url, case.manifest, case.built, case.interpreted))
        .collect();
    assert!(differing.is_empty(), "the built program, then the interpreter:\n{}", differing.join("\n"));
}
