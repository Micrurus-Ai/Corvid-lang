pub(crate) mod interception;
pub(crate) mod writer;

use std::path::Path;

use crate::tracing::Tracer;
use corvid_trace_schema::WRITER_INTERPRETER;
use writer::JsonlTraceWriter;

/// How `corvid run` tells a compiled program which source file its trace
/// is a run of, beside `CORVID_TRACE_PATH`. The value goes in the trace's
/// header as it is; see [`Recorder::with_source_path`].
pub const TRACE_SOURCE_ENV: &str = "CORVID_TRACE_SOURCE";

/// How `corvid run` tells a compiled program the id of the run it records,
/// beside `CORVID_TRACE_PATH`: the id the trace file is named for, so the
/// run's id and its file's name agree, as an interpreter run's do, and
/// `corvid observe` and `corvid replay` find the run by either.
pub const TRACE_RUN_ID_ENV: &str = "CORVID_TRACE_RUN_ID";

#[derive(Clone)]
pub struct Recorder {
    run_id: String,
    schema_writer: &'static str,
    /// The program the run is of, as the trace's header names it.
    source_path: Option<String>,
    writer: JsonlTraceWriter,
    /// The secrets every event it writes has replaced: its tracer's, or
    /// the environment's for a recorder opened on its own.
    redaction: crate::redact::RedactionSet,
}

impl Recorder {
    pub fn for_tracer(tracer: &Tracer, schema_writer: &'static str) -> Option<Self> {
        if !tracer.is_enabled() {
            return None;
        }
        Some(Self::from_writer(tracer.writer(), tracer.run_id(), schema_writer, tracer.redaction().clone()))
    }

    pub fn open(path: &Path, run_id: impl Into<String>) -> Self {
        Self::open_with_writer(path, run_id, WRITER_INTERPRETER)
    }

    pub fn open_with_writer(
        path: &Path,
        run_id: impl Into<String>,
        schema_writer: &'static str,
    ) -> Self {
        Self::from_writer(writer::JsonlTraceWriter::open(path), run_id, schema_writer, crate::redact::RedactionSet::from_env())
    }

    fn from_writer(
        writer: JsonlTraceWriter,
        run_id: impl Into<String>,
        schema_writer: &'static str,
        redaction: crate::redact::RedactionSet,
    ) -> Self {
        Self {
            run_id: run_id.into(),
            schema_writer,
            source_path: None,
            writer,
            redaction,
        }
    }

    /// Name the program this run is of in the trace's header, so
    /// `corvid replay <trace>` finds it without being told. A path that
    /// is not absolute is read from the trace file's directory.
    pub fn with_source_path(mut self, source_path: Option<String>) -> Self {
        self.source_path = source_path;
        self
    }

    pub fn is_enabled(&self) -> bool {
        self.writer.is_enabled()
    }

    pub fn path(&self) -> &Path {
        self.writer.path()
    }

    pub fn emit_schema_header(&self) {
        let event = interception::schema_header(
            &self.run_id,
            self.schema_writer,
            build_commit_sha(),
            self.source_path.clone(),
        );
        self.writer.append(&event, &self.redaction);
    }

    pub fn emit_seed_read(&self, purpose: &str, value: u64) {
        let event = interception::seed_read(&self.run_id, purpose, value);
        self.writer.append(&event, &self.redaction);
    }

    pub fn emit_clock_read(&self, source: &str, value: i64) {
        let event = interception::clock_read(&self.run_id, source, value);
        self.writer.append(&event, &self.redaction);
    }

    pub fn emit_host_event(&self, name: &str, payload: serde_json::Value) {
        let event = interception::host_event(&self.run_id, name, payload);
        self.writer.append(&event, &self.redaction);
    }
}

fn build_commit_sha() -> Option<String> {
    option_env!("CORVID_GIT_SHA")
        .or(option_env!("GIT_SHA"))
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::Recorder;
    use corvid_trace_schema::{
        read_events_from_path, validate_supported_schema, TraceEvent, SCHEMA_VERSION,
        WRITER_INTERPRETER, WRITER_NATIVE,
    };

    #[test]
    fn recorder_writes_header_and_seed_events() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("record.jsonl");
        let recorder = Recorder::open(&path, "run-record");
        recorder.emit_schema_header();
        recorder.emit_seed_read("rollout_cohort", 42);
        recorder.emit_clock_read("wall", 123);
        drop(recorder);

        let events = read_events_from_path(&path).unwrap();
        validate_supported_schema(&events).unwrap();
        match &events[0] {
            TraceEvent::SchemaHeader {
                version,
                writer,
                run_id,
                ..
            } => {
                assert_eq!(*version, SCHEMA_VERSION);
                assert_eq!(writer, WRITER_INTERPRETER);
                assert_eq!(run_id, "run-record");
            }
            other => panic!("expected schema header, got {other:?}"),
        }
        match &events[1] {
            TraceEvent::SeedRead { purpose, value, .. } => {
                assert_eq!(purpose, "rollout_cohort");
                assert_eq!(*value, 42);
            }
            other => panic!("expected seed read, got {other:?}"),
        }
        match &events[2] {
            TraceEvent::ClockRead { source, value, .. } => {
                assert_eq!(source, "wall");
                assert_eq!(*value, 123);
            }
            other => panic!("expected clock read, got {other:?}"),
        }
    }

    #[test]
    fn recorder_can_write_native_schema_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("native.jsonl");
        let recorder = Recorder::open_with_writer(&path, "run-native", WRITER_NATIVE);
        recorder.emit_schema_header();
        drop(recorder);

        let events = read_events_from_path(&path).unwrap();
        validate_supported_schema(&events).unwrap();
        match &events[0] {
            TraceEvent::SchemaHeader { writer, run_id, .. } => {
                assert_eq!(writer, WRITER_NATIVE);
                assert_eq!(run_id, "run-native");
            }
            other => panic!("expected schema header, got {other:?}"),
        }
    }
}
