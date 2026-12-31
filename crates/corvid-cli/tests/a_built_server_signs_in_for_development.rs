//! A built server started with `--dev-sign-in` offers the development
//! sign-in page `corvid serve --dev-sign-in` offers, from the same code
//! (`corvid_runtime::sign_in::dev`), on this computer only
//! (`docs/proposals/a-built-server-signs-in-for-development.md`).
//!
//! The same steps run against each server, each in a directory of its
//! own, and every status and body is compared, with the directory's path
//! taken out. Each test starts the real `corvid` and the server it builds.

mod serve_support;

use serde_json::{json, Value};
use std::path::Path;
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

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The command that starts [`BOARD`], `built` or under `corvid serve`, in
/// `dir`, with no provider credentials, listening on this computer.
fn board(dir: &Path, built: bool) -> Command {
    board_on(dir, built, "127.0.0.1:0")
}

/// [`board`], with `corvid serve` listening on `listen`; a built server
/// listens where `CORVID_HOST` says.
fn board_on(dir: &Path, built: bool, listen: &str) -> Command {
    program_on(dir, built, listen, BOARD)
}

/// [`board_on`], for the program `source`.
fn program_on(dir: &Path, built: bool, listen: &str, source: &str) -> Command {
    std::fs::write(dir.join("main.cor"), source).unwrap();
    std::fs::create_dir_all(dir.join("state")).unwrap();
    let mut command = if built {
        serve_support::built_server(dir)
    } else {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(["serve", "main.cor", "--listen", listen]).current_dir(dir);
        command
    };
    command
        .env("CORVID_SERVE_DATA_DIR", dir.join("state"))
        .env("CORVID_CSRF_SECRET", serve_support::CSRF_SECRET)
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_ID")
        .env_remove("CORVID_OAUTH_GOOGLE_CLIENT_SECRET")
        .env_remove("CORVID_PUBLIC_URL")
        .env_remove(corvid_runtime::sign_in::dev::DEV_SIGN_IN_ENV);
    command
}

/// `text` with the directory `dir` taken out, so two servers' answers can
/// be compared.
fn without(dir: &Path, text: &str) -> String {
    text.replace(&dir.display().to_string(), "<dir>")
}

/// The headers a browser sends once `name` is signed in on the page with
/// `roles`: the two cookies and the CSRF header. The answer to the sign-in
/// is kept in `steps`.
fn sign_in(port: u16, name: &str, roles: &[&str], steps: &mut Vec<(String, u16, Value)>) -> Vec<(String, String)> {
    let mut form = format!("name={name}");
    for role in roles {
        form.push_str(&format!("&role={role}"));
    }
    let (status, headers, body) =
        serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", &form, &[]).expect("the page answers");
    let location = headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
    steps.push((format!("sign in {name} {roles:?}"), status, json!({ "location": location, "body": body })));
    let cookie = |wanted: &str| {
        headers
            .iter()
            .filter(|(name, _)| name == "set-cookie")
            .find_map(|(_, value)| value.split(';').next()?.strip_prefix(&format!("{wanted}=")).map(str::to_string))
            .unwrap_or_default()
    };
    let (session, csrf) = (cookie("corvid_session"), cookie("corvid_csrf"));
    vec![("Cookie".to_string(), format!("corvid_session={session}; corvid_csrf={csrf}")), ("X-CSRF-Token".to_string(), csrf)]
}

/// What a server answers as people sign in on the page and call an action
/// that needs a permission.
fn steps(port: u16, dir: &Path) -> Vec<(String, u16, Value)> {
    let mut steps = Vec::new();
    let ask = |steps: &mut Vec<(String, u16, Value)>, step: &str, method: &str, path: &str, body: &str, headers: &[(String, String)]| {
        let (status, answer_headers, answer) = serve_support::request(port, method, path, body, headers).expect("the server answers");
        let location = answer_headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
        let answer = match answer {
            Value::String(text) => Value::String(without(dir, &text)),
            other => other,
        };
        steps.push((step.to_string(), status, json!({ "location": location, "body": answer })));
    };
    let rename = json!({ "card": 7, "title": "Ship" }).to_string();

    ask(&mut steps, "the page", "GET", "/auth/dev", "", &[]);
    ask(&mut steps, "the app's own sign-in link", "GET", "/auth/google/login", "", &[]);
    ask(&mut steps, "nobody signed in", "POST", "/actions/rename", &rename, &[]);
    let editor = sign_in(port, "ada", &["editor"], &mut steps);
    ask(&mut steps, "an editor", "POST", "/actions/rename", &rename, &editor);
    let viewer = sign_in(port, "bob", &["viewer"], &mut steps);
    ask(&mut steps, "a viewer", "POST", "/actions/rename", &rename, &viewer);
    ask(&mut steps, "the editor's session", "GET", "/auth/session", "", &editor);

    let elsewhere = [("Origin".to_string(), "https://evil.example.com".to_string())];
    ask(&mut steps, "the page from another site", "GET", "/auth/dev", "", &elsewhere);
    for (step, form) in [("an unknown role", "name=ada&role=owner"), ("a name that is not plain", "name=a%20b"), ("no name", "role=editor")] {
        let (status, _, body) =
            serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", form, &[]).expect("the page answers");
        steps.push((step.to_string(), status, body));
    }
    steps
}

/// The session's answer names the person and the moment they signed in;
/// the moment is taken out.
fn without_times(mut steps: Vec<(String, u16, Value)>) -> Vec<(String, u16, Value)> {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.retain(|key, _| !key.ends_with("_ms") && !key.ends_with("_at"));
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    steps.iter_mut().for_each(|(_, _, value)| strip(value));
    steps
}

#[test]
fn a_built_server_signs_people_in_for_development_as_corvid_serve_does() {
    let mut answered = Vec::new();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = serve_support::serve_on_its_own_port(board(dir.path(), built).arg("--dev-sign-in"));
        let _server = Guard(child);
        let steps = without_times(steps(port, dir.path()));
        // What each step must be, on both servers.
        let status = |name: &str| steps.iter().find(|(step, _, _)| step == name).map(|(_, status, _)| *status);
        assert_eq!(status("the page"), Some(200), "built: {built}: {steps:#?}");
        assert_eq!(status("the app's own sign-in link"), Some(302), "built: {built}: {steps:#?}");
        assert_eq!(status("nobody signed in"), Some(401), "built: {built}: {steps:#?}");
        assert_eq!(status("an editor"), Some(200), "built: {built}: {steps:#?}");
        assert_eq!(status("a viewer"), Some(403), "built: {built}: {steps:#?}");
        assert_eq!(status("the page from another site"), Some(404), "built: {built}: {steps:#?}");
        assert_eq!(status("an unknown role"), Some(400), "built: {built}: {steps:#?}");
        let page = steps[0].2["body"].as_str().unwrap_or_default();
        assert!(page.contains("Development sign-in") && page.contains("value=\"editor\"") && page.contains("served only by a server started with <code>--dev-sign-in</code>"), "{page}");
        assert!(steps.iter().any(|(step, _, value)| step == "the editor's session" && value.to_string().contains("dev:ada")), "{steps:#?}");
        answered.push(steps);
    }
    let (served, built) = (&answered[0], &answered[1]);
    for (served, built) in served.iter().zip(built) {
        assert_eq!(built, served, "the built server answered `{}` otherwise", served.0);
    }
    assert_eq!(served.len(), built.len());
}

/// What a server says as it starts with the flag: the warning, after the
/// line that says where it listens.
#[test]
fn a_built_server_warns_as_it_starts_that_anyone_can_sign_in() {
    use std::io::BufRead;
    let dir = tempfile::tempdir().unwrap();
    let mut child = board(dir.path(), true).arg("--dev-sign-in").stdout(Stdio::piped()).spawn().expect("start the built server");
    let lines = std::io::BufReader::new(child.stdout.take().expect("its output")).lines();
    let warning = lines.map_while(Result::ok).find(|line| line.contains("development sign-in is on"));
    let _ = child.kill();
    let _ = child.wait();
    let warning = warning.expect("the server warns that development sign-in is on");
    assert!(warning.starts_with("corvid server: WARNING: development sign-in is on. Anyone who can open http://127.0.0.1:"), "{warning}");
    assert!(warning.contains("dev-sign-in.sqlite and survive a restart"), "{warning}");
}

/// A server told to keep nothing (`CORVID_SERVE_STATE=memory`) says on
/// its page and as it starts that the users and sessions the page makes
/// end when it stops. The built server keeps them in a file while it runs,
/// in a directory it removes when it stops, and its page once named that
/// file and said they survive a restart.
#[test]
fn a_server_that_keeps_nothing_says_its_sign_ins_end_when_it_stops() {
    let in_memory = corvid_runtime::sign_in::dev::kept_where(None);
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut command = board(dir.path(), built);
        command.arg("--dev-sign-in").env_remove("CORVID_SERVE_DATA_DIR").env("CORVID_SERVE_STATE", "memory");
        let (child, port, said) = serve_support::serve_on_its_own_port_saying(&mut command);
        let _server = Guard(child);
        let (status, _, page) = serve_support::request(port, "GET", "/auth/dev", "", &[("Accept".to_string(), "text/html".to_string())]).expect("the page answers");
        assert_eq!(status, 200, "built: {built}: {page:?}");
        let page = page.as_str().map(str::to_string).unwrap_or_else(|| page.to_string());
        assert!(page.contains(&in_memory), "built: {built}: the page says they end when the server stops: {page}");
        assert!(!page.contains("survive a restart"), "built: {built}: {page}");
        // The warning follows the line that says where it listens.
        let warned = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !said.contains("development sign-in is on") && std::time::Instant::now() < warned {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(said.contains(&in_memory), "built: {built}: the warning says they end when the server stops");
        assert!(!said.contains("survive a restart"), "built: {built}");
    }
}

/// The flag is refused on an address other machines can reach, and with a
/// public URL that names another host, in `corvid serve`'s words.
#[test]
fn a_built_server_refuses_the_flag_off_this_computer_as_corvid_serve_does() {
    let refused = |command: &mut Command| {
        let output = command.stdout(Stdio::null()).output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).to_string();
        assert_eq!(output.status.code(), Some(1), "{said}");
        said
    };
    let dir = tempfile::tempdir().unwrap();
    let served = refused(board_on(dir.path(), false, "0.0.0.0:0").arg("--dev-sign-in"));
    let built = refused(board(dir.path(), true).arg("--dev-sign-in").env("CORVID_HOST", "0.0.0.0"));
    let sentence = corvid_runtime::sign_in::dev::refusal("0.0.0.0:0", None).unwrap();
    assert!(served.contains(&sentence), "{served}");
    assert!(built.contains(&sentence), "{built}");

    // A name is judged as a number is: this machine's own name is how
    // others on its network reach it. It once turned the page on for them.
    let name = String::from_utf8(Command::new("hostname").output().expect("this machine's name").stdout).unwrap().trim().to_string();
    if std::net::ToSocketAddrs::to_socket_addrs(&format!("{name}:0")).is_ok() {
        let built = refused(board(dir.path(), true).arg("--dev-sign-in").env("CORVID_HOST", &name));
        assert!(built.contains("signs anyone in as any role") && built.contains(&name), "{built}");
    } else {
        eprintln!("skipped: `{name}`, this machine's name, has no address here");
    }

    let url = "https://app.example.com";
    let sentence = corvid_runtime::sign_in::dev::refusal("127.0.0.1:0", Some(url)).unwrap();
    let served = refused(board(dir.path(), false).arg("--dev-sign-in").env("CORVID_PUBLIC_URL", url));
    let built = refused(board(dir.path(), true).arg("--dev-sign-in").env("CORVID_PUBLIC_URL", url));
    assert!(served.contains(&sentence), "{served}");
    assert!(built.contains(&sentence), "{built}");
}

/// Only the flag turns the page on. A server started without it, with the
/// variable a built server hands its runners left in its environment,
/// still needs the provider's credentials, and refuses to start without
/// them.
#[test]
fn a_value_left_in_the_environment_never_turns_the_page_on() {
    let dir = tempfile::tempdir().unwrap();
    let output = board(dir.path(), true)
        .env(corvid_runtime::sign_in::dev::DEV_SIGN_IN_ENV, "1")
        .stdout(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID"), "{said}");
}

/// A built server takes one argument. Any other stops it, naming the
/// argument, so `--dev-signin` typed wrong is not a server that quietly
/// has no page. Until 2026-12-21 a built server took any argument without
/// a word.
#[test]
fn a_built_server_refuses_an_argument_it_does_not_take() {
    let dir = tempfile::tempdir().unwrap();
    let output = board(dir.path(), true).arg("--dev-signin").stdout(Stdio::null()).output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{said}");
    assert!(said.contains("this server does not take `--dev-signin`") && said.contains("`--dev-sign-in`"), "{said}");
}

/// Under the flag, `/readyz` checks the store people are signed in to,
/// `dev-sign-in.sqlite`, and leaves the store real sign-ins are kept in
/// alone. A built server's probe once opened `auth.sqlite`, creating it
/// empty, and answered for a store it does not use.
#[test]
fn readiness_under_dev_sign_in_checks_the_store_people_are_signed_in_to_on_both_servers() {
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = serve_support::serve_on_its_own_port(board(dir.path(), built).arg("--dev-sign-in"));
        let _server = Guard(child);
        let (status, _, body) = serve_support::request(port, "GET", "/readyz", "", &[]).expect("the server answers");
        assert_eq!(status, 200, "built: {built}: {body}");
        let state = dir.path().join("state");
        assert!(!corvid_runtime::route_policy::auth_store_in(&state).exists(), "built: {built}: /readyz created the store real sign-ins are kept in");
        assert!(corvid_runtime::route_policy::dev_sign_in_store_in(&state).exists(), "built: {built}: no development store was opened");
    }
}

/// A sign-in path with a trailing slash or an empty segment is another
/// path, on both servers, as every route's is: it reaches no sign-in
/// route. Until 2026-12-21 a built server trimmed the slashes, so
/// `/auth/session/` and `/auth//login` reached sign-in there and nowhere
/// under `corvid serve`.
#[test]
fn a_sign_in_path_with_a_stray_slash_reaches_no_sign_in_route_on_either_server() {
    let paths = ["/auth/session/", "/auth//login", "/auth/dev/", "/auth/google/login/", "/auth/google//callback", "//auth/session"];
    let mut answered = Vec::new();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (child, port) = serve_support::serve_on_its_own_port(board(dir.path(), built).arg("--dev-sign-in"));
        let _server = Guard(child);
        let answers: Vec<(&str, u16)> = paths
            .iter()
            .map(|path| (*path, serve_support::request(port, "GET", path, "", &[]).expect("the server answers").0))
            .collect();
        // The same paths without the stray slash reach sign-in.
        assert_ne!(serve_support::request(port, "GET", "/auth/session", "", &[]).expect("answers").0, 404, "built: {built}");
        for (path, status) in &answers {
            assert_eq!(*status, 404, "built: {built}: {path} reached something");
        }
        answered.push(answers);
    }
    assert_eq!(answered[0], answered[1]);
}

/// [`BOARD`] with a page that needs a permission, for what a browser is
/// answered.
const LEDGER: &str = r#"traces: none

server board:
    route GET "/ledger" -> html requires permission("board.edit"):
        return "<h1>Ledger</h1>"
"#;

/// The links on a page, in order.
fn links(page: &str) -> Vec<String> {
    page.split("href=\"").skip(1).filter_map(|rest| rest.split('"').next()).map(|href| href.replace("&amp;", "&")).collect()
}

/// A browser that is not signed in, or not allowed, is sent to sign in on a
/// built server as under `corvid serve`: the page it asked for goes to the
/// development sign-in page (readiness 659). The built server answered
/// `401` with a page that offered only "Back".
#[test]
fn a_browser_is_sent_to_sign_in_alike_on_both_servers() {
    let mut answered = Vec::new();
    for built in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let mut command = program_on(dir.path(), built, "127.0.0.1:0", &format!("{BOARD}\n{LEDGER}"));
        let (child, port) = serve_support::serve_on_its_own_port(command.arg("--dev-sign-in"));
        let _server = Guard(child);
        let browser = [("Accept".to_string(), "text/html".to_string())];
        let mut steps: Vec<(String, u16, Option<String>, Vec<String>)> = Vec::new();
        let mut ask = |step: &str, method: &str, path: &str, content_type: &str, body: &str, headers: &[(String, String)]| {
            let (status, answer_headers, answer) = serve_support::request_as(port, method, path, content_type, body, headers).expect("the server answers");
            let location = answer_headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
            steps.push((step.to_string(), status, location, links(answer.as_str().unwrap_or_default())));
        };
        ask("a page, signed out", "GET", "/ledger", "application/json", "", &browser);
        ask("a form, signed out", "POST", "/actions/rename", "application/x-www-form-urlencoded", "card=7&title=Ship", &browser);
        ask("the approvals page, signed out", "GET", "/__approvals", "application/json", "", &browser);
        let mut signed = Vec::new();
        let viewer = sign_in(port, "bob", &["viewer"], &mut signed);
        ask("a page, not allowed", "GET", "/ledger", "application/json", "", &[viewer, browser.to_vec()].concat());
        // What `corvid serve` answers, which both must.
        assert_eq!(steps[0].1, 303, "built: {built}: {steps:#?}");
        assert_eq!(steps[0].2.as_deref(), Some("/auth/dev?next=%2Fledger"), "built: {built}: {steps:#?}");
        assert!(steps[1].3.iter().any(|link| link.starts_with("/auth/dev")), "a refused form offers sign-in: built: {built}: {steps:#?}");
        assert!(steps[2].2.as_deref().is_some_and(|to| to.starts_with("/auth/dev")) || steps[2].3.iter().any(|link| link.starts_with("/auth/dev")), "the approvals page offers sign-in: built: {built}: {steps:#?}");
        assert!(steps[3].3.iter().any(|link| link.starts_with("/auth/dev")), "a person not allowed may sign in as someone else: built: {built}: {steps:#?}");
        answered.push(steps);
    }
    assert_eq!(answered[1], answered[0], "the built server, then corvid serve");
}
