//! The `corvid` CLI.
//!
//! Subcommands:
//!   corvid new <name>         scaffold a new project
//!   corvid check <file>       type-check a source file
//!   corvid build <file>       compile to target/py/<name>.py
//!   corvid build --target=wasm <file> emits browser/edge artifacts
//!   corvid run <file>         build + invoke python on the output
//!   corvid repl               start the interactive REPL
//!   corvid test <file>        run Corvid test declarations in a source file
//!   corvid test <what>        run verification suites (dimensions, spec, rewrites, adversarial)
//!   corvid verify             cross-tier effect-profile verification
//!   corvid effect-diff        diff composed effect profiles between two revisions
//!   corvid add                add a package dependency to Corvid.lock
//!   corvid remove             remove a package dependency from corvid.toml and Corvid.lock
//!   corvid update             refresh a package dependency through its registry
//!   corvid add-dimension      install a dimension from the effect registry
//!   corvid routing-report     aggregate dispatch traces into routing guidance
//!   corvid cost-frontier      compute prompt cost/quality Pareto frontier
//!   corvid tour               open runnable demos for Corvid inventions
//!   corvid import-summary     inspect imported module semantic contracts
//!   corvid eval --swap-model <id> <trace>  retrospective model migration analysis
//!   corvid replay <trace>     re-execute a recorded trace deterministically
//!   corvid replay --model <id> <trace>  differential replay against a different model
//!   corvid abi dump <lib>     inspect the embedded ABI/capability catalog
//!   corvid trace list         list traces under target/trace/
//!   corvid trace show <id>    print a recorded trace as formatted JSON
//!   corvid trace dag <id>     render provenance DAG as Graphviz DOT
//!   corvid claim --explain <lib>  explain the guarantees claimed by a cdylib

// A match arm that can never run is a mistake, most often a merge that
// kept both sides' copy of the same arm (twice on 2026-12-17, in
// act_cmd.rs). Refused here, where it is a warning nobody reads.
#![deny(unreachable_patterns)]

// `say!`: the one way a server's log line is written, with every secret in
// it replaced (`corvid_runtime::log_line`).
#[macro_use(say)]
extern crate corvid_runtime;

mod answers_cmd;
mod abi_cmd;
mod app_cmd;
mod approvals_cmd;
mod approver_cmd;
mod audit_cmd;
mod graph_cmd;
mod source_runtime;
mod auth_cmd;
mod bench_cmd;
mod beta_cmd;
mod bind_cmd;
mod build_cmd;
mod bundle_cmd;
mod capsule_cmd;
mod claim_cmd;
mod cli;
mod commands;
mod connectors_cmd;
mod contract_cmd;
mod cost_frontier;
mod deploy_cmd;
mod ship_cmd;
mod compiler_mcp;
mod dev_cmd;
mod dispatch;
mod doctor_cmd;
mod key_input;
mod keys_cmd;
mod eval_cmd;
mod format;
mod jobs_explain_cmd;
mod lineage_cmd;
mod lineage_input;
mod migrate_cmd;
mod migrate_plan_cmd;
mod migrate_plan_schema;
mod migrate_postgres;
mod migrate_rekey_cmd;
mod migrate_sqlite;
mod migrate_target;
mod migration_sql;
mod observe_cmd;
mod observe_helpers_cmd;
mod ops_cmd;
mod package_cmd;
mod project_source;
mod fmt_cmd;
mod receipt_cache;
mod receipt_cmd;
mod release_cmd;
mod replay;
mod review_queue_cmd;
mod routing_report;
mod run_cmd;
mod act_cmd;
mod act_remote;
mod act_run;
mod action_calls;
mod host_tools;
mod jobs_actions;
#[cfg(windows)]
mod job_object;
mod native_jobs;
mod request_text;
mod serve_auth;
mod serve_cmd;
mod test_from_traces;
mod tour;
mod trace_cmd;
mod trace_dag;
mod closed_pipe;
mod trace_diff;
mod upgrade_cmd;
mod verify_cmd;

use std::process::ExitCode;

use cli::root::Cli;

const CLI_STACK_BYTES: usize = 16 * 1024 * 1024;

/// The name of the thread a command runs on.
const COMMAND_THREAD: &str = "corvid-cli";

fn main() -> ExitCode {
    closed_pipe::end_quietly_when_the_reader_leaves(COMMAND_THREAD);
    match std::thread::Builder::new()
        .name(COMMAND_THREAD.to_string())
        .stack_size(CLI_STACK_BYTES)
        .spawn(main_impl)
    {
        Ok(handle) => handle.join().unwrap_or_else(|_| {
            eprintln!("error: corvid CLI worker thread panicked");
            ExitCode::from(101)
        }),
        Err(err) => {
            eprintln!("error: failed to start corvid CLI worker thread: {err}");
            ExitCode::from(2)
        }
    }
}

fn main_impl() -> ExitCode {
    // The same commands as `Cli::parse()` reads, with the help page laid
    // out in groups (`cli::help_groups`).
    let cli = {
        use clap::{CommandFactory, FromArgMatches};
        let matches = cli::help_groups::grouped(Cli::command()).get_matches();
        Cli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit())
    };
    match dispatch::run(cli) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(corvid_driver::refused::exit_status(&e))
        }
    }
}
