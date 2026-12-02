//! The tour plays a topic through the REPL, so every topic whose program
//! compiles as a file must also play there, imports, annotations, actions
//! and all (first-hour audit stumbles 6, 7 and 8). The REPL compiles its
//! session as a file, and says when a demo's turn did not compile.

use std::path::PathBuf;
use std::process::Command;

fn play(topic: &str) -> String {
    play_typing(topic, "")
}

/// Play `topic`, then type `input` at the prompt it leaves.
fn play_typing(topic: &str, input: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_corvid")))
        .args(["tour", "--topic", topic])
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
}

#[test]
fn every_tour_topic_plays_to_the_end() {
    let broken: Vec<String> = corvid_tour_catalog::TOPICS
        .iter()
        .filter_map(|topic| {
            let out = play(topic.name);
            out.contains("did not load cleanly").then(|| format!("--- {} ---\n{out}", topic.name))
        })
        .collect();
    assert!(broken.is_empty(), "{} topic(s) stopped in the REPL:\n{}", broken.len(), broken.join("\n"));
}

/// A topic ends with what to try next, named from its own declarations,
/// and its card leaves the catalog's internal paths out (first-hour audit,
/// macOS stumble 14).
#[test]
fn a_topic_says_what_to_try_and_hides_internal_paths() {
    let topic = corvid_tour_catalog::TOPICS
        .iter()
        .find(|topic| topic.try_this.is_none() && topic.source.contains("
agent "))
        .expect("a topic with an agent and no written next step");
    let out = play(topic.name);
    assert!(out.contains("Try `:inspect "), "{out}");
    assert!(out.contains("`:cost "), "{out}");
    assert!(!out.contains("Roadmap:") && !out.contains("\nTest: "), "{out}");
    assert!(out.contains("Learn more: "), "{out}");
}

/// A topic's own next step does what it says: typed at the prompt the
/// demo leaves, its input makes the compiler answer with the code the
/// catalog names, and the card shows it in place of the generic line.
#[test]
fn each_written_next_step_makes_the_compiler_answer_as_promised() {
    let written: Vec<_> = corvid_tour_catalog::TOPICS.iter().filter(|topic| topic.try_this.is_some()).collect();
    assert!(written.len() >= 4, "the topics people meet first each have a written next step");
    for topic in written {
        let step = topic.try_this.as_ref().unwrap();
        let shown = play(topic.name);
        assert!(shown.contains(&format!("Try this. {}", step.says)) && shown.contains(step.input), "--- {} ---
{shown}", topic.name);
        assert!(!shown.contains("Try `:inspect"), "the written step replaces the generic line: {shown}");
        let out = play_typing(topic.name, &format!("{}
", step.input));
        let after = out.split_once("Ctrl-D leaves.").map_or(out.as_str(), |(_, rest)| rest);
        assert!(after.contains(&format!("[{}]", step.shows)), "--- {} typed its next step ---
{out}", topic.name);
    }
}
