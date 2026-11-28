//! B43 SH-1: `corvid ship --plan` prints what a deploy needs, read from
//! the program, and refuses before publishing anything.

use std::path::{Path, PathBuf};
use std::process::Command;

const APP: &str = r#"type PaymentEvent:
    id: String

traces: none

server payments:
    route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return body.id
"#;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

fn app_dir(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("payments");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("src").join("main.cor"), source).unwrap();
    dir
}

fn plan(app: &Path, env: &[(&str, &str)]) -> (i32, String) {
    let mut command = Command::new(corvid_bin());
    command.args(["ship", "--plan"]).arg(app).env_remove("STRIPE_WEBHOOK_SECRET").env_remove("CORVID_ANSWERS");
    for (name, value) in env {
        command.env(name, value);
    }
    let out = command.output().unwrap();
    (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn a_secret_the_shell_does_not_hold_is_refused_by_name() {
    let dir = app_dir(APP);
    let (code, out) = plan(&dir.path().join("payments"), &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("NOT SET  STRIPE_WEBHOOK_SECRET  (verified route POST /webhooks/stripe)"), "{out}");
    assert!(out.contains("`STRIPE_WEBHOOK_SECRET` is not set in this shell"), "{out}");
    assert!(out.contains("nothing is deployed"), "{out}");
}

#[test]
fn with_every_secret_set_the_plan_is_ready_and_prints_no_value() {
    let dir = app_dir(APP);
    let value = "whsec_corvid_plan_value_never_printed";
    let (code, out) = plan(&dir.path().join("payments"), &[("STRIPE_WEBHOOK_SECRET", value)]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("set      STRIPE_WEBHOOK_SECRET"), "{out}");
    assert!(out.contains("Ready: nothing would stop this deploy."), "{out}");
    assert!(!out.contains(value), "a secret's value reached the plan:\n{out}");
}

/// A `corvid new` project answers from recorded answers; deploying it
/// would serve canned answers, so the plan refuses it.
#[test]
fn a_project_answering_from_recorded_answers_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let new = Command::new(corvid_bin()).args(["new", "notes"]).current_dir(dir.path()).output().unwrap();
    assert!(new.status.success(), "{}", String::from_utf8_lossy(&new.stderr));
    let (code, out) = plan(&dir.path().join("notes"), &[]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("serve canned answers"), "{out}");
}

#[test]
fn shipping_without_a_host_is_refused_and_points_at_the_plan() {
    let dir = app_dir(APP);
    let out = Command::new(corvid_bin()).arg("ship").arg(dir.path().join("payments")).output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "a usage error: {stderr}");
    assert!(stderr.contains("corvid ship --plan"), "{stderr}");
}
