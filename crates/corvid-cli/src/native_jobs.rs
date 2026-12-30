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
use corvid_runtime::trace_switch::{Recording, PATH_ENV};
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
    /// What the worker's environment asks for, which wins over the rest.
    pub(crate) recording: Recording,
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

/// The end of `stderr`, where a failed run says why, with every secret the
/// environment names replaced, as the shadow daemon's report keeps it.
fn last_of(stderr: &[u8]) -> String {
    let output = corvid_runtime::stopped_program_output(stderr, STDERR_KEPT, &corvid_runtime::RedactionSet::from_env());
    if output.cut { format!("...{}", output.said) } else { output.said }
}

impl JobRuntimeExecutor for NativeJobExecutor {
    fn execute(&self, runtime: &Runtime, job: &QueueJob) -> Result<JobOutcome, RuntimeError> {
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
            // The runner's input is held open while this worker lives: when
            // the worker goes, however it goes, the runner stops with
            // everything it started (`output_until`).
            .env(corvid_runtime::ffi_bridge::WORKER_HOLDS_INPUT_ENV, "1");
        if let Some(tools) = &self.tools {
            command.env("CORVID_TOOLS_CDYLIB", tools);
        }
        // A `@replayable` agent's job writes its own trace, named for the
        // job, whose header names the program, so `corvid replay <trace>`
        // runs it again without being told where the program is.
        // What the worker's environment asks for wins, and the runner reads
        // it itself: recording off records no job, and a file it names
        // holds every job, as the interpreter's executor does.
        if let Some(traces) = &self.traces {
            let replayable = traces.agents.contains(&job.task);
            if traces.recording == Recording::AsUsual && replayable {
                let _ = std::fs::create_dir_all(&traces.dir);
                command.env(PATH_ENV, traces.dir.join(format!("{}.jsonl", job.id)));
            }
            if replayable || traces.recording.file().is_some() {
                command.env(corvid_runtime::TRACE_RUN_ID_ENV, &job.id).env(corvid_runtime::TRACE_SOURCE_ENV, &traces.source);
            }
        }
        let Some(run) = output_while_leased(command, runtime) else {
            return Err(RuntimeError::Other(format!("the worker no longer holds job `{}`, so its run was stopped", job.id)));
        };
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
                let status = corvid_runtime::exit_status_text(&output.status);
                let said = last_of(&output.stderr);
                let detail = if said.is_empty() { format!("the job's run ended with {status}") } else { format!("{said} ({status})") };
                failure("AgentNative", detail)
            }
        };
        let _ = std::fs::remove_file(&record);
        Ok(outcome)
    }
}

/// Run the job's process to its end and give what it wrote, or `None`
/// when the worker lost the job's lease first (`corvid_runtime::held_lease`):
/// the job is then another worker's, and this run's process is killed,
/// with every process it started, so the work is not done twice to the end.
///
/// The worker's thread runs inside its pool's Tokio runtime, so `block_on`
/// on the current handle is how this synchronous executor waits.
fn output_while_leased(command: Command, runtime: &Runtime) -> Option<std::io::Result<std::process::Output>> {
    tokio::runtime::Handle::current().block_on(output_until(command, runtime.job_lease_lost()))
}

/// Run `command` to its end and give what it wrote, or `None` when `lost`
/// ends first. Its input is held open for as long as this waits, so a
/// runner told [`corvid_runtime::ffi_bridge::WORKER_HOLDS_INPUT_ENV`] stops
/// when this process ends without waiting. The process is then killed with everything it started: on
/// Unix it leads its own process group and the whole group is killed, and
/// on Windows it runs in a job object of its own and the whole job is
/// stopped (`job_object`), so a tool or Python host the runner started
/// does not go on with a job that is now another worker's.
async fn output_until(
    command: Command,
    lost: impl std::future::Future<Output = ()>,
) -> Option<std::io::Result<std::process::Output>> {
    let mut command = tokio::process::Command::from(command);
    // Dropping the wait kills the process.
    command.kill_on_drop(true).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    // Started suspended, so it is in its job before it can start anything.
    #[cfg(windows)]
    command.creation_flags(crate::job_object::START_SUSPENDED);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Some(Err(error)),
    };
    // A runner that cannot be held is not run: dropping it kills it.
    #[cfg(windows)]
    let job = match crate::job_object::HeldJob::hold(&child) {
        Ok(job) => job,
        Err(error) => return Some(Err(error)),
    };
    // Held until the wait ends, never written: its closing, when this
    // process ends, is what tells the runner its worker has gone. Waiting
    // for the output would close it at once, so it is taken first.
    let _held_open = child.stdin.take();
    let group = child.id();
    tokio::select! {
        output = child.wait_with_output() => Some(output),
        _ = lost => {
            // The group is killed while its members still hold its id, so
            // the id cannot name some other group by now.
            #[cfg(unix)]
            if let Some(group) = group.and_then(|group| libc::pid_t::try_from(group).ok()) {
                // SAFETY: `killpg` takes plain integers and touches no memory.
                unsafe { libc::killpg(group, libc::SIGKILL) };
            }
            #[cfg(windows)]
            {
                let _ = group;
                job.stop();
            }
            None
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn alive(pid: libc::pid_t) -> bool {
        // SAFETY: signal 0 only asks whether the process exists.
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[tokio::test]
    async fn a_lost_lease_stops_every_process_the_job_runner_started() {
        let dir = tempfile::tempdir().unwrap();
        let started = dir.path().join("started");
        // A runner that starts a process of its own and waits for it, as a
        // runner waits on a tool or a Python host.
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!("sleep 300 & echo $! > '{}.part'; mv '{0}.part' '{0}'; wait", started.display()))
            .stdin(Stdio::null());
        let lost = {
            let started = started.clone();
            async move {
                while !started.exists() {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
        };
        let ran = tokio::time::timeout(std::time::Duration::from_secs(30), output_until(command, lost))
            .await
            .expect("a lost lease ends the wait");
        assert!(ran.is_none(), "a lost lease gives no output");
        let started: libc::pid_t = std::fs::read_to_string(&started).unwrap().trim().parse().unwrap();
        // Killed, the process is reaped by the system's first process.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while alive(started) && std::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let still = alive(started);
        if still {
            // SAFETY: as above; the stray is stopped so the test leaves nothing.
            unsafe { libc::kill(started, libc::SIGKILL) };
        }
        assert!(!still, "the process the runner started is still running");
    }

    #[tokio::test]
    async fn a_run_that_ends_gives_what_it_wrote() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("echo said; echo told >&2; exit 3").stdin(Stdio::null());
        let output = output_until(command, std::future::pending()).await.unwrap().unwrap();
        assert_eq!(output.stdout, b"said\n");
        assert_eq!(output.stderr, b"told\n");
        assert_eq!(output.status.code(), Some(3));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    fn alive(pid: u32) -> bool {
        // SAFETY: a handle opened only to read the exit code, closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return false;
        }
        let mut code = 0u32;
        // SAFETY: `process` is open; `code` is written once.
        let read = unsafe { GetExitCodeProcess(process, &mut code) } != 0;
        unsafe { CloseHandle(process) };
        read && code == STILL_ACTIVE as u32
    }

    /// The Windows half of the Unix test above: a runner that starts a
    /// process of its own, and a lost lease that must stop both.
    #[tokio::test]
    async fn a_lost_lease_stops_every_process_the_job_runner_started() {
        let dir = tempfile::tempdir().unwrap();
        let started = dir.path().join("started");
        let script = format!(
            "$i = New-Object System.Diagnostics.ProcessStartInfo 'ping','-n 300 127.0.0.1'; $i.UseShellExecute = $false; $i.CreateNoWindow = $true; \
             $p = [System.Diagnostics.Process]::Start($i); Set-Content -Path '{0}.part' -Value $p.Id; Move-Item '{0}.part' '{0}'; $p.WaitForExit()",
            started.display()
        );
        let mut command = Command::new("powershell");
        command.args(["-NoProfile", "-NonInteractive", "-Command", &script]).stdin(Stdio::null());
        let lost = {
            let started = started.clone();
            async move {
                while !started.exists() {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }
        };
        let ran = tokio::time::timeout(std::time::Duration::from_secs(60), output_until(command, lost))
            .await
            .expect("a lost lease ends the wait");
        assert!(ran.is_none(), "a lost lease gives no output");
        let started: u32 = std::fs::read_to_string(&started).unwrap().trim().parse().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while alive(started) && std::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let still = alive(started);
        if still {
            // The stray is stopped so the test leaves nothing behind.
            let _ = Command::new("taskkill").args(["/F", "/PID", &started.to_string()]).output();
        }
        assert!(!still, "the process the runner started is still running");
    }

    /// A runner started suspended and put in its job runs to its end.
    #[tokio::test]
    async fn a_run_that_ends_gives_what_it_wrote() {
        let mut command = Command::new("cmd");
        command.args(["/C", "echo said&(echo told)1>&2&exit /b 3"]).stdin(Stdio::null());
        let output = output_until(command, std::future::pending()).await.unwrap().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "said");
        assert_eq!(String::from_utf8_lossy(&output.stderr).trim(), "told");
        assert_eq!(output.status.code(), Some(3));
    }
}
