//! Every place that tells a new user to make their first project uses
//! one name.
//!
//! The README said `corvid new hello`, the installers and the book's
//! first chapters said `corvid new hello-corvid`, and `corvid doctor` said
//! `corvid new notes` (market readiness item 127, from the second AI
//! tester). A person following the install output and then the README
//! could not tell whether these were the same step.
//!
//! The README's install line is the one copy of the name: the test reads
//! it there and holds the installers, the book's install and quickstart
//! chapters and `corvid doctor` to it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").to_path_buf()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(repository().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The name after the first `corvid new ` in `text`.
fn first_project_named(text: &str) -> Option<&str> {
    let rest = text.split_once("corvid new ")?.1;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_')).unwrap_or(rest.len());
    Some(&rest[..end])
}

#[test]
fn the_installers_the_book_and_doctor_use_the_readmes_name() {
    let readme = read("README.md");
    let line = readme
        .lines()
        .find(|line| line.starts_with("corvid new ") && line.ends_with("&& corvid run"))
        .expect("the README's install section ends with `corvid new <name> && cd <name> && corvid run`");
    let name = first_project_named(line).expect("a name");
    assert_eq!(line, format!("corvid new {name} && cd {name} && corvid run"));

    for path in ["install/install.sh", "install/install.ps1", "docs/book/01-install.md", "docs/book/02-quickstart.md"] {
        let text = read(path);
        assert_eq!(first_project_named(&text), Some(name), "{path} names the first project differently from the README");
        assert!(text.contains(&format!("cd {name}")), "{path} enters `{name}`");
    }

    let home = tempfile::tempdir().unwrap();
    let doctor = Command::new(env!("CARGO_BIN_EXE_corvid")).arg("doctor").current_dir(home.path()).output().expect("corvid doctor runs");
    let said = String::from_utf8_lossy(&doctor.stdout);
    assert!(
        said.contains(&format!("`corvid new {name} && cd {name} && corvid run`")),
        "corvid doctor names the first project differently from the README:\n{said}"
    );
}
