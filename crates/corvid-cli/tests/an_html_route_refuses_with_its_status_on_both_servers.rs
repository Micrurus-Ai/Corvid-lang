//! A route that answers a page refuses a request with a status of its own:
//! `return status 422 "<h1>Choose at most four seats</h1>"`
//! (docs/proposals/html-refusal-status.md, market readiness item 98). A
//! tester's refused form came back `200` with a notice, so a program
//! reading the status saw success.
//!
//! The same program runs under `corvid serve` and as a built server, and
//! both answer each request alike: four seats `200`, five seats `422`,
//! each as a page and never with a `Location`; requests in turn and at
//! once, so a status cannot pass from one request to another; a page that
//! moves the browser on stays a redirect, and one that refuses and moves
//! on is not sent (the compiler refuses `ui.redirect_page` written straight
//! after the number, so this one is held in a name first); a form that cannot be read is refused as before; a page
//! drawn with Corvid's look keeps it; and a refusal reached after an
//! approval carries its status in the approval's answer.

mod serve_support;

use std::process::{Child, Command};

const TICKETS: &str = r#"import "std:ui" as ui

type Booking:
    seats: Int

identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        helper: "tickets.use"
        manager: "approvals.decide"

traces: none

server tickets:
    route POST "/book" form Booking -> html:
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Seats available</h1>"

    route POST "/styled" form Booking -> html:
        if body.seats > 4:
            return status 422 ui.page("Too many seats", [ui.text("Choose at most four seats")])
        return ui.page("Booked", [ui.text("Seats available")])

    route POST "/moved" form Booking -> html:
        return ui.redirect_page("en", "Booked", "/book")

    route POST "/refused-and-moved" form Booking -> html:
        moved = ui.redirect_page("en", "Booked", "/book")
        return status 409 moved

    @approval(role: "manager", risk: "hold", data: "booking", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    route POST "/hold" body Booking -> html requires authenticated:
        approve HoldSeats(body.seats)
        if body.seats > 4:
            return status 422 "<h1>Choose at most four seats</h1>"
        return "<h1>Held</h1>"
"#;

const BROWSER: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

/// A server and its port; the server is stopped when this is dropped.
struct Running(Child, u16);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn settings(command: &mut Command, data: &std::path::Path) {
    command
        .env("CORVID_SERVE_DATA_DIR", data)
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
        .env("CORVID_PUBLIC_URL", "http://127.0.0.1")
        .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret");
}

/// `corvid serve` and the built server of the program, sharing the stores
/// under `data`.
fn both_servers(dir: &std::path::Path, data: &std::path::Path) -> (Running, Running) {
    let mut built = serve_support::built_server(dir);
    settings(&mut built, data);
    let (child, port) = serve_support::serve_on_its_own_port(&mut built);
    let built = Running(child, port);
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
    settings(&mut serve, data);
    let (child, port) = serve_support::serve_on_its_own_port(&mut serve);
    (Running(child, port), built)
}

/// What a server answered: its status, its media type, its `Location`,
/// and its body as text.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    status: u16,
    media_type: Option<String>,
    location: Option<String>,
    body: String,
}

fn post(port: u16, path: &str, form: &str, browser: bool) -> Answered {
    let headers = if browser {
        vec![("Accept".to_string(), BROWSER.to_string()), ("Referer".to_string(), "http://localhost/".to_string())]
    } else {
        Vec::new()
    };
    let (status, headers, body) =
        serve_support::request_as(port, "POST", path, "application/x-www-form-urlencoded", form, &headers).expect("the server answers");
    let header = |name: &str| headers.iter().find(|(header, _)| header == name).map(|(_, value)| value.clone());
    Answered {
        status,
        media_type: header("content-type").map(|value| value.split(';').next().unwrap_or_default().trim().to_string()),
        location: header("location"),
        body: body.as_str().map(str::to_string).unwrap_or_else(|| body.to_string()),
    }
}

fn seats(n: u32) -> String {
    format!("corvid_csrf=&seats={n}")
}

/// A page whose text has a source: a model wrote it, under an effect that
/// says so.
const SOURCED: &str = r#"effect retrieval:
    data: grounded

prompt explain(what: String) -> Grounded<String> uses retrieval:
    "Explain {what}"

traces: none

server pages:
    page language: "en"
    timeout: 30s

    route POST "/ok" -> html:
        return explain("seats")

    route POST "/no" -> html:
        return status 422 explain("seats")
"#;

/// A refusal page with a source is sent as a page, as the same page without
/// a status is. Under `corvid serve` it went out as `200` and JSON.
#[test]
fn a_refusal_page_with_a_source_is_still_a_page() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), SOURCED).unwrap();
    let mut serve = Command::new(env!("CARGO_BIN_EXE_corvid"));
    serve.args(["serve", "--for-tests", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir.path());
    for (server, mut command) in [("corvid serve", serve), ("the built server", serve_support::built_server(dir.path()))] {
        command
            .env("CORVID_MODEL", "test-model")
            .env("CORVID_TEST_MOCK_LLM", "1")
            .env("CORVID_TEST_MOCK_LLM_RESPONSE", "<h1>Choose at most four seats</h1>");
        let (child, port) = serve_support::serve_on_its_own_port(&mut command);
        let running = Running(child, port);
        for (path, status) in [("/ok", 200), ("/no", 422)] {
            let page = post(running.1, path, "", false);
            assert_eq!((page.status, page.media_type.as_deref()), (status, Some("text/html")), "{server} {path}: {page:?}");
            assert!(page.body.contains("<h1>Choose at most four seats</h1>") && !page.body.contains("sources"), "{server} {path}: {page:?}");
        }
    }
}

#[test]
fn both_servers_send_a_refusal_page_with_its_own_status() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), TICKETS).unwrap();
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    let hana = serve_support::seed_actor(&data, "hana", "helper");
    let mo = serve_support::seed_actor(&data, "mo", "manager");
    let (served, built) = both_servers(dir.path(), &data);

    // Four seats are booked and five refused, by a program and by a
    // browser, each as a page and never with somewhere to go next.
    for browser in [false, true] {
        for (count, status, page) in [(4, 200, "<h1>Seats available</h1>"), (5, 422, "<h1>Choose at most four seats</h1>")] {
            let from_serve = post(served.1, "/book", &seats(count), browser);
            assert_eq!(from_serve.status, status, "{count} seats: {from_serve:?}");
            assert_eq!(from_serve.media_type.as_deref(), Some("text/html"), "{from_serve:?}");
            assert_eq!(from_serve.location, None, "{from_serve:?}");
            assert!(from_serve.body.contains(page), "{from_serve:?}");
            let from_built = post(built.1, "/book", &seats(count), browser);
            assert_eq!(from_built, from_serve, "{count} seats: the two servers answer alike");
        }
    }

    // In turn and all at once: each request is answered with its own
    // status, never one another request returned.
    for running in [&served, &built] {
        let port = running.1;
        for count in [5, 4, 5, 4, 4, 5] {
            assert_eq!(post(port, "/book", &seats(count), false).status, if count > 4 { 422 } else { 200 });
        }
        let at_once: Vec<_> = (0..12u32)
            .map(|i| {
                let count = if i % 2 == 0 { 4 } else { 5 };
                std::thread::spawn(move || (count, post(port, "/book", &seats(count), false)))
            })
            .collect();
        for request in at_once {
            let (count, answered) = request.join().expect("the request thread ends");
            let (status, page) = if count > 4 { (422, "four seats") } else { (200, "Seats available") };
            assert_eq!(answered.status, status, "{count} seats at once: {answered:?}");
            assert!(answered.body.contains(page) && answered.location.is_none(), "{count} seats at once: {answered:?}");
        }
    }

    // A page drawn with Corvid's look keeps it when it refuses.
    let link = format!("href=\"{}\"", corvid_runtime::page_look::LOOK_PATH);
    let styled = post(served.1, "/styled", &seats(5), true);
    assert_eq!(styled.status, 422, "{styled:?}");
    assert!(styled.body.contains(&link) && styled.body.contains("Choose at most four seats"), "{styled:?}");
    assert_eq!(post(built.1, "/styled", &seats(5), true), styled, "the two servers draw the refusal alike");
    assert_eq!(post(served.1, "/styled", &seats(2), true).status, 200);

    // A page that moves the browser on is still a redirect; one that
    // refuses and moves on is not sent, and sends nowhere.
    for running in [&served, &built] {
        let moved = post(running.1, "/moved", &seats(2), false);
        assert_eq!((moved.status, moved.location.as_deref()), (303, Some("/book")), "{moved:?}");
        let both = post(running.1, "/refused-and-moved", &seats(2), false);
        assert_eq!(both.status, 500, "{both:?}");
        assert_eq!(both.location, None, "{both:?}");
        assert!(both.body.contains("This page could not be shown") && both.body.contains("status 409"), "{both:?}");
    }
    assert_eq!(post(built.1, "/refused-and-moved", &seats(2), false), post(served.1, "/refused-and-moved", &seats(2), false));

    // A form that cannot be read is refused before the handler runs, as
    // before.
    for browser in [false, true] {
        let from_serve = post(served.1, "/book", "corvid_csrf=&seats=many", browser);
        assert_eq!(from_serve.status, 400, "{from_serve:?}");
        assert_eq!(post(built.1, "/book", "corvid_csrf=&seats=many", browser), from_serve, "the two servers refuse the form alike");
    }

    // A refusal reached once a reviewer approves: the approval's answer
    // carries the page and the status it was returned with, and the
    // person who asked reads both.
    for running in [&served, &built] {
        for (count, refused) in [(5, Some(422u64)), (3, None)] {
            let (status, _, receipt) = serve_support::request(running.1, "POST", "/hold", &format!("{{\"seats\":{count}}}"), &hana).expect("the server answers");
            assert_eq!(status, 202, "{receipt}");
            let id = receipt["approval_id"].as_str().expect("an approval id").to_string();
            let (status, _, answer) = serve_support::request(running.1, "POST", &format!("/__approvals/{id}/approve"), "", &mo).expect("the server answers");
            assert_eq!(status, 200, "{answer}");
            assert_eq!(answer["status"], "approved", "{answer}");
            assert_eq!(answer["result_kind"], "page", "{answer}");
            assert_eq!(answer["result_status"].as_u64(), refused, "{count} seats: {answer}");
            let page = if refused.is_some() { "Choose at most four seats" } else { "Held" };
            assert!(answer["result"].as_str().is_some_and(|result| result.contains(page)), "{answer}");
            let (status, _, read) = serve_support::request(running.1, "GET", &format!("/__approvals/{id}"), "", &hana).expect("the server answers");
            assert_eq!(status, 200, "{read}");
            assert_eq!(read["result_status"].as_u64(), refused, "the person who asked reads it: {read}");
        }
    }
}
