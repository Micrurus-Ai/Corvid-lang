//! A worker's native executor (native durable jobs ND-3): each leased job
//! runs in its own process, the program's compiled job runner (`corvid
//! build --target=jobs`), bound to the job by `CORVID_JOB_QUEUE` and
//! `CORVID_JOB_ID`. The runner records the job's [`JobOutcome`] in a file
//! this executor names. A run that ends without one, a crash or an
//! agent's failure, is the job's failure, with what the run wrote to
//! standard error. A crash takes only its own process; the worker keeps
//! running.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use corvid_runtime::queue::QueueJob;
use corvid_runtime::worker_pool::JobOutcome;
use corvid_runtime::{Runtime, RuntimeError};
use corvid_vm::JobRuntimeExecutor;

/// How many characters of a failed run's standard error the job's failure
/// keeps: its last lines, where the reason is.
const STDERR_KEPT: usize = 4_000;

pub(crate) struct NativeJobExecutor {
    runner: PathBuf,
    queue: PathBuf,
    /// The program's tools library, handed to each job's process as
    /// `CORVID_TOOLS_CDYLIB` (worker tools WT-2).
    tools: Option<PathBuf>,
    outcomes: tempfile::TempDir,
    /// Where a `@replayable` agent's job is recorded, as the interpreter
    /// records it: `<dir>/<job id>.jsonl`, its header naming the program.
    traces: Option<JobTraces>,
}

/// How the jobs of `@replayable` agents are recorded.
pub(crate) struct JobTraces {
    /// The directory each job's trace is written in.
    pub(crate) dir: PathBuf,
    /// How a trace in `dir` names the program (`source_for_trace`).
    pub(crate) source: String,
    /// The agents whose jobs are recorded: the `@replayable` ones.
    pub(crate) agents: std::collections::HashSet<String>,
}

impl NativeJobExecutor {
    /// Runs jobs of the queue at `queue` with the job runner at `runner`,
    /// whose tools come from the library at `tools`.
    pub(crate) fn new(runner: PathBuf, queue: &Path, tools: Option<&Path>) -> anyhow::Result<Self> {
        let queue = std::fs::canonicalize(queue).unwrap_or_else(|_| queue.to_path_buf());
        let tools = tools.map(|tools| std::fs::canonicalize(tools).unwrap_or_else(|_| tools.to_path_buf()));
        let outcomes = tempfile::Builder::new().prefix("corvid-job-outcomes-").tempdir()?;
        Ok(Self { runner, queue, tools, outcomes, traces: None })
    }

    /// Record each `@replayable` agent's job in `traces.dir`, as the
    /// interpreter's executor does.
    pub(crate) fn with_traces(mut self, traces: JobTraces) -> Self {
        self.traces = Some(traces);
        self
    }
}

fn failure(kind: &str, detail: String) -> JobOutcome {
    JobOutcome::Failure { failure_kind: kind.to_string(), failure_fingerprint: detail, base_delay_ms: 1_000 }
}

/// The end of `stderr`, where a failed run says why.
fn last_of(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let text = text.trim();
    match text.char_indices().rev().nth(STDERR_KEPT) {
        Some((cut, _)) => format!("...{}", &text[cut..]),
        None => text.to_string(),
    }
}

impl JobRuntimeExecutor for NativeJobExecutor {
    fn execute(&self, _runtime: &Runtime, job: &QueueJob) -> Result<JobOutcome, RuntimeError> {
        // A job id is the queue's own text; the file is named by its hash
        // so no id can name a path outside the directory.
        let digest = sha2::Digest::finalize(<sha2::Sha256 as sha2::Digest>::new_with_prefix(job.id.as_bytes()));
        let record = self.outcomes.path().join(format!("{digest:x}.json"));
        let _ = std::fs::remove_file(&record);
        let mut command = Command::new(&self.runner);
        command
            .env("CORVID_JOB_QUEUE", &self.queue)
            .env("CORVID_JOB_ID", &job.id)
            .env("CORVID_JOB_OUTCOME", &record)
            .env_remove("CORVID_TOOLS_CDYLIB")
            .stdin(Stdio::null());
        if let Some(tools) = &self.tools {
            command.env("CORVID_TOOLS_CDYLIB", tools);
        }
        // A `@replayable` agent's job writes its own trace, named for the
        // job, whose header names the program, so `corvid replay <trace>`
        // runs it again without being told where the program is.
        if let Some(traces) = self.traces.as_ref().filter(|traces| traces.agents.contains(&job.task)) {
            let _ = std::fs::create_dir_all(&traces.dir);
            command
                .env("CORVID_TRACE_PATH", traces.dir.join(format!("{}.jsonl", job.id)))
                .env(corvid_runtime::TRACE_RUN_ID_ENV, &job.id)
                .env(corvid_runtime::TRACE_SOURCE_ENV, &traces.source);
        }
        let run = command.output();
        let output = match run {
            Ok(output) => output,
            Err(error) => {
                return Ok(failure("NativeRunner", format!("the job runner `{}` could not start: {error}", self.runner.display())))
            }
        };
        let outcome = match std::fs::read_to_string(&record) {
            Ok(text) => match serde_json::from_str::<JobOutcome>(&text) {
                Ok(outcome) => outcome,
                Err(error) => failure("NativeRunner", format!("the job runner's outcome does not read ({error}): {text}")),
            },
            // No record: the agent failed, or the process died.
            Err(_) => {
                let status = match output.status.code() {
                    Some(code) => format!("exit status {code}"),
                    None => "a signal".to_string(),
                };
                let said = last_of(&output.stderr);
                let detail = if said.is_empty() { format!("the job's run ended with {status}") } else { format!("{said} ({status})") };
                failure("AgentNative", detail)
            }
        };
        let _ = std::fs::remove_file(&record);
        Ok(outcome)
    }
}
