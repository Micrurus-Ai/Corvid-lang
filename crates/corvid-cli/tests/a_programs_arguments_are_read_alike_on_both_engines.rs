//! A program's command-line arguments are read by one rule and refused in
//! one set of words on both engines: `corvid run --target interp`,
//! `corvid run --target native` and the binary `corvid build` writes give
//! the same answer, the same error and the same exit status for each set
//! of arguments. Before, a built program said `program expects 2
//! argument(s), got 1` and exited 2, said `cannot parse argv[2] = "three"
//! as Int` without naming the parameter, and refused a `Decimal` or a
//! choice argument the interpreter reads (readiness 683).

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = r#"type Size:
    | Small
    | Large

agent size_name(size: Size) -> String:
    return match size:
        Small -> "small"
        Large -> "large"

agent main(name: String, copies: Int, price: Decimal, size: Size, ok: Bool) -> String:
    return name + " x" + copies.to_string() + " " + price.to_string() + " " + size_name(size) + " " + ok.to_string()
"#;

/// What a run gave: its status, what it printed, and what it said on
/// standard error, without the line `corvid run` prints while it builds.
fn gave(output: Output) -> (Option<i32>, String, String) {
    let said = String::from_utf8_lossy(&output.stderr).lines().filter(|line| !line.starts_with('↻')).collect::<Vec<_>>().join("\n");
    (output.status.code(), String::from_utf8_lossy(&output.stdout).trim().to_string(), said)
}

fn run(dir: &Path, target: &str, args: &[&str]) -> (Option<i32>, String, String) {
    gave(Command::new(env!("CARGO_BIN_EXE_corvid")).args(["run", "--target", target, "main.cor"]).args(args).current_dir(dir).output().unwrap())
}

#[test]
fn a_programs_arguments_are_read_and_refused_alike_on_both_engines() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_corvid")).args(["build", "main.cor"]).current_dir(dir.path()).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let binary = dir.path().join("target").join("bin").join(if cfg!(windows) { "main.exe" } else { "main" });

    let every = "agent `main` takes 5 arguments, `name`, `copies`, `price`, `size`, `ok`";
    let cases: Vec<(Vec<&str>, Option<i32>, String, String)> = vec![
        (vec![], Some(1), String::new(), format!("error: {every}, and none were given")),
        (vec!["Bo"], Some(1), String::new(), format!("error: {every}, and 1 was given")),
        (vec!["Bo", "3", "1.50", "Large", "false", "x"], Some(1), String::new(), format!("error: {every}, and 6 were given")),
        (vec!["Bo", "three", "1.50", "Small", "true"], Some(1), String::new(), "error: argument `copies` of agent `main` cannot be `three`: Write a whole number.".into()),
        (vec!["Bo", "3.0", "1.50", "Small", "true"], Some(1), String::new(), "error: argument `copies` of agent `main` cannot be `3.0`: Write a whole number, with no decimal point.".into()),
        (vec!["Bo", "3", "abc", "Small", "true"], Some(1), String::new(), "error: argument `price` of agent `main` cannot be `abc`: Write an amount such as 12.50.".into()),
        (vec!["Bo", "3", "1.50", "Medium", "true"], Some(1), String::new(), "error: argument `size` of agent `main` cannot be `Medium`: Choose one of Small, Large.".into()),
        (vec!["Bo", "3", "1.50", "Small", "1"], Some(1), String::new(), "error: argument `ok` of agent `main` cannot be `1`: Write true or false.".into()),
        (vec!["Bo", "3", "1.50", "Large", "false"], Some(0), "Bo x3 1.50 large false".into(), String::new()),
    ];
    for (args, status, printed, said) in cases {
        let expected = (status, printed, said);
        let interpreted = run(dir.path(), "interp", &args);
        assert_eq!(interpreted, expected, "the interpreter, given {args:?}");
        assert_eq!(run(dir.path(), "native", &args), expected, "native code under `corvid run`, given {args:?}");
        assert_eq!(gave(Command::new(&binary).args(&args).current_dir(dir.path()).output().unwrap()), expected, "the built program, given {args:?}");
    }
}
