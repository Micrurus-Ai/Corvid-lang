//! Ending quietly when whoever was reading a command's output has gone.
//!
//! `corvid migrate status | head -1` closes the pipe after one line. The
//! next `println!` then fails, and `println!` panics when it cannot
//! print, so the command ended with "failed printing to stdout: Broken
//! pipe" and "worker thread panicked". Nothing was wrong: the reader had
//! what it wanted.
//!
//! A command-line tool is expected to stop there without a word. Rust
//! programs ignore the signal that does this for C programs, and turning
//! it back on would also end `corvid serve` whenever a client hung up
//! mid-response, so the failed print is caught instead.

/// The exit status a shell reports for a command ended by a closed pipe
/// (128 + SIGPIPE), which scripts already treat as "the reader left".
pub(crate) const CLOSED_PIPE_EXIT: i32 = 141;

/// Whether a panic message is `print!` failing because the reader of
/// stdout or stderr closed it: "Broken pipe" on Unix, "The pipe is being
/// closed" (232) or "The pipe has been ended" (109) on Windows. Any other
/// failure to print, such as a full disk behind a redirect, is a real
/// error and is not matched.
pub(crate) fn is_closed_pipe(message: &str) -> bool {
    let printing = message.starts_with("failed printing to stdout") || message.starts_with("failed printing to stderr");
    printing && ["Broken pipe", "os error 32)", "os error 232)", "os error 109)"].iter().any(|sign| message.contains(sign))
}

/// From now on, a print that fails on the command's own thread because
/// its reader closed the pipe ends the process quietly with
/// [`CLOSED_PIPE_EXIT`]. Every other panic is reported as before.
///
/// Only the command's own thread, named `command_thread`: a one-shot
/// command prints from it. A server's request handlers print from other
/// threads, and a server must not stop because whatever collected its
/// log went away.
pub(crate) fn end_quietly_when_the_reader_leaves(command_thread: &'static str) {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let message = panic
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| panic.payload().downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if is_closed_pipe(message) && std::thread::current().name() == Some(command_thread) {
            std::process::exit(CLOSED_PIPE_EXIT);
        }
        report(panic);
    }));
}

#[cfg(test)]
mod tests {
    use super::is_closed_pipe;

    #[test]
    fn only_a_reader_that_left_is_a_closed_pipe() {
        assert!(is_closed_pipe("failed printing to stdout: Broken pipe (os error 32)"));
        assert!(is_closed_pipe("failed printing to stderr: Broken pipe (os error 32)"));
        assert!(is_closed_pipe("failed printing to stdout: The pipe is being closed. (os error 232)"));
        assert!(is_closed_pipe("failed printing to stdout: The pipe has been ended. (os error 109)"));
        // A print that failed for another reason is a real error.
        assert!(!is_closed_pipe("failed printing to stdout: No space left on device (os error 28)"));
        // And so is any other panic that happens to mention a pipe.
        assert!(!is_closed_pipe("called `Result::unwrap()` on an `Err` value: Broken pipe (os error 32)"));
        assert!(!is_closed_pipe(""));
    }
}
