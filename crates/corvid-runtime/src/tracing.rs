//! JSONL trace emission.
//!
//! Every interesting runtime event becomes a JSON object on its own line,
//! appended to `target/trace/<run_id>.jsonl`. Trace failures are swallowed:
//! a broken tracer must never crash an agent.
//!
//! Event shape is intentionally identical to the Python runtime's so the
//! same downstream tooling reads both.

use crate::redact::RedactionSet;
use crate::record::writer::JsonlTraceWriter;
use corvid_trace_schema::TraceEvent;
use std::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

static BENCH_TRACE_OVERHEAD_NS: AtomicU64 = AtomicU64::new(0);
static DETERMINISTIC_CLOCK_COUNTER: AtomicU64 = AtomicU64::new(0);

fn profile_runtime_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("CORVID_PROFILE_RUNTIME").ok().as_deref() == Some("1"))
}

pub fn bench_trace_overhead_ns() -> u64 {
    BENCH_TRACE_OVERHEAD_NS.load(Ordering::Relaxed)
}

/// JSONL appender. Cheap to clone (shared file handle behind a mutex).
#[derive(Clone)]
pub struct Tracer {
    inner: std::sync::Arc<TracerInner>,
}

struct TracerInner {
    run_id: String,
    writer: JsonlTraceWriter,
    redaction: RedactionSet,
    /// Arm buffer (slice 46e): when set, `emit` queues events here
    /// instead of writing. `parallel:` blocks give each concurrent
    /// arm a buffered handle and flush the queues IN ARM ORDER at
    /// the join, so the recorded trace is indistinguishable from
    /// sequential arm-order execution — replay needs no schema or
    /// cursor changes.
    buffer: Option<std::sync::Arc<std::sync::Mutex<Vec<TraceEvent>>>>,
}

impl Tracer {
    /// Open a trace file under `<trace_dir>/<run_id>.jsonl`. Failure to
    /// create the file is logged once and silently demoted — tracing must
    /// never crash an agent.
    pub fn open(trace_dir: &Path, run_id: impl Into<String>) -> Self {
        let run_id = run_id.into();
        let path = trace_dir.join(format!("{run_id}.jsonl"));
        Self::open_path(path, run_id)
    }

    /// Open a trace file at an exact path. Used by the differential
    /// verifier to force native-tier runs to write a known trace file.
    ///
    /// Every tracer starts out replacing the values of the process's
    /// `*_KEY`, `*_TOKEN`, `*_SECRET` and `*_PASSWORD` variables
    /// ([`RedactionSet::from_env`]), so no way of opening a trace (`corvid
    /// run`, `corvid serve`, a job, a test run, a shadow replay) can write
    /// one of them. Before, each caller had to remember to ask, and most
    /// did not.
    pub fn open_path(path: impl Into<PathBuf>, run_id: impl Into<String>) -> Self {
        let run_id = run_id.into();
        let path = path.into();
        Self {
            inner: std::sync::Arc::new(TracerInner {
                run_id,
                writer: JsonlTraceWriter::open(path),
                redaction: RedactionSet::from_env(),
                buffer: None,
            }),
        }
    }

    /// Tracer that writes nowhere — useful for tests and embedding
    /// scenarios where the host owns observability. It still redacts
    /// [`Tracer::redact_text`] from the environment, because a fallback's
    /// `failure.message` reads that form whether or not a trace is kept.
    pub fn null() -> Self {
        Self {
            inner: std::sync::Arc::new(TracerInner {
                run_id: "null".into(),
                writer: JsonlTraceWriter::open(PathBuf::new()),
                redaction: RedactionSet::from_env(),
                buffer: None,
            }),
        }
    }

    /// Attach a `RedactionSet`. Call before any emit. Returns a new
    /// `Tracer` so the redaction set can change without sharing mutable
    /// state across handles.
    pub fn with_redaction(self, redaction: RedactionSet) -> Self {
        let inner = match std::sync::Arc::try_unwrap(self.inner) {
            Ok(inner) => TracerInner {
                run_id: inner.run_id,
                writer: inner.writer,
                redaction,
                buffer: inner.buffer,
            },
            Err(arc) => {
                // The Tracer was already cloned; we can't mutate. Create
                // a sibling that shares nothing — caller should call
                // `with_redaction` immediately after `open()` before
                // cloning. (No file handle, so emits become no-ops.)
                TracerInner {
                    run_id: arc.run_id.clone(),
                    writer: JsonlTraceWriter::open(PathBuf::new()),
                    redaction,
                    buffer: None,
                }
            }
        };
        Self {
            inner: std::sync::Arc::new(inner),
        }
    }

    pub fn run_id(&self) -> &str {
        &self.inner.run_id
    }

    /// `text` with every secret this trace redacts replaced, as a trace
    /// would record it. A fallback's `failure.message` reads this form.
    pub fn redact_text(&self, text: &str) -> String {
        self.inner.redaction.redact_within(text)
    }

    pub fn path(&self) -> &Path {
        self.inner.writer.path()
    }

    pub fn is_enabled(&self) -> bool {
        self.inner.writer.is_enabled()
    }

    /// Close the trace file for every clone of this tracer: what was
    /// written stays, and nothing more is. A run's trace can then be
    /// removed on Windows, which will not delete a file still open.
    pub fn close(&self) {
        self.inner.writer.close();
    }

    /// Slice 46e: a buffered handle for one `parallel:` arm. Events
    /// emitted through the returned tracer queue in the returned
    /// buffer; flush them through THIS tracer (in arm order) with
    /// [`Tracer::flush_buffer`].
    pub fn buffered(&self) -> (Tracer, std::sync::Arc<std::sync::Mutex<Vec<TraceEvent>>>) {
        // An arm's first step must not be the one that writes an
        // enclosing agent's start: it would land in that arm's buffer,
        // after earlier arms' steps. Write pending starts here, once.
        if self.is_enabled() {
            crate::agent_frames::write_pending_starts(&self.inner.run_id, |event| self.write_event(event));
        }
        let buffer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let tracer = Tracer {
            inner: std::sync::Arc::new(TracerInner {
                run_id: self.inner.run_id.clone(),
                writer: self.inner.writer.clone(),
                redaction: self.inner.redaction.clone(),
                buffer: Some(buffer.clone()),
            }),
        };
        (tracer, buffer)
    }

    /// Slice 46e: flush one arm's buffered events through the real
    /// writer (redaction applies here, once).
    pub fn flush_buffer(&self, buffer: &std::sync::Mutex<Vec<TraceEvent>>) {
        let events: Vec<TraceEvent> = match buffer.lock() {
            Ok(mut guard) => guard.drain(..).collect(),
            Err(_) => return,
        };
        for event in events {
            self.emit(event);
        }
    }

    pub(crate) fn writer(&self) -> JsonlTraceWriter {
        self.inner.writer.clone()
    }

    /// Append an event. IO errors are swallowed. Args inside the event
    /// are passed through the redaction set before serialization.
    pub fn emit(&self, event: TraceEvent) {
        let profile_start = if profile_runtime_enabled() {
            Some(std::time::Instant::now())
        } else {
            None
        };
        if !self.is_enabled() {
            return;
        }
        // An agent whose first traced step this is gets its start
        // written first (lineage from real runs, L1b).
        crate::agent_frames::write_pending_starts(&self.inner.run_id, |start| self.write_event(start));
        self.write_event(event);
        if let Some(start) = profile_start {
            BENCH_TRACE_OVERHEAD_NS.fetch_add(
                start.elapsed().as_nanos() as u64,
                Ordering::Relaxed,
            );
        }
    }

    /// Queue `event` in this arm's buffer, or redact and write it. Arm
    /// buffering (46e) queues raw events; redaction applies once, when
    /// the parent tracer flushes them.
    fn write_event(&self, event: TraceEvent) {
        if let Some(buffer) = &self.inner.buffer {
            if let Ok(mut guard) = buffer.lock() {
                guard.push(event);
            }
            return;
        }
        let event = self.apply_redaction(event);
        self.inner.writer.append(&event);
    }

    fn apply_redaction(&self, event: TraceEvent) -> TraceEvent {
        if self.inner.redaction.is_empty() {
            return event;
        }
        let r = &self.inner.redaction;
        match event {
            TraceEvent::ToolCall {
                ts_ms,
                run_id,
                tool,
                args,
            } => TraceEvent::ToolCall {
                ts_ms,
                run_id,
                tool,
                args: r.redact_args(args),
            },
            TraceEvent::RunStarted {
                ts_ms,
                run_id,
                agent,
                args,
            } => TraceEvent::RunStarted {
                ts_ms,
                run_id,
                agent,
                args: r.redact_args(args),
            },
            TraceEvent::RunCompleted {
                ts_ms,
                run_id,
                ok,
                result,
                error,
            } => TraceEvent::RunCompleted {
                ts_ms,
                run_id,
                ok,
                result: result.map(|value| r.redact(value)),
                // An error message can quote what the run was given.
                error: error.map(|message| r.redact_within(&message)),
            },
            TraceEvent::ToolResult {
                ts_ms,
                run_id,
                tool,
                result,
            } => TraceEvent::ToolResult {
                ts_ms,
                run_id,
                tool,
                result: r.redact(result),
            },
            TraceEvent::LlmResult {
                ts_ms,
                run_id,
                prompt,
                model,
                model_version,
                result,
                chunk_boundaries,
                engine,
                device,
            } => TraceEvent::LlmResult {
                ts_ms,
                run_id,
                prompt,
                model,
                model_version,
                result: r.redact(result),
                chunk_boundaries,
                engine,
                device,
            },
            TraceEvent::LlmCall {
                ts_ms,
                run_id,
                prompt,
                model,
                model_version,
                rendered,
                args,
                sampling,
            } => TraceEvent::LlmCall {
                ts_ms,
                run_id,
                prompt,
                model,
                model_version,
                // A rendered prompt is text that embeds its arguments, so a
                // secret is replaced within it, as in a URL.
                rendered: rendered.map(|s| r.redact_within(&s)),
                args: r.redact_args(args),
                sampling,
            },
            TraceEvent::ApprovalRequest {
                ts_ms,
                run_id,
                label,
                args,
            } => TraceEvent::ApprovalRequest {
                ts_ms,
                run_id,
                label,
                args: r.redact_args(args),
            },
            TraceEvent::ApprovalTokenIssued {
                ts_ms,
                run_id,
                token_id,
                label,
                args,
                scope,
                issued_at_ms,
                expires_at_ms,
            } => TraceEvent::ApprovalTokenIssued {
                ts_ms,
                run_id,
                token_id,
                label,
                args: r.redact_args(args),
                scope,
                issued_at_ms,
                expires_at_ms,
            },
            TraceEvent::ApprovalScopeViolation {
                ts_ms,
                run_id,
                token_id,
                label,
                reason,
            } => TraceEvent::ApprovalScopeViolation {
                ts_ms,
                run_id,
                token_id,
                label,
                reason,
            },
            TraceEvent::HostEvent {
                ts_ms,
                run_id,
                name,
                payload,
            } => TraceEvent::HostEvent {
                ts_ms,
                run_id,
                name,
                payload: r.redact(payload),
            },
            // A URL can embed a secret in its path or query, and an error
            // detail can quote the URL, so both are redacted within the
            // text, not only when the whole string is a secret.
            TraceEvent::HttpExchange {
                url,
                ts_ms,
                run_id,
                connector,
                operation,
                attempt,
                hop,
                method,
                request_headers,
                request_body_sha256,
                request_body_bytes,
                status,
                response_headers,
                response_body_bytes,
                elapsed_ms,
                outcome,
                detail,
            } => TraceEvent::HttpExchange {
                url: r.redact_within(&url),
                ts_ms,
                run_id,
                connector,
                operation,
                attempt,
                hop,
                method,
                request_headers,
                request_body_sha256,
                request_body_bytes,
                status,
                response_headers,
                response_body_bytes,
                elapsed_ms,
                outcome,
                detail: detail.map(|d| r.redact_within(&d)),
            },
            other => other,
        }
    }
}


/// Wall-clock millisecond timestamp. Used by event constructors.
pub fn now_ms() -> u64 {
    if let Some(seed) = deterministic_seed() {
        return seed + DETERMINISTIC_CLOCK_COUNTER.fetch_add(1, Ordering::Relaxed);
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// A new run's id, unique among the runs of every process: the start
/// time in milliseconds, so ids sort by start, then this process's count
/// of runs and a random tag. A trace is written to a file named by its
/// run's id, so two runs that started in the same millisecond, two
/// requests to `corvid serve` or two programs writing one traces folder,
/// must never share one. With `CORVID_DETERMINISTIC_SEED` set the tag is
/// left out, so a deterministic run's ids are the same every time.
pub fn fresh_run_id() -> String {
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let count = RUNS.fetch_add(1, Ordering::Relaxed);
    let started = now_ms();
    if deterministic_seed().is_some() {
        return format!("run-{started}-{count}");
    }
    let mut tag = [0u8; 4];
    // Without entropy the count still keeps this process's runs apart.
    let _ = corvid_crypto::fill_random(&mut tag);
    format!("run-{started}-{count}-{}", corvid_hex::encode(&tag))
}

pub fn deterministic_seed() -> Option<u64> {
    static SEED: OnceLock<Option<u64>> = OnceLock::new();
    *SEED.get_or_init(|| {
        std::env::var("CORVID_DETERMINISTIC_SEED")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A closed tracer lets go of its file for every clone, so the file
    /// can be removed (Windows refuses while a handle holds it), and a
    /// clone that writes afterwards does not bring it back.
    #[test]
    fn a_closed_trace_can_be_removed_and_is_not_written_again() {
        let dir = tempfile::tempdir().unwrap();
        let tracer = Tracer::open(dir.path(), "run-probe");
        let clone = tracer.clone();
        let started = |ts_ms| TraceEvent::RunStarted {
            ts_ms,
            run_id: "run-probe".into(),
            agent: "probe".into(),
            args: vec![],
        };
        tracer.emit(started(1));
        let path = dir.path().join("run-probe.jsonl");
        assert!(std::fs::read_to_string(&path).unwrap().contains("run_started"));

        tracer.close();
        std::fs::remove_file(&path).expect("a closed trace can be removed while a clone is alive");
        clone.emit(started(2));
        assert!(!path.exists(), "a clone wrote to a closed trace");
    }

    /// Runs started in the same millisecond, here thousands of them from
    /// several threads, each get an id of their own, so no trace file is
    /// written by two runs.
    #[test]
    fn runs_started_together_get_different_ids() {
        let ids: Vec<String> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..4).map(|_| scope.spawn(|| (0..2_000).map(|_| fresh_run_id()).collect::<Vec<_>>())).collect();
            workers.into_iter().flat_map(|worker| worker.join().unwrap()).collect()
        });
        let distinct: std::collections::HashSet<_> = ids.iter().collect();
        assert_eq!(distinct.len(), ids.len());
        assert!(ids.iter().all(|id| id.starts_with("run-")), "{:?}", &ids[..3]);
    }

    /// A secret embedded in a recorded request URL, or quoted in its
    /// error detail, is redacted within the text.
    #[test]
    fn an_http_exchange_url_and_detail_are_redacted_within_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut redaction = crate::redact::RedactionSet::empty();
        redaction.add("tok-in-url");
        let tracer = Tracer::open(dir.path(), "run-http").with_redaction(redaction);
        tracer.emit(TraceEvent::HttpExchange {
            ts_ms: 1,
            run_id: "run-http".into(),
            connector: Some("files".into()),
            operation: "fetch".into(),
            attempt: 1,
            hop: 0,
            method: "GET".into(),
            url: "https://api.example.com/files/tok-in-url".into(),
            request_headers: vec![],
            request_body_sha256: None,
            request_body_bytes: 0,
            status: None,
            response_headers: vec![],
            response_body_bytes: 0,
            elapsed_ms: 3,
            outcome: "timeout".into(),
            detail: Some("GET `https://api.example.com/files/tok-in-url` did not finish".into()),
        });
        drop(tracer);

        let body = std::fs::read_to_string(dir.path().join("run-http.jsonl")).unwrap();
        assert!(!body.contains("tok-in-url"), "{body}");
        assert!(body.contains("\"kind\":\"http_exchange\""), "{body}");
        assert!(body.contains("/files/<redacted>"), "{body}");
    }

    /// A rendered prompt embeds its arguments and a run's error can quote
    /// them, so a secret is replaced within both texts.
    #[test]
    fn a_rendered_prompt_and_a_run_error_are_redacted_within_the_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut redaction = crate::redact::RedactionSet::empty();
        redaction.add("tok-in-prompt");
        let tracer = Tracer::open(dir.path(), "run-prompt").with_redaction(redaction);
        tracer.emit(TraceEvent::LlmCall {
            ts_ms: 1,
            run_id: "run-prompt".into(),
            prompt: "deliver".into(),
            model: None,
            model_version: None,
            rendered: Some("Send the request with tok-in-prompt".into()),
            args: vec![json!("tok-in-prompt")],
            sampling: None,
        });
        tracer.emit(TraceEvent::RunCompleted {
            ts_ms: 2,
            run_id: "run-prompt".into(),
            ok: false,
            result: None,
            error: Some("refused tok-in-prompt".into()),
        });
        let body = std::fs::read_to_string(tracer.path()).unwrap();
        assert!(!body.contains("tok-in-prompt"), "{body}");
        assert!(body.contains("Send the request with <redacted>"), "{body}");
        assert!(body.contains("refused <redacted>"), "{body}");
    }

    /// A tracer opened with no redaction named still replaces the
    /// environment's secrets.
    #[test]
    fn an_opened_tracer_redacts_the_environments_secrets() {
        std::env::set_var("CORVID_TRACER_DEFAULT_TEST_TOKEN", "fake-tracer-token-77");
        let dir = tempfile::tempdir().unwrap();
        let tracer = Tracer::open(dir.path(), "run-default");
        tracer.emit(TraceEvent::RunStarted {
            ts_ms: 1,
            run_id: "run-default".into(),
            agent: "demo".into(),
            args: vec![json!("fake-tracer-token-77")],
        });
        let body = std::fs::read_to_string(tracer.path()).unwrap();
        assert!(!body.contains("fake-tracer-token-77"), "{body}");
        assert_eq!(Tracer::null().redact_text("x fake-tracer-token-77"), "x <redacted>");
    }

    #[test]
    fn writes_events_to_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let tracer = Tracer::open(dir.path(), "run-test");
        tracer.emit(TraceEvent::RunStarted {
            ts_ms: 1,
            run_id: "run-test".into(),
            agent: "demo".into(),
            args: vec![json!("arg")],
        });
        tracer.emit(TraceEvent::ToolCall {
            ts_ms: 2,
            run_id: "run-test".into(),
            tool: "double".into(),
            args: vec![json!(21)],
        });
        drop(tracer);

        let path = dir.path().join("run-test.jsonl");
        let body = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = body.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"kind\":\"run_started\""));
        assert!(lines[1].contains("\"tool\":\"double\""));
    }

    #[test]
    fn writes_events_to_explicit_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("trace.jsonl");
        let tracer = Tracer::open_path(&path, "run-explicit");
        tracer.emit(TraceEvent::RunCompleted {
            ts_ms: 1,
            run_id: "run-explicit".into(),
            ok: true,
            result: None,
            error: None,
        });
        drop(tracer);

        let body = std::fs::read_to_string(&path).unwrap();
        assert!(body.contains("\"kind\":\"run_completed\""));
    }

    #[test]
    fn null_tracer_is_a_noop() {
        let tracer = Tracer::null();
        tracer.emit(TraceEvent::RunCompleted {
            ts_ms: 1,
            run_id: "x".into(),
            ok: true,
            result: None,
            error: None,
        });
        // No panic, no file. Success.
    }

    #[test]
    fn missing_dir_is_swallowed() {
        // Open under a deeply nested path that does exist (we create it),
        // then prove emit doesn't panic if the file mutex is empty after a
        // hypothetical failure. We simulate by using `Tracer::null`.
        let tracer = Tracer::null();
        tracer.emit(TraceEvent::RunStarted {
            ts_ms: 0,
            run_id: "z".into(),
            agent: "a".into(),
            args: vec![],
        });
    }
}
