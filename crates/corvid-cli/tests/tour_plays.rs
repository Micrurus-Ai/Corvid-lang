//! The tour plays a topic through the REPL, so a topic whose program
//! compiles as a file must also play there. These topics hold actions with
//! a `by: Caller` parameter, `identity` and `action` declarations, which the
//! REPL used to refuse or mistype (first-hour audit stumbles 6 and 7).

use std::path::PathBuf;
use std::process::Command;

fn play(topic: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .args(["tour", "--topic", topic])
        .current_dir(dir.path())
        .output()
        .unwrap();
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

fn assert_plays_cleanly(topic: &str) {
    let out = play(topic);
    // The REPL's refusals, not the word "error", which a topic's own text may use.
    for refusal in ["unexpected token", "undefined name", "invalid form", "imports are not supported"] {
        assert!(!out.contains(refusal), "`corvid tour --topic {topic}` stopped with `{refusal}`:\n{out}");
    }
}

#[test]
fn the_shared_actions_tour_plays_to_the_end() {
    assert_plays_cleanly("shared-actions");
}

#[test]
fn the_compiler_questions_tour_plays_to_the_end() {
    assert_plays_cleanly("compiler-questions");
}

/// A topic whose agents carry `@` annotations: each annotation line joins
/// the declaration below it instead of reaching the REPL alone.
#[test]
fn tours_with_annotated_agents_play_to_the_end() {
    for topic in ["dimensional-effects", "provenance-propagation", "cost-budgets", "confidence-gates", "replay-receipts", "replay-quarantine", "adversarial-tests"] {
        assert_plays_cleanly(topic);
    }
}
