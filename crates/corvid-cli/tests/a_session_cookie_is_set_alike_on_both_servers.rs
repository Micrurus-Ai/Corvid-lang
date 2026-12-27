//! Both servers write the session cookie by one rule: over plain HTTP on
//! this computer it is not marked `Secure`, which Safari would never send
//! back, and the server says so as it starts; reached any other way it is
//! marked (`corvid_runtime::sign_in::plain_http_here`). A built server
//! marked it `Secure` everywhere, so signing in on a developer's own
//! computer appeared to do nothing (readiness 669).

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};

const BOARD: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("project")
    roles:
        editor: "board.edit"

action rename(card: Int, title: String) -> String requires permission("board.edit"):
    return title + " #" + card.to_string()
"#;

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// [`BOARD`] started with `--dev-sign-in`, `built` or under `corvid serve`,
/// with `public_url` as its public address when given.
fn board(dir: &Path, built: bool, public_url: Option<&str>) -> Command {
    std::fs::write(dir.join("main.cor"), BOARD).unwrap();
    std::fs::create_dir_all(dir.join("state")).unwrap();
    let mut command = if built {
        serve_support::built_server(dir)
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).current_dir(dir);
        command
    };
    command
        .arg("--dev-sign-in")
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .env_remove(corvid_runtime::sign_in::plain_http_here::SERVER_LISTEN_ENV)
        .env_remove(corvid_runtime::sign_in::dev::DEV_SIGN_IN_ENV);
    match public_url {
        Some(url) => command.env("CORVID_PUBLIC_URL", url),
        None => command.env_remove("CORVID_PUBLIC_URL"),
    };
    command
}

/// The `set-cookie` headers signing in and signing out answer, each with its
/// value taken out: what a browser is told to keep, and how.
fn cookies(port: u16) -> Vec<String> {
    let shape = |headers: &[(String, String)]| -> Vec<String> {
        let mut said: Vec<String> = headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .map(|(_, value)| {
                let mut parts = value.split(';').map(str::trim);
                let name = parts.next().unwrap_or_default().split('=').next().unwrap_or_default().to_string();
                std::iter::once(name).chain(parts.filter(|part| !part.starts_with("Max-Age") && !part.starts_with("Expires")).map(str::to_string)).collect::<Vec<_>>().join("; ")
            })
            .collect();
        said.sort();
        said
    };
    let (_, signed_in, _) = serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ada&role=editor", &[]).expect("the page answers");
    let session = signed_in
        .iter()
        .filter(|(name, _)| name == "set-cookie")
        .filter_map(|(_, value)| value.split(';').next())
        .collect::<Vec<_>>()
        .join("; ");
    let csrf = session.split("; ").find_map(|pair| pair.strip_prefix("corvid_csrf=")).unwrap_or_default().to_string();
    let headers = [("Cookie".to_string(), session), ("X-CSRF-Token".to_string(), csrf)];
    let (_, signed_out, _) = serve_support::request(port, "POST", "/auth/logout", "", &headers).expect("signing out answers");
    [shape(&signed_in), shape(&signed_out)].concat()
}

/// What each server says as it starts, and the cookies it sets.
fn started(built: bool, public_url: Option<&str>) -> (serve_support::Said, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let mut command = board(dir.path(), built, public_url);
    let (child, port, said) = serve_support::serve_on_its_own_port_saying(command.stdout(Stdio::piped()));
    let _server = Guard(child);
    let cookies = cookies(port);
    (said, cookies)
}

#[test]
fn over_plain_http_on_this_computer_neither_server_marks_the_cookie_secure() {
    let (served_said, served) = started(false, None);
    let (built_said, built) = started(true, None);
    let note = corvid_runtime::sign_in::plain_http_here::NOTE;
    assert!(served_said.contains(&format!("corvid serve: {note}")), "{served_said}");
    assert!(built_said.contains(&format!("corvid server: {note}")), "{built_said}");
    assert!(served.iter().any(|cookie| cookie.starts_with("corvid_session")), "{served:?}");
    assert!(served.iter().all(|cookie| !cookie.contains("Secure")), "{served:?}");
    assert_eq!(built, served, "the built server's cookies, then corvid serve's");
}

#[test]
fn behind_https_both_servers_mark_the_cookie_secure() {
    let url = "https://localhost:8443";
    let (served_said, served) = started(false, Some(url));
    let (built_said, built) = started(true, Some(url));
    let note = corvid_runtime::sign_in::plain_http_here::NOTE;
    assert!(!served_said.contains(note) && !built_said.contains(note), "{served_said}\n{built_said}");
    assert!(served.iter().filter(|cookie| cookie.starts_with("corvid_session")).all(|cookie| cookie.contains("Secure")), "{served:?}");
    assert_eq!(built, served, "the built server's cookies, then corvid serve's");
}
