//! The shadow daemon judges every replay by the trace the replay writes, so
//! it is refused as it starts when `CORVID_TRACE_DISABLE=1` turns traces
//! off, before it reads its configuration.

use std::process::Command;

#[test]
fn the_daemon_is_refused_as_it_starts_when_recording_is_off() {
    let output = Command::new(env!("CARGO_BIN_EXE_corvid-shadow"))
        .args(["start", "--config", "not-there.toml"])
        .env("CORVID_TRACE_DISABLE", "1")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    assert!(said.contains("`corvid-shadow start` works from the trace of a run it makes"), "{said}");
}
