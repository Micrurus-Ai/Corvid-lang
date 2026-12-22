//! How a native program ends early: through the C library's `exit`, which
//! runs what the program registered with `atexit` (the runtime's shutdown,
//! which closes the trace, removes the trace of a process that was not a
//! run, sends the run to a collector, and removes a held upload) before
//! the process ends.
//!
//! `std::process::exit` does that on Linux and macOS, where it calls the C
//! library's `exit`, but not on Windows, where it ends the process at once
//! and nothing registered with `atexit` runs. A built server's check at
//! start and its readiness probes left a trace each in the traces
//! directory on Windows alone, for that reason. Every early end in native
//! code goes through [`end_process`], so the end is the same everywhere;
//! a test holds that no other way is used.

extern "C" {
    #[link_name = "exit"]
    fn c_library_exit(status: std::os::raw::c_int) -> !;
}

/// End the process with `status`, after what the program registered with
/// `atexit` has run, on every platform.
pub fn end_process(status: i32) -> ! {
    use std::io::Write;
    // What Rust buffers is written before the C library ends the process.
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: the C library's `exit` takes any status and does not return.
    unsafe { c_library_exit(status) }
}

#[cfg(test)]
mod tests {
    /// Native code ends early only through `end_process`: a
    /// `std::process::exit` would skip the runtime's shutdown on Windows.
    #[test]
    fn native_code_ends_early_only_through_end_process() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join("ffi_bridge");
        let forbidden = ["std::process", "::exit("].concat();
        let mut found = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (number, line) in text.lines().enumerate() {
                    if line.contains(&forbidden) && !line.trim_start().starts_with("//") {
                        found.push(format!("{}:{}", path.file_name().unwrap().to_string_lossy(), number + 1));
                    }
                }
            }
        }
        assert!(found.is_empty(), "end the process with `super::process_end::end_process`, which runs the runtime's shutdown on Windows too: {found:?}");
    }
}
