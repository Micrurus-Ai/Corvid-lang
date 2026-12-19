//! Exercise the real commands with dummy inputs. Never dump a command,
//! its arguments, or either output stream, even on an assertion failure.
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(dir: &Path, args: &[&str], key: &str, pipe: bool, success: bool, legacy: Option<&str>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_corvid"))
        .current_dir(dir)
        .args(args)
        .env("CORVID_DUMMY_INPUT", key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if pipe {
        writeln!(child.stdin.take().unwrap(), "{key}").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout.contains(key) && !stderr.contains(key),
        "key disclosed"
    );
    assert_eq!(out.status.success(), success, "unexpected command status");
    if let Some(flag) = legacy {
        assert!(
            stderr.contains(flag)
                && stderr.contains("--key-file")
                && stderr.contains("history")
                && stderr.contains("process list")
        );
    } else {
        assert!(!stderr.contains("shell history"));
    }
    if success && args[0] == "auth" {
        assert!(stdout.contains("\"raw_key\": null"));
    }
}

fn auth(dir: &Path, action: &str, key: &str, flags: &[&str], legacy: Option<&str>) {
    let mut args = vec![
        "auth",
        "keys",
        action,
        "--auth-state",
        "auth.db",
        "--key-id",
        "first",
        "--service-actor",
        "worker",
        "--tenant",
        "example",
    ];
    if action == "rotate" {
        args.extend(["--new-key-id", "second"]);
    }
    args.extend(flags);
    run(dir, &args, key, flags.contains(&"-"), true, legacy);
}

fn publish(dir: &Path, key: &str, flags: &[&str], success: bool, legacy: Option<&str>) {
    std::fs::write(
        dir.join("policy.cor"),
        "public type Receipt:\n    id: String\n",
    )
    .unwrap();
    let mut args = vec![
        "package",
        "publish",
        "policy.cor",
        "--name",
        "@scope/name",
        "--version",
        "1.0.0",
        "--out",
        "registry",
        "--url-base",
        "file:///example",
    ];
    args.extend(flags);
    run(dir, &args, key, flags.contains(&"-"), success, legacy);
}

#[test]
fn files_pipes_and_named_variables_keep_keys_private() {
    let dir = tempfile::tempdir().unwrap();
    let key = "ab".repeat(32);
    std::fs::write(dir.path().join("seed"), format!("{key}\r\n")).unwrap();
    publish(dir.path(), &key, &["--key-file", "seed"], true, None);
    auth(
        dir.path(),
        "issue",
        "dummy-issue-only",
        &["--key-file", "-"],
        None,
    );
    auth(
        dir.path(),
        "rotate",
        "dummy-rotate-only",
        &["--key-env", "CORVID_DUMMY_INPUT"],
        None,
    );
}

#[test]
fn old_flags_work_and_warn_without_printing_keys() {
    let dir = tempfile::tempdir().unwrap();
    let key = "cd".repeat(32);
    publish(dir.path(), &key, &["--key", &key], true, Some("--key"));
    for (action, flag) in [("issue", "--raw-key"), ("rotate", "--new-raw-key")] {
        let value = format!("dummy-{action}-only");
        auth(dir.path(), action, &value, &[flag, &value], Some(flag));
    }
}

#[test]
fn conflicting_or_invalid_inputs_fail_privately() {
    let dir = tempfile::tempdir().unwrap();
    let key = "dummy-invalid-seed";
    publish(dir.path(), key, &[], false, None);
    publish(dir.path(), key, &["--key", key], false, Some("--key"));
    publish(
        dir.path(),
        key,
        &["--key-env", "CORVID_DUMMY_INPUT"],
        false,
        None,
    );
    publish(
        dir.path(),
        key,
        &["--key-file", "-", "--key-env", "CORVID_DUMMY_INPUT"],
        false,
        None,
    );
}
