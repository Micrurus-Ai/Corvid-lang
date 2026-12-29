//! A built program joins and splits paths with `std:path`, by the
//! interpreter's own code (`corvid_runtime::runtime::path`), and gives the
//! same answers. A build used to refuse every `std:path` call (readiness
//! 599).

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = r#"import "std:path" use path_join, path_parent, path_filename, path_extension, path_is_absolute

agent shown(answer: Option<String>) -> String:
    return answer.unwrap_or("none")

agent described(p: String) -> String:
    return p + " | " + shown(path_parent(p)) + " | " + shown(path_filename(p)) + " | " + shown(path_extension(p)) + " | " + path_is_absolute(p).to_string()

agent main() -> String:
    lines = [
        described(path_join("notes", "today.txt")),
        described(path_join(path_join("data", "café"), "report.final.json")),
        described("README"),
        described("/srv/app/config.toml"),
        described("archive.tar.gz"),
        described(""),
    ]
    text = ""
    for line in lines:
        text = text + line + "\n"
    return text
"#;

fn run(dir: &Path, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", "main.cor", "--target", target])
        .current_dir(dir)
        .output()
        .unwrap()
}

#[test]
fn std_path_answers_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let interpreted = run(dir.path(), "interp");
    assert!(interpreted.status.success(), "{}", String::from_utf8_lossy(&interpreted.stderr));
    let answer = String::from_utf8_lossy(&interpreted.stdout).to_string();
    assert!(answer.contains("report.final.json | json | false"), "{answer}");
    // A bare name's parent is the empty path, as the interpreter has it.
    assert!(answer.contains("README |  | README | none | false"), "{answer}");
    let built = run(dir.path(), "native");
    assert!(built.status.success(), "a built program runs std:path: {}", String::from_utf8_lossy(&built.stderr));
    assert_eq!(String::from_utf8_lossy(&built.stdout), answer, "a built program answers what the interpreter answers");
}
