//! An operation's declared `timeout:` bounds a request to a provider that
//! never answers, alike on the interpreter and in a built program: both
//! give up within the declared time, not the connector's longer one, and
//! fail with the same words, naming the declared value.

mod outgoing_http;

use std::time::Duration;

use outgoing_http::{lines, project, run, run_on_both, the_refusal, Answer, Provider};

const PROGRAM: &str = r#"
effect http_read:
    cost: 1.0

connector web:
    hosts: allowed_hosts
    timeout: 30s
    redirects: never
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String> uses http_read:
        GET url
        response: text
        timeout: 1s

agent main(url: String) -> String uses http_read:
    page = fetch(url)
    return page.body()
"#;

const URL: &str = "http://api.example.com/slow";

#[test]
fn a_declared_timeout_bounds_a_request_alike_on_both_engines() {
    let provider = Provider::start(|_| Answer::Silence);
    let project = project(PROGRAM, "[http]\nallow = [\"api.example.com\"]\n");
    let both = run_on_both(project.path(), &provider, &[URL]);
    let context = "the built program, then the interpreter";

    assert_eq!(
        (both.built.succeeded, &both.built.printed, the_refusal(&both.built)),
        (both.interpreted.succeeded, &both.interpreted.printed, the_refusal(&both.interpreted)),
        "{context}: {:?} / {:?}",
        both.built,
        both.interpreted
    );
    assert!(!both.interpreted.succeeded, "{context}: a request that never answers fails the run");
    let refusal = the_refusal(&both.interpreted).unwrap_or_default();
    assert!(refusal.contains("declared timeout of 1s"), "{context}: {:?}", both.interpreted);
    assert_eq!(lines(&both.sent_by_built), lines(&both.sent_by_interpreter), "{context}: what each engine sent");
    assert_eq!(lines(&both.sent_by_interpreter), [format!("GET {URL} HTTP/1.1")], "{context}");

    // The declared second, not the connector's thirty, bounds each run. The
    // built program's first run included its build; this one reuses it.
    assert!(both.interpreter_took < Duration::from_secs(10), "the interpreter took {:?}", both.interpreter_took);
    let started = std::time::Instant::now();
    let again = run(project.path(), "native", &provider.proxy, &[URL]);
    let built_took = started.elapsed();
    assert!(!again.status.success(), "{context}");
    assert!(built_took < Duration::from_secs(10), "the built program took {built_took:?}");
}
