use corvid_trace_schema::{append_event_beside, TraceEvent};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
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
                file: Mutex::new(file),
            }),
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.inner.path
    }

    pub(crate) fn is_enabled(&self) -> bool {
        if let Ok(guard) = self.inner.file.lock() {
            guard.is_some()
        } else {
            false
        }
    }

    /// Flush and close the file, so it can be removed; later appends
    /// write nothing. Windows refuses to delete a file any handle still
    /// holds open, and every clone of a tracer shares this one.
    pub(crate) fn close(&self) {
        if let Ok(mut guard) = self.inner.file.lock() {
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
