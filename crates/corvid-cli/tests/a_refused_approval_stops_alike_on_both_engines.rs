//! A person who answers "no" at the terminal, or is not there to answer,
//! stops the program with one sentence and the line of the `approve`, on
//! the interpreter and as a built program. A built program used to die of
//! an illegal instruction: nothing was done that should not be, and it
//! looked broken.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const PROGRAM: &str = r#"traces: none

identity shop:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("shop")
    roles:
        owner: "approvals.decide"

agent sent(id: Int) -> String:
    approve SendQuote(id, "12.00")
    return "sent"

@approval(role: "owner", risk: "binding offer", data: "quote", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action send(id: Int) -> String requires authenticated:
    return sent(id)

agent main() -> String:
    return send(1)
"#;

/// Run `command` with `answer` typed at it, or with nobody there.
fn answered(mut command: Command, answer: Option<&str>) -> Output {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let Some(answer) = answer else { return command.stdin(Stdio::null()).output().unwrap() };
    let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
    // A program that asks nothing has closed its end already.
    let _ = child.stdin.take().unwrap().write_all(answer.as_bytes());
    child.wait_with_output().unwrap()
}

/// What it said from `error:` on: the sentence and where.
fn error_of(output: &Output) -> String {
    let said = String::from_utf8_lossy(&output.stderr).replace("\r\n", "\n");
    said.find("error: ").map_or(said.clone(), |at| said[at..].trim_end().to_string())
}

#[test]
fn a_no_and_nobody_to_ask_stop_the_program_with_the_line_of_the_approve() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("quote.cor"), PROGRAM).unwrap();
    let corvid = |args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
        command.args(args).current_dir(dir.path());
        command
    };
    let built = corvid(&["build", "quote.cor"]).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let binary = dir.path().join("target/bin").join(format!("quote{}", std::env::consts::EXE_SUFFIX));
    assert!(Path::new(&binary).exists());

    for answer in [Some("n\n"), None] {
        let interpreted = answered(corvid(&["run", "quote.cor", "--target", "interpreter"]), answer);
        let native = answered(
            {
                let mut command = Command::new(&binary);
                command.current_dir(dir.path());
                command
            },
            answer,
        );
        assert_eq!((interpreted.status.code(), native.status.code()), (Some(1), Some(1)), "{answer:?}: {interpreted:?}\n{native:?}");
        let expected = error_of(&interpreted);
        assert!(expected.starts_with("error: ") && expected.contains("`SendQuote`") && expected.contains("quote.cor:12:"), "{answer:?}: {expected}");
        assert_eq!(error_of(&native), expected, "{answer:?}");
    }

    // A yes still lets it through.
    let mut command = Command::new(&binary);
    command.current_dir(dir.path());
    let yes = answered(command, Some("y\n"));
    assert!(yes.status.success() && String::from_utf8_lossy(&yes.stdout).contains("sent"), "{yes:?}");
}
