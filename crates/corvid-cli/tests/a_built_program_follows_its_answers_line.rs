//! A project's `answers` line holds for what it builds.
//!
//! A new project says `answers = "recorded"`, so `corvid run` answers its AI
//! step from `answers/`. The program `corvid build` makes used to ask a live
//! model instead, unless whoever started it set `CORVID_RECORDED_ANSWERS_DIR`.
//! It now reads the `corvid.toml` placed beside it and the `answers/` placed
//! beside that, so the interpreter and the built program give the same
//! answer, `CORVID_ANSWERS=live` changes both alike, and recordings left
//! behind are refused by name, never replaced by a live model
//! (docs/proposals/a-built-program-follows-its-answers-line.md).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "GOOGLE_API_KEY"];

/// A hosted model with no key: a run that asks it fails, so a run that
/// answers proves it answered from the recordings.
const LIVE_MODEL: (&str, &str) = ("CORVID_MODEL", "claude-haiku-5-5");

fn clean(cmd: &mut Command, env: &[(&str, &str)]) -> Output {
    for key in PROVIDER_KEYS.iter().chain(["CORVID_ANSWERS", "CORVID_TEST_MOCK_LLM", "CORVID_MODEL", "CORVID_RECORDED_ANSWERS_DIR", "CORVID_UNRECORDED_MODEL", "CORVID_CONFIG"].iter()) {
        cmd.env_remove(key);
    }
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.output().unwrap()
}

fn corvid(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    clean(Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid"))).args(args).current_dir(dir), env)
}

fn binary(binary: &Path, started_in: &Path, env: &[(&str, &str)]) -> Output {
    clean(Command::new(binary).current_dir(started_in), env)
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

/// The line the starter prints with its model's answer.
fn summary(output: &Output) -> Option<String> {
    String::from_utf8_lossy(&output.stdout).lines().find(|line| line.starts_with("Summary:")).map(str::to_string)
}

#[test]
fn the_interpreter_and_the_built_program_answer_from_the_same_recordings() {
    let tmp = tempfile::tempdir().unwrap();
    let created = corvid(tmp.path(), &["new", "notes"], &[]);
    assert!(created.status.success(), "{}", text(&created));
    let project = tmp.path().join("notes");

    let interpreted = corvid(&project, &["run", "--target", "interp"], &[LIVE_MODEL]);
    assert!(interpreted.status.success(), "{}", text(&interpreted));
    let expected = summary(&interpreted).unwrap_or_else(|| panic!("the starter prints its answer: {}", text(&interpreted)));

    let build = corvid(&project, &["build"], &[]);
    assert!(build.status.success(), "{}", text(&build));
    assert!(text(&build).contains("placed answers"), "the build says it placed the recordings: {}", text(&build));
    let built = project.join("target/bin").join(if cfg!(windows) { "main.exe" } else { "main" });

    // Started somewhere else, with a live model named and no folder given:
    // it answers as its project said.
    let elsewhere = tempfile::tempdir().unwrap();
    let native = binary(&built, elsewhere.path(), &[LIVE_MODEL]);
    assert!(native.status.success(), "{}", text(&native));
    assert_eq!(summary(&native).as_deref(), Some(expected.as_str()), "the built program gives the interpreter's answer: {}", text(&native));

    // Chosen by name, a live model is asked on both, and with no key both
    // refuse.
    let live_interpreted = corvid(&project, &["run", "--target", "interp"], &[LIVE_MODEL, ("CORVID_ANSWERS", "live")]);
    let live_native = binary(&built, elsewhere.path(), &[LIVE_MODEL, ("CORVID_ANSWERS", "live")]);
    for (tier, run) in [("interpreter", &live_interpreted), ("built program", &live_native)] {
        assert!(!run.status.success() && summary(run).is_none(), "{tier} asked the live model: {}", text(run));
        assert!(text(run).contains("ANTHROPIC_API_KEY"), "{tier} names the key it needs: {}", text(run));
    }

    // Moved without its recordings, it refuses the question by name and
    // never asks the live model it was given.
    let moved = tempfile::tempdir().unwrap();
    let moved_binary = moved.path().join(built.file_name().unwrap());
    std::fs::copy(&built, &moved_binary).unwrap();
    std::fs::copy(built.with_file_name("corvid.toml"), moved.path().join("corvid.toml")).unwrap();
    let alone = binary(&moved_binary, elsewhere.path(), &[LIVE_MODEL]);
    let said = text(&alone);
    assert!(!alone.status.success() && summary(&alone).is_none(), "{said}");
    assert!(said.contains("no recorded answer") && said.contains(&moved.path().join("answers").display().to_string()), "it names where it looked: {said}");
}
