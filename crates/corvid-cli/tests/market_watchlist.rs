//! `examples/market_watchlist` does what its README says: it calls NumPy and
//! an outside price tool, every recording it makes replays with both gone,
//! and one renamed field is caught in Corvid, Python and TypeScript.
//!
//! It needs Python with NumPy, mypy and pyright, and `tsc`. Without them a
//! test prints that it was skipped, unless `CORVID_REQUIRE_WATCHLIST_TOOLS`
//! is set, as CI sets it.
mod serve_support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).unwrap().to_path_buf()
}

/// The Python on the PATH, when it has every module of `modules`.
fn python_with(modules: &str) -> Option<&'static str> {
    let found = ["python", "python3"].into_iter().find(|python| {
        Command::new(python).args(["-c", &format!("import {modules}")]).output().is_ok_and(|out| out.status.success())
    });
    found.or_else(|| missing(&format!("a Python with {modules}")))
}

fn tsc() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["tsc.cmd", "tsc.exe"] } else { &["tsc"] };
    let named = std::env::var_os("TSC").map(PathBuf::from);
    let on_path = || {
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path).flat_map(|dir| names.iter().map(move |name| dir.join(name))).find(|file| file.is_file())
    };
    named.or_else(on_path).or_else(|| missing("tsc"))
}

fn missing<T>(what: &str) -> Option<T> {
    assert!(std::env::var_os("CORVID_REQUIRE_WATCHLIST_TOOLS").is_none(), "{what} was not found on the PATH");
    eprintln!("skipping: {what} was not found on the PATH");
    None
}

/// A copy of the example, with only what is committed in it.
fn app(python: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let example = repository().join("examples/market_watchlist");
    for file in [
        "corvid.toml",
        "check_clients.py",
        "src/main.cor",
        "src/mcp/prices.cor",
        "python/crunch.py",
        "tools/price_server.py",
        "clients/watch.py",
        "clients/watch.ts",
    ] {
        let to = dir.path().join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        // One line ending, however this repository was checked out.
        fs::write(to, fs::read_to_string(example.join(file)).unwrap().replace("\r\n", "\n")).unwrap();
    }
    // Some systems have `python3` and no `python`.
    edit(&dir.path().join("corvid.toml"), |text| text.replace("[\"python\"", &format!("[\"{python}\"")));
    dir
}

fn edit(file: &Path, change: impl Fn(&str) -> String) {
    let before = fs::read_to_string(file).unwrap();
    fs::write(file, change(&before)).unwrap();
}

fn said(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn corvid(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(root).env_remove("PYTHONPATH").stdin(Stdio::null());
    command
}

/// `corvid` where there is no Python: a copy with no Python plugin beside
/// it, and a PATH that holds nothing.
fn corvid_without_python(alone: &Path, root: &Path, args: &[&str]) -> Command {
    let binary = alone.join(Path::new(env!("CARGO_BIN_EXE_corvid")).file_name().unwrap());
    if !binary.exists() {
        fs::copy(env!("CARGO_BIN_EXE_corvid"), &binary).unwrap();
    }
    let empty = alone.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let mut command = Command::new(binary);
    command.args(args).current_dir(root).env_clear().env("PATH", empty).stdin(Stdio::null());
    if let Some(windows) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", windows);
    }
    command
}

#[test]
fn every_recording_replays_without_python_or_the_price_tool() {
    let Some(python) = python_with("numpy") else { return };
    let dir = app(python);
    let root = dir.path();
    for step in [&["migrate", "plan"][..], &["migrate", "up"]] {
        let ran = corvid(root, step).output().unwrap();
        assert!(ran.status.success(), "{}", said(&ran));
    }

    let (mut server, port) = serve_support::serve_on_its_own_port(&mut corvid(root, &["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]));
    let refused = serve_support::request(port, "POST", "/actions/review_company", r#"{"company":"Acme"}"#, &[]);
    let signed_in = serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ana&role=editor", &[]);
    let person = signed_in.map(|(_, headers, _)| person(&headers)).unwrap_or_default();
    let ask = |action: &str, body: &str| serve_support::request(port, "POST", &format!("/actions/{action}"), body, &person).map(|(status, _, body)| (status, body));
    let answers = [
        ask("review_company", r#"{"company":"Acme"}"#),
        ask("review_company", r#"{"company":"Nobody"}"#),
        ask("watch_company", r#"{"company":"Acme","alert_above":130.0}"#),
        ask("watch_company", r#"{"company":"Acme","alert_above":1.0}"#),
    ];
    let page = serve_support::request(port, "GET", "/", "", &person);
    let _ = server.kill();
    let _ = server.wait();

    assert_eq!(refused.expect("an answer").0, 401, "no one is signed in");
    let [review, unknown, watched, again] = answers.map(|answer| answer.expect("an answer"));
    assert_eq!(review, (200, serde_json::json!({"tag": "ok", "ok": {"average": 122.8, "swing": 13.5}})));
    assert_eq!(unknown, (422, serde_json::json!({"tag": "err", "err": "No prices for Nobody. Known: Acme, Globex."})));
    assert_eq!((watched.0, &watched.1["ok"]["company"]), (200, &serde_json::json!("Acme")));
    assert_eq!(again, (422, serde_json::json!({"tag": "err", "err": "Acme is already on the list."})));
    assert!(page.expect("the page").2.to_string().contains("Acme"));

    fs::remove_dir_all(root.join("python")).unwrap();
    fs::remove_dir_all(root.join("tools")).unwrap();
    let alone = tempfile::tempdir().unwrap();
    // The place really has no Python: a program that calls it stops there.
    fs::write(alone.path().join("live.cor"), "import python \"math\" as m effects: pure:\n    fn gcd(a: Int, b: Int) -> Int\n\nagent main() -> Int:\n    return m.gcd(18, 12)\n").unwrap();
    let live = corvid_without_python(alone.path(), alone.path(), &["run", "live.cor"]).output().unwrap();
    assert!(!live.status.success(), "Python was found, so the replay below would prove nothing: {}", said(&live));
    // It stopped because Python is absent, not for some other reason: a
    // plugin that was found and would not load says something else.
    assert!(said(&live).contains("this program calls Python, and"), "it did not stop for want of Python: {}", said(&live));

    let mut replayed = Vec::new();
    for entry in fs::read_dir(root.join("runs")).unwrap() {
        let recording = entry.unwrap().path();
        if recording.extension().is_some_and(|extension| extension == "jsonl") {
            let ran = corvid_without_python(alone.path(), root, &["replay", recording.to_str().unwrap()]).output().unwrap();
            assert!(ran.status.success(), "{}: {}", recording.display(), said(&ran));
            replayed.push(said(&ran));
        }
    }
    for expected in ["Summary(average: 122.8, swing: 13.5)", "No prices for Nobody", "alert_above: 130.0", "Acme is already on the list."] {
        assert!(replayed.iter().any(|text| text.contains(expected)), "{expected} was not replayed: {replayed:#?}");
    }
}

/// The headers of the person who signed in.
fn person(headers: &[(String, String)]) -> Vec<(String, String)> {
    let cookies: Vec<&str> =
        headers.iter().filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie")).filter_map(|(_, value)| value.split(';').next()).collect();
    let csrf = cookies.iter().find_map(|cookie| cookie.strip_prefix("corvid_csrf=")).unwrap_or_default().to_string();
    vec![("Cookie".to_string(), cookies.join("; ")), ("X-CSRF-Token".to_string(), csrf)]
}

#[test]
fn one_renamed_field_is_caught_in_corvid_python_and_typescript() {
    let (Some(python), Some(tsc)) = (python_with("mypy, pyright"), tsc()) else { return };
    let dir = app(python);
    let root = dir.path();
    let check = || {
        let ran = Command::new(python)
            .arg("check_clients.py")
            .current_dir(root)
            .env("CORVID", env!("CARGO_BIN_EXE_corvid"))
            .env("TSC", &tsc)
            .env("CORVID_CLIENT", repository().join("sdk/typescript/client/src/index.ts"))
            .output()
            .unwrap();
        (ran.status.success(), said(&ran))
    };
    let main = root.join("src/main.cor");

    let (passed, text) = check();
    assert!(passed && text.contains("Every caller matches the app."), "{text}");

    // The field is renamed where it is declared.
    edit(&main, |text| text.replacen("    company: String where len_between(1, 80)\n    alert_above: Float\n\nidentity", "    company: String where len_between(1, 80)\n    alert_over: Float\n\nidentity", 1));
    let (passed, text) = check();
    assert!(!passed && text.contains("no field named `alert_above` on type `WatchRequest`"), "{text}");
    assert!(!text.contains("Writing the Python client"), "no client is written from a program with an error: {text}");

    // Then where Corvid said it was used, and the clients follow.
    edit(&main, |text| text.replace("request.alert_above", "request.alert_over"));
    let (passed, text) = check();
    assert!(!passed, "{text}");
    // What each checker printed, by its heading.
    let printed = |heading: &str| text.split("== ").find(|part| part.starts_with(heading)).unwrap_or_else(|| panic!("no {heading} in:\n{text}"));
    let line_of = |file: &str, used: &str| {
        let source = fs::read_to_string(root.join(file)).unwrap();
        source.lines().position(|line| line.contains(used)).unwrap_or_else(|| panic!("{file} has {used}")) + 1
    };
    for used in ["alert_above=review", "{request.alert_above}"] {
        let place = format!("watch.py:{}:", line_of("clients/watch.py", used));
        for checker in ["Python, with mypy", "Python, with pyright"] {
            assert!(printed(checker).contains(&place), "{checker} does not name {place}\n{text}");
        }
    }
    for used in ["alert_above: review", "{request.alert_above}"] {
        let place = format!("watch.ts({},", line_of("clients/watch.ts", used));
        assert!(printed("TypeScript, with tsc").contains(&place), "tsc does not name {place}\n{text}");
    }
}
