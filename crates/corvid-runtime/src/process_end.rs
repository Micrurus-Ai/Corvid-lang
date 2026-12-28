//! How a program that did not end by itself ended, in words.
//!
//! A program the operating system stops (its stack ran out, it touched
//! memory it does not have, it was killed) writes nothing: it has no
//! chance to. Whoever started it is the only one who can say what
//! happened, and must: a failure that says nothing cannot be acted on. A
//! built server's log line for a handler that wrote nothing, and `corvid
//! run` of a native program, both say it from here.

use std::process::ExitStatus;

/// What the operating system said when it stopped the program, or `None`
/// for a program that ended by itself, with any exit code.
pub fn stopped(status: &ExitStatus) -> Option<String> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        status.signal().map(stopped_by_signal)
    }
    #[cfg(not(unix))]
    {
        status.code().and_then(stopped_with_windows_status)
    }
}

/// The failure line for a program that failed: what it wrote to standard
/// error, or, when it wrote nothing, how it ended. `stopped` is what
/// [`stopped`] gave for its exit status. Never empty.
pub fn failure_line(wrote: &str, code: Option<i32>, stopped: Option<&str>) -> String {
    let wrote = wrote.trim();
    match (wrote.is_empty(), stopped, code) {
        (false, Some(stopped), _) => format!("{wrote}\n{stopped}"),
        (false, None, _) => wrote.to_string(),
        (true, Some(stopped), _) => format!("{stopped}; it wrote nothing to standard error"),
        (true, None, Some(code)) => format!("the program ended with exit code {code} and wrote nothing to standard error"),
        (true, None, None) => "the program ended without an exit code and wrote nothing to standard error".to_string(),
    }
}

/// A signal that stopped a program on Linux or macOS. Only the numbers
/// both give the same meaning are named.
pub fn stopped_by_signal(signal: i32) -> String {
    match signal {
        4 => "the program was stopped by the operating system for an instruction it cannot run (signal 4, SIGILL)".to_string(),
        6 => "the program stopped itself (signal 6, SIGABRT)".to_string(),
        8 => "the program was stopped by the operating system for an arithmetic fault (signal 8, SIGFPE)".to_string(),
        9 => "the program was killed (signal 9, SIGKILL)".to_string(),
        11 => "the program was stopped by the operating system: its stack ran out, or it used memory it does not have (signal 11, SIGSEGV)".to_string(),
        15 => "the program was asked to stop (signal 15, SIGTERM)".to_string(),
        other => format!("the program was stopped by signal {other}"),
    }
}

/// An exit code that is Windows' own status for a program it stopped
/// (`0xC0000000` to `0xCFFFFFFF`, an error `NTSTATUS` of Windows' own), or `None` for a code the
/// program chose.
pub fn stopped_with_windows_status(code: i32) -> Option<String> {
    let status = code as u32;
    if !(0xC000_0000..=0xCFFF_FFFF).contains(&status) {
        return None;
    }
    Some(match status {
        0xC000_00FD => format!("the program was stopped by Windows: its stack ran out (status 0x{status:08X})"),
        0xC000_0005 => format!("the program was stopped by Windows: it used memory it does not have (status 0x{status:08X})"),
        0xC000_001D => format!("the program was stopped by Windows for an instruction it cannot run (status 0x{status:08X})"),
        0xC000_0409 => format!("the program stopped itself (status 0x{status:08X})"),
        0xC000_013A => format!("the program was interrupted (status 0x{status:08X})"),
        _ => format!("the program was stopped by Windows with status 0x{status:08X}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fault of #1546: a handler whose stack ran out wrote nothing,
    /// and the server's log line for it had an empty `error`.
    #[test]
    fn a_program_that_wrote_nothing_still_has_a_failure_line() {
        let windows = stopped_with_windows_status(0xC000_00FDu32 as i32);
        assert_eq!(
            failure_line("", Some(0xC000_00FDu32 as i32), windows.as_deref()),
            "the program was stopped by Windows: its stack ran out (status 0xC00000FD); it wrote nothing to standard error"
        );
        assert_eq!(
            failure_line("  \n", None, Some(&stopped_by_signal(11))),
            "the program was stopped by the operating system: its stack ran out, or it used memory it does not have (signal 11, SIGSEGV); it wrote nothing to standard error"
        );
        assert_eq!(failure_line("", Some(1), None), "the program ended with exit code 1 and wrote nothing to standard error");
        assert_eq!(failure_line("", None, None), "the program ended without an exit code and wrote nothing to standard error");
    }

    #[test]
    fn what_the_program_wrote_is_kept_and_how_it_was_stopped_follows_it() {
        assert_eq!(failure_line("corvid: no such table\n", Some(1), None), "corvid: no such table");
        assert_eq!(failure_line("half a line", None, Some("the program was killed (signal 9, SIGKILL)")), "half a line\nthe program was killed (signal 9, SIGKILL)");
    }

    #[test]
    fn an_exit_code_the_program_chose_is_not_a_windows_status() {
        for code in [0, 1, 2, 3, 101, 255, 314, -1] {
            assert_eq!(stopped_with_windows_status(code), None, "{code}");
        }
        assert_eq!(stopped_with_windows_status(0xC000_0005u32 as i32).as_deref(), Some("the program was stopped by Windows: it used memory it does not have (status 0xC0000005)"));
        assert_eq!(stopped_with_windows_status(0xC000_0142u32 as i32).as_deref(), Some("the program was stopped by Windows with status 0xC0000142"));
    }

    /// A program that is really stopped by a signal, read from its real
    /// exit status.
    #[cfg(unix)]
    #[test]
    fn a_killed_program_is_said_to_be_killed() {
        let status = std::process::Command::new("sh").args(["-c", "kill -9 $$"]).status().expect("sh runs");
        assert_eq!(stopped(&status).as_deref(), Some("the program was killed (signal 9, SIGKILL)"));
        let ended = std::process::Command::new("sh").args(["-c", "exit 3"]).status().expect("sh runs");
        assert_eq!(stopped(&ended), None);
    }
}
