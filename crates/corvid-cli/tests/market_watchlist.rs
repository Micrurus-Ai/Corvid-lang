//! `examples/market_watchlist` does what its README says: it calls NumPy and
//! an outside price tool, every recording it makes replays with both gone,
//! a script, a TypeScript program and an assistant use one running server,
//! and one renamed field is caught in Corvid, Python and TypeScript.
//!
//! It needs Python with NumPy, mcp, mypy and pyright, and `tsc` and Node. Without them a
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
        "clients/assistant.py",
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
    assert_eq!(unknown, (422, serde_json::json!({"tag": "err", "err": "No prices for Nobody. Known: Acme, Globex, Initech."})));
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

/// What each client printed, once it ended well.
fn ran(command: &mut Command) -> String {
    let output = command.stdin(Stdio::null()).output().unwrap();
    assert!(output.status.success(), "{}", said(&output));
    said(&output)
}

/// Runs `clients/watch.ts` as a page's script would, in Node, which keeps no
/// cookies of its own.
const RUN_WATCH: &str = r#"import { CorvidClient } from "@corvid-lang/client";
import { watch } from "../watch";
declare const process: { env: Record<string, string>; argv: string[] };
const client = new CorvidClient({
  baseUrl: process.env.WATCHLIST_URL,
  headers: { cookie: process.env.COOKIE, "x-csrf-token": process.env.WATCHLIST_CSRF },
});
watch(client, process.argv[2]).then((line) => console.log(line), (error) => console.log("refused:", JSON.stringify(error.body)));
"#;

#[test]
fn a_script_a_typescript_program_and_an_assistant_share_one_running_app() {
    let (Some(python), Some(tsc)) = (python_with("numpy, mcp"), tsc()) else { return };
    if !Command::new("node").arg("--version").output().is_ok_and(|out| out.status.success()) {
        return missing::<()>("node").unwrap_or_default();
    }
    let dir = app(python);
    let root = dir.path();
    for step in [
        &["migrate", "plan"][..],
        &["migrate", "up"],
        &["generate", "sdk", "src/main.cor", "--language", "python", "--out", "clients"],
        &["contract", "ts-client", "src/main.cor", "--out", "clients/generated"],
    ] {
        ran(&mut corvid(root, step));
    }

    // The TypeScript program and the client it imports, as JavaScript.
    let generated = root.join("clients/generated");
    fs::write(generated.join("run.ts"), RUN_WATCH).unwrap();
    let package = root.join("node_modules/@corvid-lang/client");
    let library = serde_json::json!({
        "strict": true, "target": "es2022", "module": "commonjs", "moduleResolution": "bundler",
        "lib": ["es2023", "dom", "dom.iterable"], "types": [], "skipLibCheck": true,
    });
    let source = repository().join("sdk/typescript/client/src");
    let build = |name: &str, file: &Path, from: &Path, out: &Path| {
        let mut options = library.clone();
        options["rootDir"] = serde_json::json!(from);
        options["outDir"] = serde_json::json!(out);
        if name == "app" {
            options["paths"] = serde_json::json!({"@corvid-lang/client": [package.join("index.d.ts")]});
        } else {
            options["declaration"] = serde_json::json!(true);
        }
        let settings = root.join(format!("tsconfig.{name}.json"));
        fs::write(&settings, serde_json::json!({"compilerOptions": options, "files": [file]}).to_string()).unwrap();
        ran(Command::new(&tsc).arg("--project").arg(settings));
    };
    build("client", &source.join("index.ts"), &source, &package);
    build("app", &generated.join("run.ts"), &root.join("clients"), &root.join("js"));

    let (mut server, port) = serve_support::serve_on_its_own_port(&mut corvid(root, &["serve", "--dev-sign-in", "--listen", "127.0.0.1:0"]));
    let used = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (_, headers, _) =
            serve_support::request_as(port, "POST", "/auth/dev", "application/x-www-form-urlencoded", "name=ana&role=editor", &[]).unwrap();
        let ana = person(&headers);
        let cookies = ana[0].1.clone();
        let cookie = |name: &str| cookies.split("; ").find_map(|cookie| cookie.strip_prefix(&format!("{name}="))).unwrap().to_string();
        let ask = |method: &str, path: &str, body: serde_json::Value| {
            serve_support::request(port, method, path, &body.to_string(), &ana).map(|(status, _, body)| (status, body)).unwrap()
        };
        let page = || ask("GET", "/", serde_json::json!(null)).1.to_string();
        let client = |program: &str| {
            let mut command = Command::new(program);
            command.current_dir(root).env("WATCHLIST_URL", format!("http://127.0.0.1:{port}")).env("PYTHONIOENCODING", "utf-8");
            command
        };
        let script = |company: &str| {
            let mut command = client(python);
            command.args(["clients/watch.py", company]).env("WATCHLIST_SESSION", cookie("corvid_session")).env("WATCHLIST_CSRF", cookie("corvid_csrf"));
            command
        };
        let program = |company: &str| {
            let mut command = client("node");
            command.args(["js/generated/run.js", company]).env("COOKIE", &cookies).env("WATCHLIST_CSRF", cookie("corvid_csrf"));
            ran(&mut command)
        };

        // Each uses the same two actions, and meets the same rule.
        assert!(ran(&mut script("Acme")).contains("Watching Acme above 122.8"));
        assert!(program("Globex").contains("Watching Globex above 42.2"));
        assert_eq!(program("Acme").trim(), "Acme is already on the list.", "the script's company, refused to the program as the typed `Err`, not thrown");
        let again = script("Globex").output().unwrap();
        assert!(!again.status.success() && said(&again).contains("Globex is already on the list."), "{}", said(&again));

        // The assistant holds a grant, and asks the person before it adds one.
        let (status, grant) = ask("POST", "/__delegations", serde_json::json!({
            "label": "Desk assistant", "expires_in_secs": 3600,
            "actions": [{"action": "review_company", "mode": "allow"}, {"action": "watch_company", "mode": "confirm"}],
        }));
        assert_eq!(status, 201, "{grant}");
        let printed = ran(client(python).args(["clients/assistant.py", "Initech"]).env("WATCHLIST_GRANT", grant["token"].as_str().unwrap()));
        assert!(printed.contains("Offered: review_company, watch_company"), "{printed}");
        assert!(printed.contains("10.0") && printed.contains("confirmation_required"), "{printed}");
        assert!(!page().contains("Initech"), "nothing is added before the person says yes");

        let newest = || ask("GET", "/__activity", serde_json::json!(null)).1["activity"][0].clone();
        let waiting = newest();
        assert_eq!(waiting["requested_by"]["kind"], "assistant", "{waiting}");
        assert_eq!(waiting["assistant_said"], "Initech rose on each of the last five days.", "{waiting}");
        let confirm = printed.split('\'').find(|part| part.starts_with("/__confirmations/") && part.ends_with("/confirm"));
        let (status, added) = ask("POST", confirm.expect("a way to confirm"), serde_json::json!({}));
        assert_eq!(status, 200, "{added}");
        assert!(page().contains("Initech"), "the person said yes");
        let done = newest();
        assert_eq!((done["execution"]["status"].as_str(), done["cost_usd"].as_f64()), (Some("succeeded"), Some(0.0)), "no model was called: {done}");
    }));
    let _ = server.kill();
    let _ = server.wait();
    if let Err(panic) = used {
        std::panic::resume_unwind(panic);
    }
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
