//! Python's error stream, handed to the process that holds Python.
//!
//! A server's log is read and shared, so every line of it has its secrets
//! replaced by the runtime. What Python writes to `sys.stderr` (a
//! traceback, a `logging` line, a debugging `print`) would go round that,
//! straight to the process's own stream. A server therefore gives the
//! plugin its writer, and `sys.stderr` becomes a text stream like the one
//! Python makes, whose bytes go there.
//!
//! A process that is given a writer is a server, which answers other people
//! too, so two more things are held here:
//!
//! - `os._exit` ends the process at once, with nothing said. One request's
//!   function would end the server for everybody, so here it ends that
//!   function's call instead, with an error that says so. A process Python
//!   forked is its own to end.
//! - A crash in a Python package cannot be undone. Python's `faulthandler`
//!   writes where it happened to the process's error stream before the
//!   process goes: the file, line and function of each frame, no values.
//!
//! What does not pass through `sys.stderr` is not seen here: a C
//! extension that writes to the process's error stream itself, and a
//! program Python starts, which inherits it.

use std::ffi::CStr;
use std::sync::OnceLock;

use pyo3::prelude::*;
use pyo3::types::PyBytes;

/// Takes UTF-8 text of the given length, without its last line ending.
pub type ErrorWriter = unsafe extern "C" fn(*const u8, usize);

static WRITER: OnceLock<ErrorWriter> = OnceLock::new();

/// Make `sys.stderr` write through `writer`, from now on.
pub fn write_through(writer: ErrorWriter) -> PyResult<()> {
    let _ = WRITER.set(writer);
    Python::attach(|py| {
        let module = PyModule::from_code(py, STREAM, c"<corvid>", c"corvid_error_stream")?;
        module.getattr("install")?.call1((wrap_pyfunction!(write, py)?,))?;
        Ok(())
    })
}

#[pyfunction]
fn write(text: &Bound<'_, PyBytes>) {
    let text = String::from_utf8_lossy(text.as_bytes());
    if let Some(writer) = WRITER.get() {
        unsafe { writer(text.as_ptr(), text.len()) }
    }
}

/// What is written is held until it ends a line, then handed over whole.
/// `print(key)` writes the key and then the line ending, so a key of
/// several lines arrives in one piece and is recognised; line by line it
/// would not be. Text that never ends a line is handed over once it is
/// long, up to its last whole line where it has one.
///
/// `fileno` is the process's own stream, so a program Python starts with
/// `stderr=sys.stderr` still has one to write to.
const STREAM: &CStr = cr#"
import faulthandler, io, os, sys

LONGEST_HELD = 64 * 1024

class ErrorLog(io.RawIOBase):
    name = "<stderr>"

    def __init__(self, write, own):
        self._write, self._own, self._held = write, own, b""

    def writable(self):
        return True

    def fileno(self):
        if self._own is None:
            raise io.UnsupportedOperation("fileno")
        return self._own.fileno()

    def write(self, data):
        data = bytes(data)
        held = self._held + data
        self._held = b""
        if held.endswith(b"\n"):
            self._write(held[:-1])
        elif len(held) > LONGEST_HELD:
            whole, line_end, rest = held.rpartition(b"\n")
            self._write(whole if line_end else rest)
            self._held = rest if line_end else b""
        else:
            self._held = held
        return len(data)

server, end_at_once = os.getpid(), os._exit

def end_the_call(status):
    if os.getpid() != server:
        end_at_once(status)
    raise SystemExit(f"os._exit({status!r}) was called in a server, where it ends this call and not the server")

def install(write):
    os._exit = end_the_call
    try:
        faulthandler.enable(sys.stderr)
    except Exception:
        pass  # no error stream of the process's own to write to
    stream = io.BufferedWriter(ErrorLog(write, sys.stderr))
    sys.stderr = io.TextIOWrapper(stream, encoding="utf-8", errors="backslashreplace", line_buffering=True)
"#;
