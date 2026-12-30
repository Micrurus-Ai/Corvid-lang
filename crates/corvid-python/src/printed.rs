//! What Python prints reaches the process's output as it is printed.
//!
//! Python holds what it prints to a pipe or a file until its buffer is
//! full or it shuts down. This plugin never shuts Python down (the
//! process may be ending while a call still runs), so without this what a
//! function printed was lost whenever the output was not a terminal.
//!
//! In a program that ran Python before Corvid was loaded into it, that
//! Python's output is the host's own, and is left as the host set it.

use std::sync::OnceLock;

use pyo3::prelude::*;

/// Whether this plugin started Python, so its output is ours to arrange.
static STARTED_HERE: OnceLock<bool> = OnceLock::new();

/// Start Python, once, with each printed line written as it ends.
pub fn start_python() {
    STARTED_HERE.get_or_init(|| {
        let running = unsafe { pyo3::ffi::Py_IsInitialized() } != 0;
        Python::initialize();
        if !running {
            Python::attach(|py| {
                let set = || -> PyResult<()> {
                    let options = pyo3::types::PyDict::new(py);
                    options.set_item("line_buffering", true)?;
                    py.import("sys")?.getattr("stdout")?.getattr("reconfigure")?.call((), Some(&options))?;
                    Ok(())
                };
                // A process with no standard output has nothing to arrange.
                let _ = set();
            });
        }
        !running
    });
}

/// Write what was printed and not ended with a line, once a call is over.
pub fn write_what_is_held() {
    if STARTED_HERE.get() == Some(&true) {
        Python::attach(|py| {
            let _ = py.import("sys").and_then(|sys| sys.getattr("stdout")).and_then(|out| out.call_method0("flush"));
        });
    }
}
