//! `corvid contract ts-client --out` names a directory (market
//! readiness, item 22). `--out client.ts` used to create a directory
//! called `client.ts` holding `types.ts` and `api.ts`.

use std::process::Command;

const SOURCE: &str = "type Note:\n    title: String\n\naction save(note: Note) -> String requires anyone:\n    return note.title\n";

fn ts_client(dir: &std::path::Path, out: &str) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir)
        .args(["contract", "ts-client", "main.cor", "--out", out])
        .output()
        .unwrap();
    (output.status.code(), format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

#[test]
fn an_out_that_reads_as_a_file_is_refused_with_what_to_pass() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), SOURCE).unwrap();

    let (code, shown) = ts_client(dir.path(), "client.ts");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("names a file") && shown.contains("`types.ts` and `api.ts`") && shown.contains("`--out client`"), "{shown}");
    assert!(!dir.path().join("client.ts").exists(), "nothing called client.ts is made");

    // A directory is what it always was.
    let (code, shown) = ts_client(dir.path(), "client");
    assert_eq!(code, Some(0), "{shown}");
    assert!(dir.path().join("client").join("types.ts").is_file() && dir.path().join("client").join("api.ts").is_file(), "{shown}");

    // A directory that already exists under a file-like name is used.
    std::fs::create_dir(dir.path().join("generated.ts")).unwrap();
    let (code, shown) = ts_client(dir.path(), "generated.ts");
    assert_eq!(code, Some(0), "{shown}");
    assert!(dir.path().join("generated.ts").join("api.ts").is_file(), "{shown}");
}
