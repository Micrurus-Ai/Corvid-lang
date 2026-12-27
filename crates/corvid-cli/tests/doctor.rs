use std::path::PathBuf;
use std::process::Command;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

#[test]
fn doctor_redacts_an_invalid_setting() {
    let secret = "not-a-port-secret";
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env("CORVID_PORT", secret)
        .output()
        .expect("run doctor");
    assert!(!out.status.success(), "an invalid setting should fail doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("CORVID_PORT invalid"), "{stdout}");
    assert!(stdout.contains("value redacted"), "{stdout}");
    assert!(!stdout.contains(secret), "{stdout}");
}

/// A clean environment: doctor passes, says a first run is ready, and keeps
/// optional tools and unset settings off the error path.
#[test]
fn doctor_says_first_run_is_ready_with_nothing_configured() {
    let mut command = Command::new(corvid_bin());
    command.arg("doctor");
    for name in [
        "CORVID_MODEL",
        "ANTHROPIC_API_KEY",
        "OPENAI_API_KEY",
        "CORVID_PORT",
        "CORVID_HANDLER_TIMEOUT_MS",
        "CORVID_MAX_REQUESTS",
    ] {
        command.env_remove(name);
    }
    let out = command.output().expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("OK ready:"), "{stdout}");
    assert!(stdout.contains("needs no account or key"), "{stdout}");
    // An optional tool says what it is for whether it is installed or not:
    // "OK Rust toolchain" alone read as Corvid needing Rust (readiness 191).
    for line in stdout.lines().filter(|line| line.contains("Rust toolchain") || line.contains("Ollama")) {
        assert!(line.contains("needed only"), "an optional tool says it is optional: {line}");
    }
    assert!(!stdout.contains("XX"), "{stdout}");
    assert!(
        stdout.contains("not set, defaults apply: CORVID_PORT"),
        "unset settings share one line: {stdout}"
    );
    // They are a built server's, not `corvid serve`'s (macOS stumble 34).
    assert!(stdout.contains("Settings for a server built with `corvid build --target=server`"), "{stdout}");
    assert!(stdout.contains("Nothing to fix."), "{stdout}");
}

#[test]
fn doctor_fails_on_a_model_whose_key_is_missing() {
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env("CORVID_MODEL", "claude-sonnet-5-5")
        .env_remove("ANTHROPIC_API_KEY")
        .output()
        .expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{stdout}");
    assert!(
        stdout.contains("XX CORVID_MODEL is `claude-sonnet-5-5` but ANTHROPIC_API_KEY is not set"),
        "{stdout}"
    );
}

/// Doctor checks no key that nothing reads: `CORVID_TOKEN_KEY` was
/// validated for an encrypted token store that is not built, which could
/// leave someone believing their connector tokens were encrypted
/// (first-hour audit, macOS stumble 35).
#[test]
fn doctor_does_not_check_a_token_key_nothing_reads() {
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env("CORVID_TOKEN_KEY", "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        .output()
        .expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.contains("CORVID_TOKEN_KEY"), "{stdout}");
}

/// A server build compiles a Rust wrapper with cargo. With no cargo, the
/// build refuses at once, before any work, saying Rust is needed for this
/// target and how to install it; doctor says the same about Rust.
#[test]
fn a_server_build_without_rust_says_it_needs_rust_before_any_work() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("main.cor"), "server app:\n    route GET \"/\" -> json String:\n        return \"hi\"\n").unwrap();
    let missing = dir.path().join("no-cargo-here");
    let started = std::time::Instant::now();
    let out = Command::new(corvid_bin())
        .args(["build", "main.cor", "--target", "server"])
        .current_dir(dir.path())
        .env("CARGO", &missing)
        .output()
        .expect("run corvid build");
    assert!(!out.status.success());
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("`corvid build --target server` needs Rust"), "{said}");
    assert!(said.contains("https://sh.rustup.rs"), "{said}");
    assert!(!said.contains("os error"), "{said}");
    assert!(!dir.path().join("target").exists(), "nothing is built before the refusal");
    assert!(started.elapsed() < std::time::Duration::from_secs(20), "refused at once, not after the native build");

    let doctor = Command::new(corvid_bin()).arg("doctor").env("CARGO", &missing).env("PATH", "").output().expect("run doctor");
    let stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(stdout.contains("Rust not installed: needed for `corvid build --target server`"), "{stdout}");
}

/// A setting no server reads any more, because it protected nothing, is
/// marked: a server started with it refuses to start.
#[test]
fn doctor_marks_a_setting_no_server_reads() {
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env("CORVID_REQUIRE_AUTH", "1")
        .env_remove("CORVID_RATE_LIMIT_REQUESTS")
        .output()
        .expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{stdout}");
    assert!(
        stdout.contains("  XX `CORVID_REQUIRE_AUTH` is set, and no server reads it any more: "),
        "{stdout}"
    );
    assert!(stdout.contains("write `requires` on the route or action"), "{stdout}");
    assert!(!stdout.contains("CORVID_RATE_LIMIT_REQUESTS"), "{stdout}");
}
