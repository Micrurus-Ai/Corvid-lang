//! Where a run-time error a built program stops with is written.
//!
//! Code generation embeds, for each operation that can stop the program, a
//! static record: the line of the root file the operation is on (0 when
//! it is not in the root file), then the lines the interpreter prints to
//! show where it is written (`ProgramSources::place_of`, the text a failed
//! call shows too). An export that can stop takes the record's address,
//! or 0 when code generation had no sources.
//!
//! A program that stops with a place prints what the interpreter prints:
//! `error:`, the interpreter's words for the error, then the place. One
//! held inside a library's call or a row keeps the words its reader has
//! always had, with the root file's line.

#![deny(clippy::undocumented_unsafe_blocks)]

/// The record at `at`, as code generation wrote it.
#[derive(Clone, Copy)]
pub(crate) struct StopPlace {
    /// The line of the root file, or 0.
    pub line: i64,
    /// The lines that show where the operation is written.
    pub shown: Option<&'static str>,
}

/// The bytes before the place text: the line, then the text's length.
pub const STOP_PLACE_HEADER_BYTES: usize = 16;

impl StopPlace {
    /// No record: a program compiled without its sources.
    pub const NONE: StopPlace = StopPlace { line: 0, shown: None };

    /// The record at `at`, or [`StopPlace::NONE`] when `at` is 0.
    ///
    /// # Safety
    /// `at` is 0, or the address of a record code generation emitted,
    /// which lives as long as the program.
    pub(crate) unsafe fn at(at: i64) -> StopPlace {
        if at == 0 {
            return StopPlace::NONE;
        }
        let base = at as usize as *const u8;
        // SAFETY: the caller promises a record code generation wrote, whose
        // first 16 bytes are its line and its text's length, unaligned.
        let read = |offset: usize| i64::from_le_bytes(unsafe { std::ptr::read_unaligned(base.add(offset) as *const [u8; 8]) });
        let (line, length) = (read(0), read(8));
        // SAFETY: the record's text follows its header, `length` bytes of
        // static data that live as long as the program.
        let shown = unsafe { super::outage::static_place(base.add(STOP_PLACE_HEADER_BYTES), length) };
        StopPlace { line, shown }
    }

    /// `sentence`, the words a built program has always said, with the
    /// root file's line when there is one: what a library's host or a row
    /// reads.
    pub(crate) fn with_line(&self, sentence: &str) -> String {
        if self.line > 0 {
            format!("{sentence}, at line {}", self.line)
        } else {
            sentence.to_string()
        }
    }

    /// Stop the program. `words` is how the interpreter says the error
    /// (for an arithmetic error, `arithmetic error: ` and the sentence);
    /// `sentence` is what a built program says without a place.
    pub(crate) fn stop(&self, words: &str, sentence: &str) -> ! {
        match self.shown {
            Some(lines) => super::outage::stop_program_saying(&format!("error: {words}\n{}", lines.trim_end_matches('\n')), words, None),
            None => super::outage::stop_program(&format!("corvid: runtime error: {}", self.with_line(sentence)), None),
        }
    }

    /// Stop the program for an arithmetic error `sentence`.
    pub(crate) fn stop_arithmetic(&self, sentence: &str) -> ! {
        self.stop(&crate::arithmetic_error::reason(sentence), sentence)
    }
}

/// The record code generation writes for `line` and `shown`: the one
/// writer of the layout [`StopPlace::at`] reads.
pub fn stop_place_record(line: i64, shown: &str) -> Vec<u8> {
    let mut record = Vec::with_capacity(STOP_PLACE_HEADER_BYTES + shown.len());
    record.extend_from_slice(&line.to_le_bytes());
    record.extend_from_slice(&(shown.len() as i64).to_le_bytes());
    record.extend_from_slice(shown.as_bytes());
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_read_as_it_is_written() {
        let record = Box::leak(stop_place_record(3, " --> src/main.cor:3:12\n").into_boxed_slice());
        // SAFETY: `record` is a leaked record `stop_place_record` wrote.
        let place = unsafe { StopPlace::at(record.as_ptr() as i64) };
        assert_eq!(place.line, 3);
        assert_eq!(place.shown, Some(" --> src/main.cor:3:12\n"));
        assert_eq!(place.with_line("modulo by zero"), "modulo by zero, at line 3");
        // SAFETY: 0 is no record.
        let none = unsafe { StopPlace::at(0) };
        assert_eq!((none.line, none.shown), (0, None));
        assert_eq!(none.with_line("modulo by zero"), "modulo by zero");
    }
}
