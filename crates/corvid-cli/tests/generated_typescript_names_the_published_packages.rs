//! The TypeScript that `corvid` writes imports the packages under
//! `sdk/typescript` by the names they are published under. A name that
//! differs cannot be installed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn published(package: &str) -> String {
    let manifest = fs::read_to_string(repository().join("sdk/typescript").join(package).join("package.json")).unwrap();
    serde_json::from_str::<serde_json::Value>(&manifest).unwrap()["name"].as_str().unwrap().to_string()
}

/// Every `@corvid.../name` written in the files under `folder`.
fn named(folder: &Path, names: &mut BTreeSet<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "node_modules" && name != "dist") {
                named(&path, names);
            }
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (at, _) in text.match_indices("@corvid") {
            let name: String = text[at..].chars().take_while(|c| c.is_ascii_alphanumeric() || "@/-_".contains(*c)).collect();
            if name.contains('/') {
                names.insert(name);
            }
        }
    }
}

#[test]
fn a_generated_client_and_starter_name_the_packages_as_published() {
    let (client, react) = (published("client"), published("react"));
    let dir = tempfile::tempdir().unwrap();
    // An app with actions, routes, pages of results and a live list.
    let app = repository().join("sdk/typescript/client/test/boards.cor");
    let write = |command: &[&str], out: &str| {
        let folder = dir.path().join(out);
        let ran = Command::new(env!("CARGO_BIN_EXE_corvid"))
            .args(command)
            .arg(&app)
            .arg("--out")
            .arg(&folder)
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert!(ran.status.success(), "{command:?}: {}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        let mut names = BTreeSet::new();
        named(&folder, &mut names);
        names
    };
    let both = BTreeSet::from([client.clone(), react.clone()]);
    assert_eq!(write(&["contract", "ts-client"], "client"), BTreeSet::from([client.clone()]));
    assert_eq!(write(&["generate", "sdk", "--language", "ts", "--framework", "react"], "sdk"), both);
    assert_eq!(write(&["generate", "frontend"], "frontend"), both);

    // The React package is written by hand, over the same client.
    let mut names = BTreeSet::new();
    named(&repository().join("sdk/typescript/react"), &mut names);
    assert_eq!(names, both);
}
