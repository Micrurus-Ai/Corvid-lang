//! A connector's declared `retry:` sends a request again when its provider
//! answers with a server error, alike on the interpreter and in a built
//! program: a provider that recovers within the declared retries gives the
//! answer, and one that does not fails the run in the same words, having
//! been asked the declared number of times more and no more.

mod outgoing_http;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use outgoing_http::{lines, project, reply, run_on_both, the_refusal, Provider, Received};

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: never
    retry: 2
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.status().to_string() + " " + page.body()
"#;

const ALLOW: &str = "[http]\nallow = [\"api.example.com\"]\n";
const RECOVERS: &str = "http://api.example.com/recovers";
const DOWN: &str = "http://api.example.com/down";

#[test]
fn a_failed_request_is_retried_alike_on_both_engines() {
    // `/recovers` fails twice and answers the third time, in every run of
    // three requests; `/down` always fails.
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let provider = Provider::start(move |request: &Received| {
        if request.line.contains(RECOVERS) && counted.fetch_add(1, Ordering::SeqCst) % 3 == 2 {
            return reply("200 OK", &[("content-type", "text/plain")], "back");
        }
        reply("503 Service Unavailable", &[("content-type", "text/plain")], "busy")
    });
    let project = project(PROGRAM, ALLOW);
    let three_times = |url: &str| vec![format!("GET {url} HTTP/1.1"); 3];

    for (url, expected) in [(RECOVERS, Ok("200 back")), (DOWN, Err("503"))] {
        let both = run_on_both(project.path(), &provider, &[url]);
        let context = format!("{url}: the built program, then the interpreter");
        assert_eq!(
            (both.built.succeeded, &both.built.printed, the_refusal(&both.built)),
            (both.interpreted.succeeded, &both.interpreted.printed, the_refusal(&both.interpreted)),
            "{context}: {:?} / {:?}",
            both.built,
            both.interpreted
        );
        assert_eq!(lines(&both.sent_by_built), lines(&both.sent_by_interpreter), "{context}: what each engine sent");
        assert_eq!(lines(&both.sent_by_interpreter), three_times(url), "{context}: the request and its two retries");
        match expected {
            Ok(value) => assert_eq!(both.interpreted.printed, value, "{context}: {:?}", both.interpreted),
            Err(named) => {
                assert!(!both.interpreted.succeeded, "{context}: the run fails once its retries are spent");
                let refusal = the_refusal(&both.interpreted).unwrap_or_default();
                assert!(refusal.contains(named), "{context}: the refusal names `{named}`: {:?}", both.interpreted);
            }
        }
    }
}
