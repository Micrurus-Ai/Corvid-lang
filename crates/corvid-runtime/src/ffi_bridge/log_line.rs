//! A line a built program writes for a person to read: a built server's
//! log, a job runner's, a built program's own error. A log is read and
//! shared, so every secret the process knows and the password of any
//! address are replaced first ([`crate::redact::of_the_process`]), as
//! `corvid serve` replaces them in its own log.
//!
//! [`say!`] is the one way the bridge writes such a line. A line another
//! process reads as data, marked by a prefix such as `RUN_LINE`, is
//! written as it is: the process that reads it writes what it learns from
//! it through its own log.

/// Write `line` to the process's error stream, with every secret in it
/// replaced.
pub(crate) fn say(line: &str) {
    eprintln!("{}", crate::redact::of_the_process().redact_within(line));
}

/// [`say`] a line made as `format!` makes one.
macro_rules! say {
    ($($made:tt)*) => {
        $crate::ffi_bridge::log_line::say(&format!($($made)*))
    };
}

#[cfg(test)]
mod tests {
    /// A line said in the log holds no secret the program read and no
    /// password from an address, as `corvid serve`'s does.
    #[test]
    fn a_said_line_holds_no_secret() {
        crate::known_secrets::note("fake-credential-in-a-built-log");
        let said = crate::redact::of_the_process().redact_within("refused fake-credential-in-a-built-log at postgres://app:fake-password-in-a-built-log@db.internal/orders");
        assert!(!said.contains("fake-credential-in-a-built-log"), "{said}");
        assert!(!said.contains("fake-password-in-a-built-log"), "{said}");
    }
}
