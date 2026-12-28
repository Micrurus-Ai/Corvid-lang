//! Clap argument tree for `corvid schedule *` — the governed-cron
//! runner that fires language-level `schedule` declarations through
//! the durable-jobs queue.

use clap::Subcommand;
use std::path::PathBuf;

#[derive(Subcommand, Debug)]
pub enum ScheduleCommand {
    /// Run the scheduler: register every `schedule` declaration in the
    /// source as a durable cron schedule, then fire due jobs through
    /// the durable-jobs worker pool so scheduled agents inherit
    /// tracing, retries, dead-letters, and replay.
    Run {
        /// Corvid source whose `schedule` declarations drive the runner.
        #[arg(long, value_name = "PATH")]
        source: PathBuf,
        /// SQLite state database for the durable queue.
        #[arg(long, default_value = "target/corvid-jobs.sqlite")]
        state: PathBuf,
        /// Worker threads executing fired jobs.
        #[arg(long, default_value_t = 1)]
        workers: usize,
        /// How long a fired job stays claimed once its worker stops, in
        /// milliseconds. A working worker renews its claim, so a job may run
        /// for longer than this.
        #[arg(long, default_value_t = 60_000)]
        lease_ttl_ms: u64,
        /// Scheduler tick interval — how often due fires are enqueued.
        #[arg(long, default_value_t = 500)]
        poll_ms: u64,
        /// Stop after this many milliseconds (0 = run until Ctrl-C).
        #[arg(long, default_value_t = 0)]
        max_runtime_ms: u64,
        /// Bound on catch-up fires per schedule per tick.
        #[arg(long, default_value_t = 16)]
        max_missed_per_schedule: usize,
        /// A Rust tools library built as a cdylib (`crate-type =
        /// ["cdylib"]`), as `corvid serve --with-tools-cdylib <path>` takes it:
        /// each tool the program declares is registered from its
        /// `__corvid_tool_<name>` symbol. A project's `tools.py` is loaded
        /// without a flag.
        #[arg(long, value_name = "PATH")]
        with_tools_cdylib: Option<PathBuf>,
        /// Start this worker for a test. It then honours the test
        /// switches set in its environment (`CORVID_TEST_MOCK_LLM`,
        /// `CORVID_TEST_MOCK_TOOLS`, `CORVID_TEST_MOCK_INT_TOOLS`,
        /// `CORVID_APPROVE_AUTO`) and says which on standard error as it
        /// starts. Without this flag, a worker started with one of them
        /// set refuses to start and names it. A job's approvals are
        /// refused either way. Not for production.
        #[arg(long)]
        for_tests: bool,
    },
}
