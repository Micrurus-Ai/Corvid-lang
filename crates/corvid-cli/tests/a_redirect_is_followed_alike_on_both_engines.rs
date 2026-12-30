//! A provider's redirect is handled by a connector's declared `redirects:`
//! policy alike on the interpreter and in a built program: under
//! `redirects: allowed_hosts` a redirect to a host `[http] allow` names is
//! followed and one to a host it does not name is refused; under
//! `redirects: same_host` a redirect within the host is followed and one
//! to another host is refused, even one `[http] allow` names; and under
//! `redirects: never` the redirect is not followed: the call fails as the
//! provider's 302, a status the operation does not take. Each
//! case gives the same value or refusal, in the same words, and sends the
//! provider the same requests from both engines.

mod outgoing_http;

use outgoing_http::{lines, project, reply, run_on_both, the_refusal, Answer, Provider, Received};

fn program(redirects: &str) -> String {
    format!(
        r#"
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: {redirects}
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
"#
    )
}

const ALLOW: &str = "[http]\nallow = [\"api.example.com\", \"files.example.com\"]\n";

/// `/to-allowed` moves to an allowed host, `/to-elsewhere` to a host the
/// allow list does not name, `/to-same` within its own host; the moved
/// page answers each.
fn answer(request: &Received) -> Answer {
    match request.line.split(' ').nth(1).unwrap_or_default() {
        "http://api.example.com/to-allowed" => reply("302 Found", &[("location", "http://files.example.com/moved")], ""),
        "http://api.example.com/to-same" => reply("301 Moved Permanently", &[("location", "/moved")], ""),
        "http://api.example.com/to-elsewhere" => {
            reply("302 Found", &[("location", "http://elsewhere.example.net/moved")], "")
        }
        _ => reply("200 OK", &[("content-type", "text/plain")], "moved here"),
    }
}

/// Each case, its policy, URL, what both engines must give and what the
/// provider must receive.
#[test]
fn a_redirect_is_followed_alike_on_both_engines() {
    let provider = Provider::start(answer);
    let cases: [(&str, &str, Result<&str, &str>, &[&str]); 5] = [
        (
            "allowed_hosts",
            "http://api.example.com/to-allowed",
            Ok("200 moved here"),
            &["GET http://api.example.com/to-allowed HTTP/1.1", "GET http://files.example.com/moved HTTP/1.1"],
        ),
        (
            "allowed_hosts",
            "http://api.example.com/to-elsewhere",
            Err("elsewhere.example.net"),
            &["GET http://api.example.com/to-elsewhere HTTP/1.1"],
        ),
        (
            "same_host",
            "http://api.example.com/to-same",
            Ok("200 moved here"),
            &["GET http://api.example.com/to-same HTTP/1.1", "GET http://api.example.com/moved HTTP/1.1"],
        ),
        (
            "same_host",
            "http://api.example.com/to-allowed",
            Err("another host, and the connector declares `redirects: same_host`"),
            &["GET http://api.example.com/to-allowed HTTP/1.1"],
        ),
        (
            "never",
            "http://api.example.com/to-allowed",
            Err("provider returned HTTP 302"),
            &["GET http://api.example.com/to-allowed HTTP/1.1"],
        ),
    ];
    for (redirects, url, expected, sent) in cases {
        let project = project(&program(redirects), ALLOW);
        let both = run_on_both(project.path(), &provider, &[url]);
        let context = format!("`redirects: {redirects}` for {url}: the built program, then the interpreter");
        assert_eq!(
            (both.built.succeeded, &both.built.printed, the_refusal(&both.built)),
            (both.interpreted.succeeded, &both.interpreted.printed, the_refusal(&both.interpreted)),
            "{context}: {:?} / {:?}",
            both.built,
            both.interpreted
        );
        assert_eq!(lines(&both.sent_by_built), lines(&both.sent_by_interpreter), "{context}: what each engine sent");
        assert_eq!(lines(&both.sent_by_interpreter), sent, "{context}: what was sent");
        match expected {
            Ok(value) => {
                assert!(both.interpreted.succeeded, "{context}: {:?}", both.interpreted);
                assert!(both.interpreted.printed.starts_with(value), "{context}: {:?}", both.interpreted);
                assert_eq!(both.built.lines, both.interpreted.lines, "{context}");
            }
            Err(named) => {
                assert!(!both.interpreted.succeeded, "{context}: the run fails");
                let refusal = the_refusal(&both.interpreted).unwrap_or_default();
                assert!(refusal.contains(named), "{context}: the refusal names `{named}`: {:?}", both.interpreted);
            }
        }
    }
}
