use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn repl_evaluates_a_turn_and_exits_on_eof() {
    let exe = env!("CARGO_BIN_EXE_corvid");
    let mut child = Command::new(exe)
        .arg("repl")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn corvid repl");

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        stdin.write_all(b"1 + 1\n").expect("write stdin");
    }

    let output = child.wait_with_output().expect("wait for repl");
    assert!(
        output.status.success(),
        "repl failed with status {:?}",
        output.status
    );

    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout");
    let stdout = stdout.replace("\r\n", "\n");
    assert!(stdout.contains("2"), "unexpected repl stdout: {stdout}");
}

/// `:cost` reads the session as a turn compiles it, imports and all, so an
/// agent that calls an imported tool is charged what the tool costs in its
/// module. It used to type-check the session alone, and gave no estimate.
#[test]
fn cost_charges_a_tool_imported_from_another_module() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("billing.cor"),
        "effect charge:\n    cost: $1.25\n\npublic tool charge_card(amount: Int) -> Int uses charge\n",
    )
    .expect("write module");
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("repl")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn corvid repl");
    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        stdin
            .write_all(
                b"import \"./billing\" use charge_card\nagent checkout(amount: Int) -> Int:\n    return charge_card(amount)\n\n:cost checkout\n",
            )
            .expect("write stdin");
    }
    let output = child.wait_with_output().expect("wait for repl");
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout").replace("\r\n", "\n");
    let line = stdout.lines().find(|line| line.trim_start().starts_with("charge_card")).unwrap_or_else(|| panic!("the imported tool is in the tree: {stdout}"));
    assert!(line.contains("$1.250"), "charged what it costs in its module: {line}");
    assert!(stdout.contains("checkout") && !stdout.contains("no cost estimate"), "{stdout}");
}

/// The agent summary's `effects:` line lists what the agent's imported
/// tools use, read in their module, as the checker counts them. It used to
/// read effects from the session alone and showed `effects: none`.
#[test]
fn scratch_lists_the_effects_of_a_tool_imported_from_another_module() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(
        dir.path().join("billing.cor"),
        "effect charge:\n    cost: $1.25\n\npublic tool charge_card(amount: Int) -> Int uses charge\n",
    )
    .expect("write module");
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .arg("repl")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn corvid repl");
    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        stdin
            .write_all(
                b"import \"./billing\" use charge_card\nagent checkout(amount: Int) -> Int:\n    return charge_card(amount)\n\n:scratch checkout\n",
            )
            .expect("write stdin");
    }
    let output = child.wait_with_output().expect("wait for repl");
    let stdout = String::from_utf8(output.stdout).expect("utf8 stdout").replace("\r\n", "\n");
    let line = stdout.lines().find(|line| line.trim_start().starts_with("effects:")).unwrap_or_else(|| panic!("an effects line: {stdout}"));
    assert!(line.contains("1.25"), "the imported tool's effect is listed: {line}");
}
