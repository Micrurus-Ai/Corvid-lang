//! Compare a program's printed answer with the interpreter's string.

pub fn answer(stdout: &[u8]) -> String {
    decode(std::str::from_utf8(stdout).expect("UTF-8 output"), cfg!(windows))
}

pub fn decode(stdout: &str, windows: bool) -> String {
    // Windows text mode expands every LF, including those inside a page.
    // Remove only the final printed newline, keeping the answer's own.
    let text = if windows {
        stdout.replace("\r\n", "\n")
    } else {
        stdout.to_owned()
    };
    text.strip_suffix('\n').expect("a printed answer ends with a newline").to_owned()
}
