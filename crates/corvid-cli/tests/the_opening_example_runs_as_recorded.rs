//! The session the playground shows beside its opening example is what
//! that example does.
//!
//! The playground checks a program and does not run it. Beside the
//! opening example it shows a short session: requests, and the replies
//! the program gave. This test makes a project from the example's source
//! exactly as the catalog holds it, serves it with the session's model
//! answers and no provider key, sends each request again and compares
//! every reply. A reply that differs fails here, so the page never shows
//! a run that did not happen.

mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};

use corvid_tour_catalog::{find_topic, recorded_session, RECORDED_SESSIONS};
use serde_json::Value;

fn corvid(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.current_dir(dir);
    for key in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_ANSWERS", "CORVID_MODEL"] {
        command.env_remove(key);
    }
    command
}

fn ran(dir: &Path, args: &[&str]) {
    let output = corvid(dir).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "corvid {}:\n{}{}",
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A project holding the topic's program and the session's model answers.
fn project(dir: &Path, name: &str) {
    let topic = find_topic(name).unwrap();
    let session = recorded_session(name).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("answers")).unwrap();
    std::fs::write(dir.join("src/main.cor"), topic.source).unwrap();
    std::fs::write(dir.join("corvid.toml"), "name = \"example\"\nversion = \"0.1.0\"\n\n[models]\nanswers = \"recorded\"\n").unwrap();
    for answer in session.answers {
        let answered: Value = serde_json::from_str(answer.answer).unwrap_or_else(|problem| panic!("the answer to `{}` is not JSON: {problem}", answer.prompt));
        let line = serde_json::json!({ "asked": answer.asked, "answer": answered });
        let path = dir.join("answers").join(format!("{}.jsonl", answer.prompt));
        let mut lines = std::fs::read_to_string(&path).unwrap_or_default();
        lines.push_str(&format!("{line}\n"));
        std::fs::write(path, lines).unwrap();
    }
}

/// Serve the topic's program and send the session's requests; each
/// reply's status and body, in order.
fn replies(name: &str) -> Vec<(u16, Value)> {
    let home = tempfile::tempdir().unwrap();
    project(home.path(), name);
    ran(home.path(), &["migrate", "plan"]);
    ran(home.path(), &["migrate", "up"]);
    let mut command = corvid(home.path());
    command.args(["serve", "--listen", "127.0.0.1:0"]).stderr(Stdio::null());
    let (mut child, port) = serve_support::serve_on_its_own_port(&mut command);
    let got = recorded_session(name)
        .unwrap()
        .steps
        .iter()
        .map(|step| {
            let (status, _, body) = serve_support::request(port, step.method, step.path, step.sends, &[]).unwrap_or_else(|| panic!("{} {} is answered", step.method, step.path));
            (status, body)
        })
        .collect();
    let _ = child.kill();
    let _ = child.wait();
    got
}

#[test]
fn every_recorded_session_is_what_its_example_does() {
    for (name, session) in RECORDED_SESSIONS {
        let got = replies(name);
        for (step, (status, body)) in session.steps.iter().zip(got) {
            let recorded: Value = serde_json::from_str(step.replies).unwrap_or_else(|problem| panic!("`{name}`: the reply to {} {} is not JSON: {problem}", step.method, step.path));
            assert_eq!(
                (status, &body),
                (step.status, &recorded),
                "`{name}`: {} {} {} replied {status} {body}, and the catalog shows {} {}",
                step.method,
                step.path,
                step.sends,
                step.status,
                step.replies
            );
        }
    }
}

/// The opening session shows a model's answer becoming rows: the cards
/// planned are counted in the reply, and they came from the recorded
/// answer, not from a model.
#[test]
fn the_opening_session_plans_from_its_recorded_answer() {
    let session = recorded_session("a-small-application").unwrap();
    let planned: Vec<Value> = serde_json::from_str(session.answers[0].answer).unwrap();
    let plan = session.steps.iter().find(|step| step.path == "/plan").expect("a step that plans");
    let added_before = session.steps.iter().take_while(|step| step.path != "/plan").filter(|step| step.method == "POST" && step.status == 200).count();
    assert_eq!(plan.replies, (planned.len() + added_before).to_string());
}
