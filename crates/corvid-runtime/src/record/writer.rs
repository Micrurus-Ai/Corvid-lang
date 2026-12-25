use corvid_trace_schema::{append_event_beside, TraceEvent};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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

    pub(crate) fn append(&self, event: &TraceEvent) {
        if let Ok(mut guard) = self.inner.file.lock() {
            if let Some(file) = guard.as_mut() {
                let _ = append_event_beside(file, event, &self.inner.values);
                let _ = file.flush();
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
