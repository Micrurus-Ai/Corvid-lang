//! A public page knows who is signed in
//! (docs/proposals/a-public-page-knows-who-is-signed-in.md; market readiness
//! item 160). In a route that says `requires anyone`, `actor` is an
//! `Option<Actor>`: `Some(person)` when the request carries a valid
//! session, `None` when it carries none. A request that changes something
//! and carries a session must carry the CSRF token.

mod serve_support;

use serve_support::{seed_actor_with as seed_actor, CSRF_SECRET};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const SITE: &str = r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

traces: none

server site:
    route GET "/" -> html requires anyone:
        return match actor:
            Some(person) -> "Signed in as " + person.id
            None -> "Sign in"

    route POST "/visit" -> json String requires anyone:
        return match actor:
            Some(person) -> person.id
            None -> "nobody"
"#;

struct Served {
    child: Child,
    port: u16,
    _dir: tempfile::TempDir,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve(source: &str, seed: impl FnOnce(&Path)) -> Served {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("main.cor");
    let data = dir.path().join("state");
    std::fs::create_dir_all(&data).unwrap();
    seed(&data);
    std::fs::write(&src, source).unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(
        Command::new(env!("CARGO_BIN_EXE_corvid"))
            .arg("serve")
            .arg(&src)
            .arg("--listen")
            .arg("127.0.0.1:0")
            .env("CORVID_SERVE_DATA_DIR", &data)
            .env("CORVID_CSRF_SECRET", CSRF_SECRET)
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .current_dir(dir.path()),
    );
    Served { child, port, _dir: dir }
}

fn text(answer: &serde_json::Value) -> String {
    answer.as_str().map(str::to_string).unwrap_or_else(|| answer.to_string())
}

#[test]
fn a_public_page_says_who_is_signed_in_or_offers_to_sign_in() {
    let mut ana = Vec::new();
    let site = serve(SITE, |data| ana = seed_actor(data, "ana", None));

    let (status, _, page) = serve_support::request(site.port, "GET", "/", "", &[]).expect("answers");
    assert_eq!((status, text(&page)), (200, "Sign in".to_string()), "nobody is signed in");

    let (status, _, page) = serve_support::request(site.port, "GET", "/", "", &ana).expect("answers");
    assert_eq!((status, text(&page)), (200, "Signed in as ana".to_string()), "the page knows who is there");

    // A session that does not resolve is nobody, not a refusal: the page is public.
    let stale = vec![("Cookie".to_string(), "corvid_session=not-a-session".to_string())];
    let (status, _, page) = serve_support::request(site.port, "GET", "/", "", &stale).expect("answers");
    assert_eq!((status, text(&page)), (200, "Sign in".to_string()));
}

#[test]
fn a_changing_request_with_a_session_must_carry_its_token() {
    let mut ana = Vec::new();
    let site = serve(SITE, |data| ana = seed_actor(data, "ana", None));

    let (status, _, said) = serve_support::request(site.port, "POST", "/visit", "", &ana).expect("answers");
    assert_eq!((status, text(&said)), (200, "ana".to_string()), "with the token, the person is known");

    // The session cookie alone, as a page on another site could make a
    // browser send it: refused, never run as the person.
    let cookie_only: Vec<(String, String)> = ana.iter().filter(|(name, _)| name == "Cookie").cloned().collect();
    let (status, _, said) = serve_support::request(site.port, "POST", "/visit", "", &cookie_only).expect("answers");
    assert_eq!(status, 403, "{said}");

    let (status, _, said) = serve_support::request(site.port, "POST", "/visit", "", &[]).expect("answers");
    assert_eq!((status, text(&said)), (200, "nobody".to_string()), "nobody signed in needs no token");
}

fn corvid(dir: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).stdin(Stdio::null()).output().unwrap()
}

/// The page must handle nobody being signed in: `actor` is an `Option`
/// there, and using it as a person is refused when checked. A route that
/// says nothing about who may open it still has no `actor`, and is told
/// both ways to say so.
#[test]
fn the_checker_holds_the_page_to_handle_nobody_and_names_both_ways() {
    let dir = tempfile::tempdir().unwrap();
    let as_a_person = SITE.replace(
        "        return match actor:\n            Some(person) -> \"Signed in as \" + person.id\n            None -> \"Sign in\"",
        "        return \"Signed in as \" + actor.id",
    );
    std::fs::write(dir.path().join("person.cor"), &as_a_person).unwrap();
    let out = corvid(dir.path(), &["check", "person.cor"]);
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("Option"), "{said}");

    let no_line = SITE.replace("route GET \"/\" -> html requires anyone:", "route GET \"/\" -> html:");
    std::fs::write(dir.path().join("open.cor"), &no_line).unwrap();
    let out = corvid(dir.path(), &["check", "open.cor"]);
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && said.contains("E0342"), "{said}");
    assert!(said.contains("requires authenticated") && said.contains("requires anyone"), "both ways are named: {said}");
}

/// A route that lets anyone in and never reads `actor` is built as it was
/// before: its handler takes no `actor`, so a built server runs it.
#[test]
fn a_public_route_that_does_not_ask_who_is_signed_in_still_builds() {
    let dir = tempfile::tempdir().unwrap();
    let plain = "traces: none\n\nserver site:\n    route GET \"/\" -> html requires anyone:\n        return \"Welcome\"\n";
    std::fs::write(dir.path().join("plain.cor"), plain).unwrap();
    let out = corvid(dir.path(), &["build", "plain.cor", "--target=server"]);
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
}

/// A built server does not pass an optional person yet: it refuses the
/// route by name rather than run it wrongly.
#[test]
fn a_built_server_refuses_the_route_by_name_until_it_can_run_it() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("site.cor"), SITE).unwrap();
    let out = corvid(dir.path(), &["build", "site.cor", "--target=server"]);
    let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{said}");
    // Refused by name: native code does not hold an optional person yet,
    // and a route that reads `actor` without matching on it is refused
    // where the runner would read it.
    assert!(
        said.contains("`Option<Caller>`") || said.contains("`actor` in a route that `requires anyone`"),
        "{said}"
    );
    assert!(said.contains("corvid serve"), "it says what works instead: {said}");
}
