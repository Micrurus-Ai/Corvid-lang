use std::path::PathBuf;
use std::process::Command;

fn corvid_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_corvid"))
}

#[test]
fn doctor_redacts_invalid_token_key() {
    let secret = "not-a-valid-token-key-secret";
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env("CORVID_TOKEN_KEY", secret)
        .output()
        .expect("run doctor");
    assert!(!out.status.success(), "invalid token key should fail doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("CORVID_TOKEN_KEY invalid"), "{stdout}");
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
        "CORVID_TOKEN_KEY",
    ] {
        command.env_remove(name);
    }
    let out = command.output().expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("OK ready:"), "{stdout}");
    assert!(stdout.contains("needs no account or key"), "{stdout}");
    assert!(!stdout.contains("XX"), "{stdout}");
    assert!(
        stdout.contains("not set, defaults apply: CORVID_PORT"),
        "unset settings share one line: {stdout}"
    );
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

#[test]
fn doctor_accepts_64_char_hex_token_key() {
    let out = Command::new(corvid_bin())
        .arg("doctor")
        .env(
            "CORVID_TOKEN_KEY",
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        )
        .output()
        .expect("run doctor");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("CORVID_TOKEN_KEY valid"), "{stdout}");
}
