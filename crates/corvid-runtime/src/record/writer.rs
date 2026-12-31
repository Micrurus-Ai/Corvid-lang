use corvid_trace_schema::{append_event_line_beside, append_event_value_beside, serialize_event_line, TraceEvent};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once};

/// Say that a run is not recorded, or no longer is. A trace that cannot be
/// written never stops a program, and whoever reads the traces has to know
/// that some are missing. Each of the two is said once: a server opens a
/// trace for every request.
fn say_once(said: &Once, what: &str, path: &Path, why: &std::io::Error) {
    said.call_once(|| crate::say!("corvid: warning: {what}: the trace `{}` cannot be written ({why}). The program goes on without it", path.display()));
}
static NOT_OPENED: Once = Once::new();
static NOT_WRITTEN: Once = Once::new();

#[derive(Clone)]
pub(crate) struct JsonlTraceWriter {
    inner: Arc<JsonlTraceWriterInner>,
}

struct JsonlTraceWriterInner {
    path: PathBuf,
    /// Where the trace's large values are kept (large values LV-1).
    values: PathBuf,
    file: Mutex<Option<BufWriter<std::fs::File>>>,
    /// Whether `file` still holds the open file, read without the lock:
    /// a compiled agent asks on every call whether its run is traced.
    open: AtomicBool,
}

impl JsonlTraceWriter {
    pub(crate) fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let file = (|| -> std::io::Result<std::fs::File> {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&path)
        })()
        // An empty path is a tracer that is to write nowhere.
        .inspect_err(|why| if !path.as_os_str().is_empty() { say_once(&NOT_OPENED, "nothing is recorded", &path, why) })
        .ok()
        .map(BufWriter::new);
        Self {
            inner: Arc::new(JsonlTraceWriterInner {
                values: corvid_trace_schema::large_values::values_dir(&path),
                path,
                open: AtomicBool::new(file.is_some()),
                file: Mutex::new(file),
            }),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.inner.path
    }

    pub(crate) fn is_enabled(&self) -> bool {
        self.inner.open.load(Ordering::Acquire)
    }

    /// Flush and close the file, so it can be removed; later appends
    /// write nothing. Windows refuses to delete a file any handle still
    /// holds open, and every clone of a tracer shares this one.
    pub(crate) fn close(&self) {
        if let Ok(mut guard) = self.inner.file.lock() {
            self.inner.open.store(false, Ordering::Release);
            if let Some(mut file) = guard.take() {
                let _ = file.flush();
            }
        }
    }

    /// Append `event` with every secret in `redaction` replaced inside
    /// every string it holds, whatever kind of event it is: the one way
    /// an event reaches a trace file. The event is serialized once; only
    /// a line that holds a secret is rewritten.
    pub(crate) fn append(&self, event: &TraceEvent, redaction: &crate::redact::RedactionSet) {
        if let Ok(mut guard) = self.inner.file.lock() {
            if let Some(file) = guard.as_mut() {
                let Ok(line) = serialize_event_line(event) else { return };
                let written = match redaction.redact_event_line(event, &line) {
                    Some(redacted) => append_event_value_beside(file, redacted, &self.inner.values),
                    None => append_event_line_beside(file, event, line, &self.inner.values),
                };
                if let Err(why) = written.and_then(|()| file.flush()) {
                    say_once(&NOT_WRITTEN, "some of what ran is not recorded", &self.inner.path, &why);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn asking_whether_a_trace_is_kept_waits_on_no_writer() {
        let dir = tempfile::tempdir().unwrap();
        let writer = JsonlTraceWriter::open(dir.path().join("trace.jsonl"));
        // Another write holds the file; a compiled agent asking whether its
        // run is traced must not wait for it, since every call asks.
        let held = writer.inner.file.lock().unwrap();
        let (answer, answered) = std::sync::mpsc::channel();
        let asking = writer.clone();
        std::thread::spawn(move || answer.send(asking.is_enabled()).unwrap());
        let kept = answered.recv_timeout(Duration::from_secs(2));
        drop(held);
        assert_eq!(kept, Ok(true), "asking waited on the writer's lock");

        writer.close();
        assert!(!writer.is_enabled(), "a closed trace is no longer kept");
        let nowhere = JsonlTraceWriter::open(PathBuf::new());
        assert!(!nowhere.is_enabled(), "a trace that could not open is not kept");
    }
}
