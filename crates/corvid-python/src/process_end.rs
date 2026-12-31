//! What Python may do to the server that holds it.
//!
//! A server answers other people too, so one request's function must not
//! end it for everybody, and must not take it down without a word:
//!
//! - `os._exit` ends the process at once, with nothing said. In a server it
//!   ends that function's call instead, with an error that says so. A
//!   process Python forked is its own to end.
//! - A crash in a Python package cannot be undone. Python's `faulthandler`
//!   writes where it happened to the process's error stream before the
//!   process goes: the file, line and function of each frame, no values.
//!
//! A program run by a command, or built, keeps Python's own `os._exit`.

use std::ffi::CStr;

use pyo3::prelude::*;

/// Hold Python to that, from now on. Called before Python's `sys.stderr`
/// is replaced, since `faulthandler` writes to the process's own stream.
pub fn hold_in_a_server() -> PyResult<()> {
    Python::attach(|py| {
        PyModule::from_code(py, GUARD, c"<corvid>", c"corvid_process_end")?.getattr("install")?.call0()?;
        Ok(())
    })
}

const GUARD: &CStr = cr#"
import faulthandler, os, sys

server, end_at_once = os.getpid(), os._exit

def end_the_call(status):
    if os.getpid() != server:
        end_at_once(status)
    raise SystemExit(f"os._exit({status!r}) was called in a server, where it ends this call and not the server")

def install():
    os._exit = end_the_call
    try:
        faulthandler.enable(sys.stderr)
    except Exception:
        pass  # no error stream of the process's own to write to
"#;
