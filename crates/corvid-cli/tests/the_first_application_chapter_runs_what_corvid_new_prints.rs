//! The first-application chapter runs its program with the commands
//! `corvid new --web` prints as next steps.
//!
//! The chapter starts with `corvid new shelf --web`, which prints
//! `corvid test src/main.cor` and `corvid serve src/main.cor --listen
//! 127.0.0.1:8080`; the chapter then said `corvid test` and `corvid serve
//! --dev-sign-in`. A reader holding both could not tell whether they were
//! the same steps (market readiness item 212, from an AI tester).
//!
//! What `corvid new` prints is the one copy: the test runs it and holds the
//! chapter's "Run it" block to each line. The chapter may add to a line
//! (`--dev-sign-in`) and add lines of its own (`corvid migrate`).

use std::path::{Path, PathBuf};
use std::process::Command;

const CHAPTER: &str = "docs/book/21-your-first-app.md";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").to_path_buf()
}

/// The lines of the fenced block that follows the heading `heading`.
fn block_after(text: &str, heading: &str) -> Vec<String> {
    text.lines()
        .skip_while(|line| line.trim_end() != heading)
        .skip_while(|line| !line.starts_with("```"))
        .skip(1)
        .take_while(|line| !line.starts_with("```"))
        .map(|line| line.trim().to_string())
        .collect()
}

#[test]
fn the_chapter_runs_its_program_with_the_steps_corvid_new_prints() {
    let chapter = std::fs::read_to_string(repository().join(CHAPTER)).expect("the chapter");
    let start = block_after(&chapter, "## Start the project");
    assert_eq!(start, ["corvid new shelf --web", "cd shelf"], "{CHAPTER} starts the project another way");

    let home = tempfile::tempdir().unwrap();
    let made = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["new", "shelf", "--web"]).current_dir(home.path()).output().expect("corvid new runs");
    let said = String::from_utf8_lossy(&made.stdout);
    let printed: Vec<&str> = said.lines().skip_while(|line| line.trim() != "Next steps:").skip(1).map(str::trim).filter(|line| !line.is_empty()).collect();
    assert_eq!(printed.first(), Some(&"cd shelf"), "{said}");
    let steps = &printed[1..];
    assert!(steps.len() >= 3 && steps.iter().all(|step| step.starts_with("corvid ")), "the steps `corvid new --web` prints: {said}");

    let run = block_after(&chapter, "## Run it");
    for step in steps {
        assert!(
            run.iter().any(|line| line == step || line.starts_with(&format!("{step} "))),
            "`corvid new shelf --web` prints `{step}`, and the \"Run it\" block of {CHAPTER} runs none of its lines that way: {run:?}"
        );
    }
}
