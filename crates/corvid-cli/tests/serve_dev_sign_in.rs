//! `corvid serve --dev-sign-in` (market readiness, item 5): a program
//! with an `identity` block is served on this computer with no provider
//! credentials, and the local page gives the session a provider sign-in
//! gives. Each test starts a real server.

mod serve_support;

use serde_json::json;
use std::process::{Child, Command, Stdio};

const BOARD: &str = r#"identity workspace:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("project")
    roles:
        viewer: "board.view"
        editor: "board.view, board.edit"

action rename(card: Int, title: String) -> String requires permission("board.edit"):
    return title + " #" + card.to_string()
"#;

struct ServedApp {
    child: Child,
    port: u16,
    dir: tempfile::TempDir,
}

impl Drop for ServedApp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// `corvid serve` on `BOARD` with no provider credentials in its
/// environment and a durable state directory.
fn serve_command(dir: &tempfile::TempDir, listen: &str) -> Command {
    let src = dir.path().join("main.cor");
    std::fs::write(&src, BOARD).unwrap();
    std::fs::create_dir_all(dir.path().join("state")).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command
        .arg("serve")
        .arg(&src)
        .arg("--listen")
        .arg(listen)
        .env("CORVID_SERVE_DATA_DIR", dir.path().join("state"))
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .env_remove("CORVID_PUBLIC_URL")
        .current_dir(dir.path());
    command
}

fn serve_with_dev_sign_in() -> ServedApp {
    let dir = tempfile::tempdir().unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(serve_command(&dir, "127.0.0.1:0").arg("--dev-sign-in"));
    ServedApp { child, port, dir }
}

/// Sign `name` in on the page with `roles`, and return the headers a
/// browser would then send: the two cookies and the CSRF header.
fn sign_in(app: &ServedApp, name: &str, roles: &[&str]) -> Vec<(String, String)> {
    let mut form = format!("name={name}");
    for role in roles {
        form.push_str(&format!("&role={role}"));
    }
    let (status, headers, body) =
        serve_support::request_as(app.port, "POST", "/auth/dev", "application/x-www-form-urlencoded", &form, &[]).expect("the page answers");
    assert_eq!(status, 302, "{body}");
    // Over plain HTTP on this computer neither cookie is marked `Secure`:
    // Safari would not return one, and the person would be sent back to
    // sign in (found on macOS, 2026-12-15).
    for (_, value) in headers.iter().filter(|(name, _)| name == "set-cookie") {
        assert!(!value.split(';').any(|part| part.trim().eq_ignore_ascii_case("secure")), "a cookie Safari would not return: {value}");
    }
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
            .unwrap_or_else(|| panic!("a `{wanted}` cookie in {headers:?}"))
    };
    let (session, csrf) = (cookie("corvid_session"), cookie("corvid_csrf"));
    vec![("Cookie".to_string(), format!("corvid_session={session}; corvid_csrf={csrf}")), ("X-CSRF-Token".to_string(), csrf)]
}

fn rename(app: &ServedApp, headers: &[(String, String)]) -> (u16, serde_json::Value) {
    let body = json!({ "card": 7, "title": "Ship" }).to_string();
    let (status, _, reply) = serve_support::request(app.port, "POST", "/actions/rename", &body, headers).expect("the action answers");
    (status, reply)
}

/// The report: the app could not be served at all without Google
/// credentials. It still is not served by default, and the refusal now
/// says how to try it locally.
#[test]
fn without_the_flag_the_refusal_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = serve_command(&dir, "127.0.0.1:0").stdout(Stdio::null()).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID"), "{stderr}");
    assert!(stderr.contains("corvid serve --dev-sign-in"), "{stderr}");
}

/// With the flag the app is served with no credentials; the page lists
/// the program's roles, and a sign-in holds exactly the roles ticked.
#[test]
fn the_page_signs_a_local_user_in_with_the_roles_ticked() {
    let app = serve_with_dev_sign_in();

    let (status, _, page) = serve_support::request(app.port, "GET", "/auth/dev", "", &[]).expect("the page answers");
    let page = page.as_str().unwrap_or_default().to_string();
    assert_eq!(status, 200, "{page}");
    assert!(page.contains("Development sign-in") && page.contains("value=\"editor\"") && page.contains("value=\"viewer\""), "{page}");

    // The app's own sign-in link leads to the page.
    let (status, headers, _) = serve_support::request(app.port, "GET", "/auth/google/login", "", &[]).expect("login answers");
    assert_eq!(status, 302);
    assert!(headers.iter().any(|(name, value)| name == "location" && value == "/auth/dev"), "{headers:?}");

    // Nobody signed in: refused. An editor: the action runs.
    assert_eq!(rename(&app, &[]).0, 401);
    let editor = sign_in(&app, "ada", &["editor"]);
    let (status, reply) = rename(&app, &editor);
    assert_eq!((status, &reply), (200, &json!("Ship #7")), "{reply}");

    // A second person with a role that lacks the permission, and one
    // with no role, are signed in and refused by the action.
    assert_eq!(rename(&app, &sign_in(&app, "bob", &["viewer"])).0, 403);
    assert_eq!(rename(&app, &sign_in(&app, "cy", &[])).0, 403);

    // Signing the same name in again with fewer roles takes the rest away.
    assert_eq!(rename(&app, &sign_in(&app, "ada", &["viewer"])).0, 403);

    // The session is an ordinary one.
    let (status, _, session) = serve_support::request(app.port, "GET", "/auth/session", "", &sign_in(&app, "dee", &["editor"])).expect("session answers");
    assert_eq!(status, 200, "{session}");
    assert!(session.to_string().contains("dev:dee"), "{session}");
}

/// Signing in returns a person to the page they were sent from, by the
/// app's sign-in link and by the page reached directly alike; with no
/// page kept, to `/` as before. Until 2026-12-17 every sign-in ended on
/// `/` (market readiness, items 113 and 165).
#[test]
fn signing_in_returns_to_the_page_asked_for() {
    let app = serve_with_dev_sign_in();
    let kept = |headers: &[(String, String)]| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next().filter(|pair| pair.starts_with("corvid_return_to=")).map(str::to_string))
    };
    let signed_in_to = |cookie: Option<String>| {
        let headers: Vec<(String, String)> = cookie.into_iter().map(|pair| ("Cookie".to_string(), pair)).collect();
        let (status, answer, body) =
            serve_support::request_as(app.port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ada&role=editor", &headers).expect("the page answers");
        assert_eq!(status, 302, "{body}");
        answer.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone())
    };

    // The app's own sign-in link, sent from `/board?card=7`.
    let (status, headers, _) = serve_support::request(app.port, "GET", "/auth/google/login?next=%2Fboard%3Fcard%3D7", "", &[]).expect("login answers");
    assert_eq!(status, 302);
    assert!(headers.iter().any(|(name, value)| name == "location" && value == "/auth/dev"), "{headers:?}");
    let cookie = kept(&headers).expect("the page to return to is kept");
    assert_eq!(signed_in_to(Some(cookie)).as_deref(), Some("/board?card=7"));

    // The page reached directly with `next`.
    let (_, headers, _) = serve_support::request(app.port, "GET", "/auth/dev?next=%2Freports", "", &[]).expect("the page answers");
    assert_eq!(signed_in_to(kept(&headers)).as_deref(), Some("/reports"));

    // Another site is never kept, and nothing kept is `/`.
    let (_, headers, _) = serve_support::request(app.port, "GET", "/auth/google/login?next=https%3A%2F%2Fevil.example%2F", "", &[]).expect("login answers");
    assert_eq!(kept(&headers), None, "{headers:?}");
    assert_eq!(signed_in_to(None).as_deref(), Some("/"));
}

/// A development sign-in survives a restart when the server has a data
/// directory, so an approval that waits across a restart can be tried on
/// one's own computer. It is kept apart from real sign-ins: a server
/// started without the flag never reads it.
#[test]
fn a_development_sign_in_survives_a_restart_and_only_under_the_flag() {
    let mut app = serve_with_dev_sign_in();
    let editor = sign_in(&app, "ada", &["editor"]);
    assert_eq!(rename(&app, &editor).0, 200);

    // Restarted with the flag: the same person is still signed in.
    let _ = app.child.kill();
    let _ = app.child.wait();
    let (child, port) = serve_support::serve_on_its_own_port(serve_command(&app.dir, "127.0.0.1:0").arg("--dev-sign-in"));
    app.child = child;
    app.port = port;
    let who = |app: &ServedApp| serve_support::request(app.port, "GET", "/auth/session", "", &editor).expect("session answers");
    let (status, _, session) = who(&app);
    assert_eq!(status, 200, "{session}");
    assert!(session.to_string().contains("dev:ada"), "{session}");
    // A second person signs in after the restart and is told apart from
    // the first, as a reviewer of what the first asked for would be.
    assert_eq!(rename(&app, &sign_in(&app, "bob", &["editor"])).0, 200);

    // Restarted without it, as a real server would be: the development
    // user does not exist there, and the real store holds nobody.
    let _ = app.child.kill();
    let _ = app.child.wait();
    let (child, port) = serve_support::serve_on_its_own_port(
        serve_command(&app.dir, "127.0.0.1:0")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    );
    app.child = child;
    app.port = port;
    let (status, _, session) = who(&app);
    assert_eq!(status, 401, "a development session must mean nothing to a server started without the flag: {session}");
    assert_eq!(rename(&app, &editor).0, 401);
}

/// What a server started by `command` says as it starts about where
/// development users are kept, and what its page says. The warning is
/// printed after the line that names the port.
fn warning_and_page(command: &mut Command) -> (String, String) {
    use std::io::BufRead;
    let mut child = command.stdout(Stdio::piped()).spawn().expect("start corvid serve");
    let mut lines = std::io::BufReader::new(child.stdout.take().expect("serve's output")).lines();
    let mut port = None;
    let warning = loop {
        let line = lines.next().and_then(Result::ok).expect("serve prints the development sign-in warning");
        if let Some(address) = line.strip_prefix("corvid serve: listening on http://") {
            port = address.rsplit(':').next().and_then(|port| port.trim().parse::<u16>().ok());
        }
        if line.contains("development sign-in is on") {
            break line;
        }
    };
    std::thread::spawn(move || lines.for_each(drop));
    let page = serve_support::request(port.expect("the port, printed before the warning"), "GET", "/auth/dev", "", &[]);
    let _ = child.kill();
    let _ = child.wait();
    (warning, page.expect("the page answers").2.as_str().unwrap_or_default().to_string())
}

/// With a data directory the development users are in a file there and
/// survive a restart (the test above). The warning and the page said
/// "kept in memory only" and "nothing it creates is stored" all the same
/// (market readiness, item 211). Each now says which it is.
#[test]
fn the_warning_and_the_page_say_where_development_users_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (warning, page) = warning_and_page(serve_command(&dir, "127.0.0.1:0").arg("--dev-sign-in"));
    for said in [&warning, &page] {
        assert!(said.contains("dev-sign-in.sqlite and survive a restart"), "{said}");
        assert!(!said.contains("memory only") && !said.contains("nothing it creates is stored"), "{said}");
    }
    assert!(dir.path().join("state").join("dev-sign-in.sqlite").exists(), "the file the server names is the file it keeps them in");

    let dir = tempfile::tempdir().unwrap();
    let (warning, page) = warning_and_page(serve_command(&dir, "127.0.0.1:0").arg("--dev-sign-in").env_remove("CORVID_SERVE_DATA_DIR"));
    for said in [&warning, &page] {
        assert!(said.contains("kept in memory only"), "{said}");
        assert!(!said.contains("survive a restart") && !said.contains("nothing it creates is stored"), "{said}");
    }
    assert!(!dir.path().join("state").join("dev-sign-in.sqlite").exists());
}

/// `corvid serve --help` cannot know which, so it says both.
#[test]
fn the_help_says_both_places_development_users_may_be_kept() {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["serve", "--help"]).output().unwrap();
    let help = String::from_utf8_lossy(&output.stdout).split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(help.contains("in memory, or, with `CORVID_SERVE_DATA_DIR` set, in `dev-sign-in.sqlite` there, where they survive a restart"), "{help}");
    assert!(!help.contains("nothing the page creates is stored"), "{help}");
}

/// The page refuses what is not its own form, and what it makes never
/// reaches the store real sign-ins are kept in.
#[test]
fn the_page_refuses_other_sites_and_unknown_roles_and_keeps_out_of_the_real_store() {
    let app = serve_with_dev_sign_in();
    let post = |form: &str, headers: &[(String, String)]| {
        serve_support::request_as(app.port, "POST", "/auth/dev", "application/x-www-form-urlencoded", form, headers).expect("the page answers").0
    };
    // A form posted by another website open in the same browser.
    let elsewhere = vec![("Origin".to_string(), "https://evil.example.com".to_string())];
    assert_eq!(post("name=ada&role=editor", &elsewhere), 404);
    assert_eq!(serve_support::request(app.port, "GET", "/auth/dev", "", &elsewhere).expect("answers").0, 404);
    // A role the program does not declare, and a name that is not plain.
    assert_eq!(post("name=ada&role=owner", &[]), 400);
    assert_eq!(post("name=a%20b", &[]), 400);
    assert_eq!(post("role=editor", &[]), 400);

    // A real sign-in happened, and the durable store was never opened.
    let _ = sign_in(&app, "ada", &["editor"]);
    assert!(!app.dir.path().join("state").join("auth.sqlite").exists(), "a development user must not reach the durable store");
}

/// The flag is refused on an address other machines can reach, and with
/// a public URL that names another host.
#[test]
fn the_flag_is_refused_off_this_computer() {
    let dir = tempfile::tempdir().unwrap();
    let output = serve_command(&dir, "0.0.0.0:0").arg("--dev-sign-in").stdout(Stdio::null()).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("--dev-sign-in") && stderr.contains("other machines"), "{stderr}");

    let output = serve_command(&dir, "127.0.0.1:0")
        .arg("--dev-sign-in")
        .env("CORVID_PUBLIC_URL", "https://app.example.com")
        .stdout(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("CORVID_PUBLIC_URL"), "{stderr}");
}

/// Without the flag the page does not exist, whatever the address: a
/// server with real credentials answers 404 there.
#[test]
fn without_the_flag_the_page_is_not_served() {
    let dir = tempfile::tempdir().unwrap();
    let (child, port) = serve_support::serve_on_its_own_port(
        serve_command(&dir, "127.0.0.1:0")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_ID", "test-client-id")
            .env("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "test-client-secret")
            .env("CORVID_PUBLIC_URL", "http://127.0.0.1"),
    );
    let app = ServedApp { child, port, dir };
    assert_eq!(serve_support::request(app.port, "GET", "/auth/dev", "", &[]).expect("answers").0, 404);
    let status = serve_support::request_as(app.port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ada&role=editor", &[]).expect("answers").0;
    assert_eq!(status, 404);
}
