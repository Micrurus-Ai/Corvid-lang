//! B43 SH-2a: `corvid ship --to fly` against a stand-in `flyctl` that
//! records each call and what it was sent on stdin. No test reaches a
//! real Fly account. Unix-only: the stand-in is a shell script.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const APP: &str = r#"type PaymentEvent:
    id: String

traces: none

server payments:
    route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return body.id
"#;

const SECRET_VALUE: &str = "whsec_corvid_fly_value_only_on_stdin";

struct Fixture {
    _dir: tempfile::TempDir,
    app: PathBuf,
    flyctl: PathBuf,
    log: PathBuf,
}

/// A stand-in flyctl: each call's arguments go to `calls.log`, its stdin
/// to `stdin.log`; `status` fails until `apps create` has run.
fn fixture(source: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("payments");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("src").join("main.cor"), source).unwrap();
    let log = dir.path().join("calls.log");
    let flyctl = dir.path().join("flyctl");
    std::fs::write(
        &flyctl,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{log}'\ncase \"$1\" in\n  status) [ -f '{created}' ] || exit 1 ;;\n  apps) touch '{created}' ;;\n  secrets) cat >> '{stdin}' ;;\nesac\nexit 0\n",
            log = log.display(),
            created = dir.path().join("created").display(),
            stdin = dir.path().join("stdin.log").display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&flyctl, std::fs::Permissions::from_mode(0o755)).unwrap();
    Fixture { _dir: dir, app, flyctl, log }
}

fn ship(fixture: &Fixture, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .arg("ship")
        .arg(&fixture.app)
        .args(args)
        .env("CORVID_FLYCTL", &fixture.flyctl)
        .env("STRIPE_WEBHOOK_SECRET", SECRET_VALUE)
        .env_remove("CORVID_ANSWERS")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn text(out: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn calls(fixture: &Fixture) -> String {
    std::fs::read_to_string(&fixture.log).unwrap_or_default()
}

fn sibling(fixture: &Fixture, name: &str) -> PathBuf {
    fixture.log.parent().unwrap().join(name)
}

#[test]
fn a_first_public_deploy_creates_stages_secrets_on_stdin_and_deploys() {
    let f = fixture(APP);
    let out = ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--access", "public", "--yes"], "");
    let all = text(&out);
    assert!(out.status.success(), "{all}");
    let calls = calls(&f);
    assert!(calls.contains("apps create pay-7f3a --yes"), "{calls}");
    assert!(calls.contains("secrets import --app pay-7f3a --stage"), "{calls}");
    assert!(calls.contains("deploy ") && calls.contains("--app pay-7f3a") && calls.contains("--remote-only"), "{calls}");
    assert!(!calls.contains("--no-public-ips"), "{calls}");
    let stdin = std::fs::read_to_string(sibling(&f, "stdin.log")).unwrap();
    assert_eq!(stdin, format!("STRIPE_WEBHOOK_SECRET={SECRET_VALUE}\n"));
    assert!(!calls.contains(SECRET_VALUE), "a secret reached flyctl's arguments:\n{calls}");
    assert!(!all.contains(SECRET_VALUE), "a secret reached the output:\n{all}");
    assert!(all.contains("Deployed: https://pay-7f3a.fly.dev"), "{all}");
    assert!(f.app.join("target/ship/fly.toml").is_file());
}

#[test]
fn a_private_deploy_allocates_no_public_ips() {
    let f = fixture(APP);
    let out = ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--access", "private", "--yes"], "");
    assert!(out.status.success(), "{}", text(&out));
    assert!(calls(&f).contains("--no-public-ips"), "{}", calls(&f));
    assert!(text(&out).contains("pay-7f3a.internal"), "{}", text(&out));
}

#[test]
fn a_later_deploy_reuses_the_recorded_name_and_access_and_creates_nothing() {
    let f = fixture(APP);
    assert!(ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--access", "private", "--yes"], "").status.success());
    std::fs::remove_file(&f.log).unwrap();
    let out = ship(&f, &["--to", "fly", "--yes"], "");
    assert!(out.status.success(), "{}", text(&out));
    let calls = calls(&f);
    assert!(!calls.contains("apps create"), "{calls}");
    assert!(calls.contains("--app pay-7f3a") && calls.contains("--no-public-ips"), "{calls}");
}

/// Who may reach the app, and its name, are never assumed; each refusal
/// comes before any fly command runs.
#[test]
fn a_first_deploy_without_access_or_name_is_refused_before_any_fly_call() {
    let f = fixture(APP);
    let out = ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--yes"], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("--access public") && text(&out).contains("--access private"), "{}", text(&out));
    let out = ship(&f, &["--to", "fly", "--access", "public", "--yes"], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("--name <app>"), "{}", text(&out));
    assert_eq!(calls(&f), "", "fly ran before a refusal");
}

#[test]
fn answering_no_deploys_nothing() {
    let f = fixture(APP);
    let out = ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--access", "public"], "n\n");
    assert!(!out.status.success());
    assert!(text(&out).contains("Continue? [y/N]") && text(&out).contains("Not deployed."), "{}", text(&out));
    assert_eq!(calls(&f), "");
}

#[test]
fn a_program_with_a_database_is_refused_until_storage_is_built() {
    let source = format!(
        "database notes:\n    engine: sqlite\n    location: \"notes.sqlite\"\n\ntable Note:\n    key id: Int\n    text: String\n\n{APP}"
    );
    let f = fixture(&source);
    let out = ship(&f, &["--to", "fly", "--name", "pay-7f3a", "--access", "public", "--yes"], "");
    assert!(!out.status.success());
    assert!(text(&out).contains("needs a Fly volume"), "{}", text(&out));
    assert_eq!(calls(&f), "");
}


