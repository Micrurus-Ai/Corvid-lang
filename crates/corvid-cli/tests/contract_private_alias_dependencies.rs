//! A public type's contract includes what it is made of, even when that
//! is declared private: `public type Notes = List<Note>` publishes
//! `Note`'s shape, because a client that receives `Notes` receives it.
//! The alias itself is the type it names and is not a schema.

use serde_json::Value;
use std::{fs, process::Command};

#[test]
fn a_public_alias_publishes_the_private_record_it_is_made_of() {
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.cor");
    fs::write(&main, "\ntype Note:\n    text: String\n\npublic type Notes = List<Note>\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["contract", "openapi"])
        .arg(main)
        .args(["--out", "-"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let spec: Value = serde_json::from_slice(&output.stdout).unwrap();
    let schemas = &spec["components"]["schemas"];
    assert_eq!(schemas["Note"]["properties"]["text"]["type"], "string", "{schemas}");
    // An alias is the type it names, so it has no schema of its own.
    assert!(schemas.get("Notes").is_none(), "{schemas}");
}
