//! What a program run in its own process said when it stopped, as a report
//! shows it. A built program that stops early says why on its error
//! output; whoever started it (the shadow daemon's native tier, a worker's
//! native job executor) keeps the end of that output, where the reason is,
//! and how the process ended, so the report names the reason instead of
//! only "it failed".
//!
//! Every secret the environment names is replaced before the output is
//! cut, as a trace replaces it ([`RedactionSet`]): a program's error output
//! can quote a key it was given, and a report is read by people the key
//! was never meant for. Replacing first means a cut can never leave part
//! of a secret behind.

use crate::redact::RedactionSet;

/// The end of a stopped program's output, as a report shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoppedProgramOutput {
    /// The last characters of the output, trimmed, every secret replaced.
    pub said: String,
    /// Whether the start of the output was left out to keep `said` short.
    pub cut: bool,
}

/// The last `kept` characters of `output`, with every secret `redaction`
/// knows replaced first.
pub fn stopped_program_output(output: &[u8], kept: usize, redaction: &RedactionSet) -> StoppedProgramOutput {
    let text = redaction.redact_within(String::from_utf8_lossy(output).trim());
    match text.char_indices().rev().nth(kept.saturating_sub(1)) {
        Some((start, _)) if start > 0 => StoppedProgramOutput { said: text[start..].trim_start().to_string(), cut: true },
        _ => StoppedProgramOutput { said: text, cut: false },
    }
}

/// How a process ended, in words: "exit status 3", or "a signal" when it
/// was stopped from outside and has no exit status.
pub fn exit_status_text(status: &std::process::ExitStatus) -> String {
    match status.code() {
        Some(code) => format!("exit status {code}"),
        None => "a signal".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_output_is_kept_whole() {
        let output = stopped_program_output(b"  error: no model\n", 100, &RedactionSet::empty());
        assert_eq!(output, StoppedProgramOutput { said: "error: no model".into(), cut: false });
    }

    #[test]
    fn long_output_keeps_its_end_and_says_it_was_cut() {
        let output = stopped_program_output("startéééend".as_bytes(), 6, &RedactionSet::empty());
        assert_eq!(output, StoppedProgramOutput { said: "éééend".into(), cut: true });
    }

    #[test]
    fn output_of_exactly_the_kept_length_is_not_cut() {
        let output = stopped_program_output(b"abcdef", 6, &RedactionSet::empty());
        assert_eq!(output, StoppedProgramOutput { said: "abcdef".into(), cut: false });
    }

    #[test]
    fn a_secret_is_replaced_before_the_cut_so_no_part_of_it_is_left() {
        let mut redaction = RedactionSet::empty();
        redaction.add("sk-live-0123456789");
        let output = stopped_program_output(b"key sk-live-0123456789 refused", 20, &redaction);
        assert!(!output.said.contains("0123456789"), "{output:?}");
        assert!(!output.said.contains("sk-live"), "{output:?}");
        assert!(output.said.ends_with("refused"), "{output:?}");
    }
}
