//! The tour plays a topic through the REPL, so every topic whose program
//! compiles as a file must also play there, imports, annotations, actions
//! and all (first-hour audit stumbles 6, 7 and 8). The REPL compiles its
//! session as a file, and says when a demo's turn did not compile.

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
