//! A line the runtime writes for a person to read: a server's log, a job
//! runner's, a program's own error. A log is read and shared, so every
//! secret the process knows and the password of any address are replaced
//! first ([`crate::redact::of_the_process`]).
//!
//! [`say!`] is the one way this crate writes such a line, on `corvid
//! serve` and in a built program alike. A line another
//! process reads as data, marked by a prefix such as `RUN_LINE`, is
//! written as it is: the process that reads it writes what it learns from
//! it through its own log.

/// Write `line` to the process's error stream, with every secret in it
/// replaced. A log nobody reads any more, such as a closed pipe, loses the
/// line and nothing else: `eprintln!` would panic, and end the request that
/// was only reporting.
pub fn say(line: &str) {
    use std::io::Write;
    let line = crate::redact::of_the_process().redact_within(line);
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// [`say`] a line made as `format!` makes one.
#[macro_export]
macro_rules! say {
    ($($made:tt)*) => {
        $crate::log_line::say(&format!($($made)*))
    };
}

#[cfg(test)]
mod tests {
    /// Every line this crate writes for a person goes through `say!`, so
    /// none prints an error as it is. What is written past it is data that
    /// another process reads, named by the constant or the word its line
    /// begins with, and what only a test prints.
    #[test]
    fn no_line_is_written_past_the_one_writer() {
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (mut folders, mut read, mut past) = (vec![source], 0, Vec::new());
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap().flatten() {
                let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
                if path.is_dir() {
                    if name != "tests" {
                        folders.push(path);
                    }
                    continue;
                }
                if !name.ends_with(".rs") || name.ends_with("tests.rs") || name == "log_line.rs" {
                    continue;
                }
                read += 1;
                let text = std::fs::read_to_string(&path).unwrap();
                let shipped = text.split("#[cfg(test)]").next().unwrap();
                for line in shipped.lines().filter(|line| line.contains("eprintln!(")) {
                    let data = line.contains("_LINE}") || line.contains("\"CORVID_PROFILE_JSON=");
                    if !data {
                        past.push(format!("{}: {}", path.display(), line.trim()));
                    }
                }
            }
        }
        assert!(read > 100, "the sources are read: {read}");
        assert!(past.is_empty(), "write these with `say!`, which replaces secrets: {past:#?}");
    }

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
