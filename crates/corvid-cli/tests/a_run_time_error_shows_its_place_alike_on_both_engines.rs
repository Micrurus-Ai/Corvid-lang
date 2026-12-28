//! A run-time error reads the same on the interpreter and in a built
//! program: `error:`, the interpreter's words, then the file, line and
//! source line where it happened, in an agent of the root file and in an
//! agent of an imported module alike. A built program used to say
//! `corvid: runtime error: ..., at line N` for the root file and name no
//! place at all for a module, or for a list read past its end anywhere
//! (readiness 724).

use std::path::Path;
use std::process::{Command, Output};

/// Each stop, as the body of an agent that takes nothing and returns `Int`.
const STOPS: &[(&str, &str)] = &[
    ("division", "d = 0\n    return 7 / d"),
    ("modulo", "d = 0\n    return 7 % d"),
    ("overflow", "big = 9223372036854775807\n    return big + 1"),
    ("float_division", "z = 0.0\n    x = 1.0 / z\n    return 0"),
    ("float_tree", "z = 0.0\n    a = 2.0\n    x = a * a + 1.0 / z\n    return 0"),
    ("float_to_int", "x = 1.0e300\n    return x.round()"),
    ("abs", "m = -9223372036854775807 - 1\n    return m.abs()"),
    ("pow", "b = 10\n    return b.pow(40)"),
    ("sqrt", "x = -1.0\n    y = x.sqrt()\n    return 0"),
    ("range", "r = range(0, 9223372036854775807)\n    return 0"),
    ("list_read", "xs = [1, 2]\n    i = 5\n    return xs[i]"),
    ("list_write", "xs = [1, 2]\n    i = 5\n    xs[i] = 3\n    return 0"),
];

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("corvid.toml"), "name = \"places\"\nversion = \"0.1.0\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    let module: String = STOPS
        .iter()
        .map(|(name, body)| format!("public agent stop_{name}() -> Int:\n    {body}\n\n"))
        .collect();
    std::fs::write(dir.path().join("src").join("stops.cor"), module).unwrap();
    for (name, body) in STOPS {
        std::fs::write(dir.path().join("src").join(format!("{name}.cor")), format!("agent main() -> Int:\n    {body}\n")).unwrap();
        std::fs::write(
            dir.path().join("src").join(format!("imported_{name}.cor")),
            format!("import \"./stops\" use stop_{name}\n\nagent main() -> Int:\n    return stop_{name}()\n"),
        )
        .unwrap();
    }
    dir
}

fn run(dir: &Path, file: &str, target: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid"))
        .args(["run", &format!("src/{file}.cor"), "--target", target])
        .current_dir(dir)
        .output()
        .unwrap()
}

/// What a person reads: exit status and standard error, without the line
/// `corvid run` adds when it builds a native program.
fn said(output: &Output) -> (Option<i32>, String) {
    let err = String::from_utf8_lossy(&output.stderr);
    let lines: Vec<&str> = err.lines().filter(|line| !line.starts_with('↻')).collect();
    (output.status.code(), lines.join("\n"))
}

#[test]
fn a_run_time_error_shows_its_place_alike_on_both_engines() {
    let dir = project();
    for (name, _) in STOPS {
        for (file, place) in [(name.to_string(), format!("src/{name}.cor:")), (format!("imported_{name}"), "src/stops.cor:".to_string())] {
            let interpreted = said(&run(dir.path(), &file, "interp"));
            assert_eq!(interpreted.0, Some(1), "{file} on the interpreter: {}", interpreted.1);
            assert!(interpreted.1.starts_with("error: "), "{file} on the interpreter: {}", interpreted.1);
            assert!(interpreted.1.lines().nth(1).is_some_and(|line| line.trim_start().starts_with(&format!("--> {place}"))), "{file} on the interpreter: {}", interpreted.1);
            let built = said(&run(dir.path(), &file, "native"));
            assert_eq!(built, interpreted, "{file}: a built program says what the interpreter says");
        }
    }
}
