//! One run trace per served request (lineage L3b).
//!
//! A program that declares
//!
//! ```text
//! traces:
//!     location: env("TRACE_DIR")
//!     keep: 720 hours
//! ```
//!
//! has each request recorded as its own run under `location:`. The run's
//! first event names the route (`ROUTE_REQUEST_EVENT`), so its lineage is
//! rooted at `POST /cards` rather than the handler agent the route runs
//! through. The run id is returned in the `Corvid-Run` response header,
//! so a slow save seen in the browser can be looked up as the run that
//! served it.
//!
//! A trace holds what people sent, so it is kept no longer than `keep:`:
//! files past it are deleted when the server starts and every hour after.
//! The directory is created private to the server's user on Unix
//! (`corvid_runtime::trace_directory`).
//! `traces: none` records nothing, and this module is never built.
//!
//! What the server's environment asks for wins over the declaration, as a
//! built server reads it (`corvid_runtime::trace_switch`). With recording
//! off nothing is recorded or sent. A file the environment names holds
//! every request, whatever the program declares; it is the operator's, so
//! it is never swept, and nothing is sent to a collector from it. Either
//! way the block's folder is not made, and one that is there already is
//! still swept ([`sweep_while_serving`]): what the program recorded before
//! is kept no longer than it says.

use corvid_runtime::trace_directory::TraceDirectory;
use corvid_runtime::trace_switch::Recording;
use corvid_runtime::tracing::Tracer;
use corvid_runtime::{fresh_run_id, Runtime};
use corvid_trace_schema::TraceEvent;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// The response header carrying the request's run id.
pub(super) const RUN_HEADER: &str = "corvid-run";

/// Where served requests are recorded, and for how long.
#[derive(Debug)]
pub(super) struct RequestTraces {
    place: Place,
    /// The program each trace's header names: the way from the traces
    /// directory to the source, as `corvid run` writes it.
    program: String,
    /// The queue each finished request's run is sent to its collector
    /// through, when the block declares `export:` (lineage L4).
    exports: Option<ExportQueue>,
}

/// Where each request's run is written.
#[derive(Debug)]
enum Place {
    /// A file of its own in the declared directory.
    Directory(Arc<TraceDirectory>),
    /// The one file the environment names, after the runs before it.
    File(PathBuf),
}

/// How many finished runs may wait to be sent. A slow or absent collector
/// must not grow the server's memory without bound, so past this many the
/// newest are dropped and counted.
const EXPORT_QUEUE: usize = 256;

/// How many runs are sent to the collector at once. One at a time, a
/// collector that cannot be reached held each run behind the one before,
/// so the sixth run was said only after six failed connects (#1149); with
/// several at once each run is said within the connect bound of its
/// request, and the server still holds only so many connections to a slow
/// collector.
const EXPORTS_AT_ONCE: usize = 8;

/// One task takes finished runs from a bounded queue, in order, and sends
/// up to [`EXPORTS_AT_ONCE`] of them to the collector at a time; it starts
/// with the first export, inside the server's runtime.
#[derive(Debug)]
struct ExportQueue {
    exporter: corvid_runtime::run_export::RunExporter,
    sender: std::sync::Mutex<Option<tokio::sync::mpsc::Sender<std::path::PathBuf>>>,
    worker: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    dropped: std::sync::atomic::AtomicUsize,
}

impl ExportQueue {
    fn new(exporter: corvid_runtime::run_export::RunExporter) -> Self {
        Self { exporter, sender: Default::default(), worker: Default::default(), dropped: Default::default() }
    }

    fn send(&self, trace: std::path::PathBuf) {
        let mut sender = self.sender.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut worker = self.worker.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if sender.is_none() && worker.is_none() {
            let (tx, mut rx) = tokio::sync::mpsc::channel::<std::path::PathBuf>(EXPORT_QUEUE);
            let exporter = self.exporter.clone();
            *worker = Some(tokio::spawn(async move {
                let mut sending = tokio::task::JoinSet::new();
                while let Some(trace) = rx.recv().await {
                    while sending.len() >= EXPORTS_AT_ONCE {
                        sending.join_next().await;
                    }
                    let exporter = exporter.clone();
                    sending.spawn(async move {
                        if let Err(error) = exporter.export_run(&trace).await {
                            eprintln!("corvid serve: could not export the run `{}`: {error}", trace.display());
                        }
                    });
                }
                // The queue is closed: every run taken from it is sent,
                // or said, before the server stops.
                while sending.join_next().await.is_some() {}
            }));
            *sender = Some(tx);
        }
        let Some(tx) = sender.as_ref() else { return };
        if tx.try_send(trace).is_err() {
            let dropped = self.dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            if dropped == 1 || dropped.is_power_of_two() {
                eprintln!("corvid serve: the collector is behind; {dropped} finished run(s) were not exported");
            }
        }
    }

    /// Stop taking runs and wait for the ones queued to be sent.
    async fn drain(&self) {
        drop(self.sender.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take());
        let worker = self.worker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        if let Some(worker) = worker {
            let _ = worker.await;
        }
    }
}

/// A streamed answer being sent, then what sends its run on: dropped in
/// this order, so the stream's own end is in the trace first.
struct StreamSent {
    events: axum::body::BodyDataStream,
    _export: ExportsWhenDropped,
}

/// Sends the run recorded at its path on when dropped.
struct ExportsWhenDropped(std::sync::Arc<RequestTraces>, std::path::PathBuf);

impl Drop for ExportsWhenDropped {
    fn drop(&mut self) {
        // Dropped with the server itself, there is no runtime left to send
        // from.
        if tokio::runtime::Handle::try_current().is_ok() {
            self.0.export_finished(std::mem::take(&mut self.1));
        }
    }
}

impl RequestTraces {
    /// The source's `traces:` block as the server records it, or `None`
    /// for `traces: none` (the checker requires a `traces:` with any
    /// `server`), for the program at `program`. `recording`, what the
    /// environment asks for, wins over it. Fails when the location
    /// cannot be read or made.
    pub(super) fn from_source(recording: &Recording, source: &str, program: &std::path::Path) -> Result<Option<Self>, String> {
        match recording {
            Recording::Off => return Ok(None),
            Recording::InFile(file) => {
                let program = corvid_driver::source_for_trace(program, &recording.folder(std::path::Path::new("")));
                return Ok(Some(RequestTraces { place: Place::File(file.clone()), program, exports: None }));
            }
            Recording::AsUsual => {}
        }
        let Some(declared) = declared_in(source)? else { return Ok(None) };
        let exports = match &declared.recording.export {
            Some(export) => {
                // The collector's credential, by the lowering every tier
                // uses (collector credentials CC-2).
                let auth = export.auth.as_ref().map(|auth| corvid_runtime::connectors::auth_from_ir(&corvid_ir::lower_connector_auth(auth)));
                // The collector is reached trusting what the project's
                // `[http] trust` names, as every other call is.
                let trust = corvid_driver::load_http_trust(program)?;
                Some(ExportQueue::new(corvid_runtime::run_export::RunExporter::from_endpoint_env(&export.endpoint_env, auth.as_ref(), "corvid-serve", &trust)?))
            }
            None => None,
        };
        let directory = Arc::new(TraceDirectory::open(&declared.location, declared.keep)?);
        // Each trace names the program it is a run of the way `corvid run`
        // names it, so `corvid replay <trace>` needs no `--source`.
        let program = corvid_driver::source_for_trace(program, directory.dir());
        Ok(Some(RequestTraces { place: Place::Directory(directory), program, exports }))
    }

    /// Queue the finished run recorded at `trace` for the declared
    /// collector, so the response never waits on it. A failure, or a full
    /// queue, is reported and the request is unaffected.
    pub(super) fn export_finished(&self, trace: std::path::PathBuf) {
        if let Some(exports) = &self.exports {
            exports.send(trace);
        }
    }

    /// [`RequestTraces::export_finished`], once `response` has been sent:
    /// at once for an answer already made, and when a streamed one ends,
    /// since its run ends with it and not when its first byte is sent.
    pub(super) fn export_when_sent(self: &std::sync::Arc<Self>, trace: std::path::PathBuf, response: axum::response::Response) -> axum::response::Response {
        use axum::http::header::CONTENT_TYPE;
        let streamed = response.headers().get(CONTENT_TYPE).is_some_and(|kind| kind.as_bytes().starts_with(b"text/event-stream"));
        if self.exports.is_none() || !streamed {
            self.export_finished(trace);
            return response;
        }
        let export = ExportsWhenDropped(self.clone(), trace);
        response.map(|body| {
            let sent = StreamSent { events: body.into_data_stream(), _export: export };
            axum::body::Body::from_stream(futures::stream::unfold(sent, |mut sent| async move {
                futures::StreamExt::next(&mut sent.events).await.map(|part| (part, sent))
            }))
        })
    }

    /// Send the runs still queued before the server stops.
    pub(super) async fn drain_exports(&self) {
        if let Some(exports) = &self.exports {
            exports.drain().await;
        }
    }

    /// `runtime`, recording a new run in one file under the location, whose
    /// header names the program.
    pub(super) fn record_run(&self, runtime: &Runtime) -> Runtime {
        let run = match &self.place {
            Place::Directory(directory) => directory.open_run(),
            Place::File(file) => Tracer::open_path(file, fresh_run_id()),
        };
        runtime.with_tracer_naming_source(run, Some(self.program.clone()))
    }

    /// Record a refused webhook delivery, which is not a run, in the day's
    /// bounded record under the location, by the writer a built server
    /// records it with too (`corvid_runtime::refused_deliveries`). A
    /// failure to write is said, and the delivery is still refused. In a
    /// file the environment names there is no directory to keep a day's
    /// record in, so the refusal is a line of that file, as it is on a
    /// built server.
    pub(super) fn record_refused_delivery(&self, refused: &corvid_runtime::refused_deliveries::RefusedDelivery) {
        let dir = match &self.place {
            Place::Directory(directory) => directory.dir(),
            Place::File(file) => {
                let tracer = Tracer::open_path(file, fresh_run_id());
                tracer.emit(TraceEvent::HostEvent {
                    ts_ms: corvid_runtime::now_ms(),
                    run_id: tracer.run_id().to_string(),
                    name: corvid_runtime::refused_deliveries::REFUSED_EVENT.to_string(),
                    payload: refused.payload(),
                });
                return;
            }
        };
        let recorded = corvid_runtime::refused_deliveries::record(
            dir,
            refused,
            corvid_trace_schema::WRITER_INTERPRETER,
            std::time::SystemTime::now(),
        );
        if let Err(error) = recorded {
            eprintln!("corvid serve: a refused webhook delivery could not be recorded in {}: {error}", dir.display());
        }
    }

    /// The declared directory requests are recorded in, if they are.
    fn directory(&self) -> Option<Arc<TraceDirectory>> {
        match &self.place {
            Place::Directory(directory) => Some(directory.clone()),
            Place::File(_) => None,
        }
    }
}

/// A `traces:` block that records, read from the source.
struct Declared {
    location: corvid_ast::DatabaseLocation,
    keep: Duration,
    recording: corvid_ast::TraceRecording,
}

/// The `traces:` block of `source`, or `None` for `traces: none`.
fn declared_in(source: &str) -> Result<Option<Declared>, String> {
    let Ok(tokens) = corvid_syntax::lex(source) else { return Ok(None) };
    let (file, _errors) = corvid_syntax::parse_file(&tokens);
    let recording = file.decls.iter().find_map(|decl| match decl {
        corvid_ast::Decl::Traces(traces) => traces.recording.clone(),
        _ => None,
    });
    let Some(recording) = recording else { return Ok(None) };
    let (Some(location), Some((count, unit, _))) = (&recording.location, &recording.keep) else {
        return Err("the `traces:` block has no `location:` or `keep:`".into());
    };
    let (location, keep) = (location.clone(), Duration::from_secs(corvid_types::traces::keep_seconds(count, unit)?));
    Ok(Some(Declared { location, keep, recording }))
}

/// Delete the traces past `keep:` from the folder `source` declares, now
/// and then every hour for as long as the server runs: the folder `traces`
/// records in, or, when requests are recorded elsewhere or nowhere, one
/// that is there from before. A plain thread rather than an async task:
/// the server calls this before its async runtime starts, and a sweep is
/// blocking file work anyway.
pub(super) fn sweep_while_serving(traces: Option<&RequestTraces>, source: &str) -> Result<(), String> {
    let directory = match traces.and_then(RequestTraces::directory) {
        Some(directory) => directory,
        None => {
            let Some(declared) = declared_in(source)? else { return Ok(()) };
            let Some(directory) = TraceDirectory::already_there(&declared.location, declared.keep)? else { return Ok(()) };
            Arc::new(directory)
        }
    };
    let removed = directory.sweep();
    if removed > 0 {
        eprintln!("corvid serve: removed {removed} trace file(s) older than the declared `keep:`");
    }
    std::thread::Builder::new()
        .name("corvid-trace-sweeper".into())
        .spawn(move || loop {
            std::thread::sleep(Duration::from_secs(60 * 60));
            directory.sweep();
        })
        .map_err(|error| format!("the thread that deletes old traces could not start: {error}"))?;
    Ok(())
}
