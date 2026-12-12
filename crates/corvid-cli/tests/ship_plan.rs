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

/// Recorded answers matter to a deploy only when the program asks a model:
/// a program that calls none is not refused for them, and the starter
/// that calls no model (`board`) does not write them at all (Mac
/// first-hour audit, stumble 15).
#[test]
fn recorded_answers_are_refused_only_for_a_program_that_calls_a_model() {
    let dir = app_dir(APP);
    let app = dir.path().join("payments");
    std::fs::write(app.join("corvid.toml"), "name = \"payments\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    std::fs::create_dir_all(app.join("answers")).unwrap();
    let (_, out) = plan(&app, &[("STRIPE_WEBHOOK_SECRET", "whsec_x")]);
    assert!(!out.contains("canned answers"), "{out}");
    assert!(out.contains("the app calls no model"), "{out}");

    // A program that calls a model: the route asks it.
    let asks = format!("prompt label(text: String) -> String:\n    \"Label {{text}}\"\n\n{APP}").replace("return body.id", "return label(body.id)");
    std::fs::write(app.join("src").join("main.cor"), asks).unwrap();
    let (code, out) = plan(&app, &[("STRIPE_WEBHOOK_SECRET", "whsec_x")]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("canned answers"), "{out}");
}

/// Each starter keeps the recorded answers its own program asks for, and
/// no other's: the board plans a goal into cards, and the web starter's
/// page has the plain starter's AI step (first run without an API key,
/// F3b).
#[test]
fn a_starter_keeps_the_recorded_answers_its_own_program_asks_for() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&["new", "board"][..], &["new", "site", "--web"][..]] {
        let out = Command::new(corvid_bin()).args(args).current_dir(dir.path()).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }
    let board = dir.path().join("board");
    assert!(board.join("answers").join("plan.jsonl").is_file());
    assert!(!board.join("answers").join("summarize.jsonl").exists());
    let config = std::fs::read_to_string(board.join("corvid.toml")).unwrap();
    assert!(config.contains("[models]") && config.contains("answers = \"recorded\"") && config.contains("[http]"), "{config}");

    let site = dir.path().join("site");
    assert!(site.join("answers").join("summarize.jsonl").is_file());
    let config = std::fs::read_to_string(site.join("corvid.toml")).unwrap();
    assert!(config.contains("answers = \"recorded\"") && config.contains("[http]"), "{config}");
}

/// A declared model's provider key is part of the plan (SH-1d): unset, the
/// deploy is refused naming the key and the model that needs it; set, the
/// plan is ready and prints only that it is set.
#[test]
fn a_declared_models_key_is_planned_and_refused_when_unset() {
    let source = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                  prompt brief(notes: String) -> String:\n    route:\n        _ -> fast\n    \"Summarize: {notes}\"\n\n\
                  agent main() -> String:\n    return brief(\"milk\")\n";
    let dir = app_dir(source);
    let app = dir.path().join("payments");
    let unset = Command::new(corvid_bin())
        .args(["ship", "--plan"])
        .arg(&app)
        .env_remove("OPENAI_API_KEY")
        .env_remove("CORVID_ANSWERS")
        .output()
        .unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&unset.stdout), String::from_utf8_lossy(&unset.stderr));
    assert_eq!(unset.status.code(), Some(1), "{out}");
    assert!(out.contains("NOT SET  OPENAI_API_KEY  (model `fast`'s OpenAI key)"), "{out}");
    assert!(out.contains("`OPENAI_API_KEY` is not set in this shell"), "{out}");

    let set = Command::new(corvid_bin())
        .args(["ship", "--plan"])
        .arg(&app)
        .env("OPENAI_API_KEY", "sk-test-value")
        .env_remove("CORVID_ANSWERS")
        .output()
        .unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&set.stdout), String::from_utf8_lossy(&set.stderr));
    assert_eq!(set.status.code(), Some(0), "{out}");
    assert!(out.contains("set      OPENAI_API_KEY  (model `fast`'s OpenAI key)"), "{out}");
    assert!(!out.contains("sk-test-value"), "the key's value is never printed: {out}");
}
