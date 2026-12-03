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

use corvid_runtime::trace_directory::TraceDirectory;
use corvid_runtime::tracing::Tracer;
use std::time::Duration;

/// The response header carrying the request's run id.
pub(super) const RUN_HEADER: &str = "corvid-run";

/// Where served requests are recorded, and for how long.
#[derive(Debug)]
pub(super) struct RequestTraces {
    directory: TraceDirectory,
}

impl RequestTraces {
    /// The source's `traces:` block as the server records it, or `None`
    /// for `traces: none` (the checker requires a `traces:` with any
    /// `server`). Fails when the location cannot be read or made.
    pub(super) fn from_source(source: &str) -> Result<Option<Self>, String> {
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
        let keep = Duration::from_secs(corvid_types::traces::keep_seconds(count, unit)?);
        Ok(Some(RequestTraces { directory: TraceDirectory::open(location, keep)? }))
    }

    /// A new run's tracer, writing one file under the location.
    pub(super) fn open_run(&self) -> Tracer {
        self.directory.open_run()
    }

    /// Delete the trace files older than `keep:`. Returns how many went.
    pub(super) fn sweep(&self) -> usize {
        self.directory.sweep()
    }

    /// Sweep now, then every hour, for as long as the server runs. A plain
    /// thread rather than an async task: the server calls this before its
    /// async runtime starts, and a sweep is blocking file work anyway.
    pub(super) fn spawn_sweeper(self: std::sync::Arc<Self>) {
        let removed = self.sweep();
        if removed > 0 {
            eprintln!("corvid serve: removed {removed} trace file(s) older than the declared `keep:`");
        }
        std::thread::Builder::new()
            .name("corvid-trace-sweeper".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_secs(60 * 60));
                self.sweep();
            })
            .expect("the trace sweeper thread starts");
    }
}
