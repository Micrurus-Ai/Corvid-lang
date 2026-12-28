//! Top-level clap argument tree — `Cli` struct + `Command` enum
//! + every secondary `*Command` subcommand enum that wasn't
//! extracted to a per-group submodule.
//!
//! Per the Phase 20j-A1 plan, this file's responsibility is "the
//! whole CLI argument tree" — which is itself a grab-bag (17
//! enums covering disjoint command groups). The Tier B audit
//! candidate `cli/root.rs` notes call out splitting these
//! per-group as follow-up; for now they live together so
//! `corvid-cli/src/main.rs` can collapse to its entry-point
//! shape (slice 20j-A1 commit 12).
//!
//! Per-group arg-tree submodules already extracted in earlier
//! commits: `cli::jobs`, `cli::migrate`, `cli::observe`,
//! `cli::package`. The 16 remaining enums in this file are
//! candidates for the same per-group treatment in Tier B.

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

pub use super::abi::AbiCommand;
pub use super::app::AppCommand;
pub use super::approvals::ApprovalsCommand;
pub use super::approver::{ApproverCardFormat, ApproverCommand};
pub use super::auth::{AuthCommand, AuthKeysCommand};
pub use super::bench::BenchCommand;
pub use super::bundle::BundleCommand;
pub use super::capsule::CapsuleCommand;
pub use super::claim::ClaimCommand;
pub use super::connectors::{ConnectorsCommand, ConnectorsOauthCommand};
pub use super::contract::ContractCommand;
pub use super::generate::GenerateCommand;
pub use super::deploy::DeployCommand;
use super::jobs::JobsCommand;
use super::migrate::MigrateCommand;
use super::observe::ObserveCommand;
use super::package::PackageCommand;
pub use super::ops::OpsCommand;
pub use super::receipt::ReceiptCommand;
pub use super::release::ReleaseCommand;
pub use super::review_queue::ReviewQueueCommand;
pub use super::trace::TraceCommand;
pub use super::upgrade::UpgradeCommand;

/// Version string baked into the binary at build time. Format:
/// `<crate-version> (<short-sha>, <commit-date>)` — e.g.
/// `0.0.1 (e8efa23, 2026-06-04)`. The SHA + date come from
/// `crates/corvid-cli/build.rs`'s git probe (with `unknown`
/// fallback when no git is reachable). Slice
/// `35V2-P33-version-output-sha` introduced this so reviewers
/// running the friends-and-family trial can verify their binary
/// matches the commit the prompt was written against; before
/// this slice `--version` printed only `corvid 0.0.1` and there
/// was no way to distinguish HEAD from a months-old install.
pub const CORVID_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("CORVID_BUILD_SHA"),
    ", ",
    env!("CORVID_BUILD_DATE"),
    ")"
);

#[derive(Parser)]
#[command(
    name = "corvid",
    version = CORVID_VERSION,
    about = "The Corvid language compiler"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    /// Scaffold a new Corvid project.
    ///
    /// `corvid new board` makes a whole application to start from: a
    /// board of cards with pages, stored data, sign-in and an assistant,
    /// in one file, ready to serve. Any other name makes a small project
    /// of that name.
    New {
        /// The project's name and its folder. The name `board` makes the
        /// board application.
        name: String,
        /// Start with a web page, a GET route and a rendering test.
        #[arg(long)]
        web: bool,
        /// Also scaffold the opt-in Python tool template
        /// (`tools.py` + an example .cor). The default scaffold is
        /// pure Corvid.
        #[arg(long)]
        with_python_tools: bool,
    },
    /// Type-check a source file or the current project's src/main.cor.
    Check {
        file: Option<PathBuf>,
        /// Also list what native code cannot run in this program yet,
        /// each with its agent and line: what makes `corvid run` use
        /// the interpreter and `corvid build` refuse.
        #[arg(long)]
        native: bool,
    },
    /// Draw each entry point's steps, branches, loops, tool and prompt
    /// calls, approvals and worst-case cost from the compiled program, the
    /// tree `@budget` checks, and list the tools and prompts nothing reaches.
    Graph {
        /// Source file. Defaults to the current project's src/main.cor.
        file: Option<PathBuf>,
        /// Draw one agent instead of every entry point.
        #[arg(long)]
        agent: Option<String>,
        /// `text` to read, `mermaid` for a pull request or the docs, `json`
        /// for an assistant, the dev console or a test.
        #[arg(long, value_enum, default_value_t = GraphFormat::Text)]
        format: GraphFormat,
    },
    /// Format Corvid source files. Defaults to project sources and tests.
    ///
    /// The files are rewritten in place. To see what would change and
    /// change nothing, add `--check`: it lists the files and fails when
    /// there are any.
    Fmt {
        /// List the files that need formatting and leave them untouched.
        #[arg(long)]
        check: bool,
        files: Vec<PathBuf>,
    },
    /// Add a capability to this project: a skill (an effect-audited
    /// vendored package), an MCP server, or a connector.
    #[command(subcommand)]
    Add(AddCommand),
    /// Skill maintenance: sign a skill you publish, or update an
    /// installed one from its pinned source.
    #[command(subcommand)]
    Skill(SkillCommand),
    /// MCP maintenance: regenerate a server's typed module.
    #[command(subcommand)]
    Mcp(McpCommand),
    /// Compile a Corvid source file. The default target is a native
    /// binary in target/bin/; `--target=wasm` emits target/wasm/ with
    /// `.wasm`, JS loader, and TypeScript types. A program that native
    /// code cannot compile yet is refused by name; run it with
    /// `corvid run` or `corvid serve`.
    Build {
        /// Source file. Defaults to `src/main.cor` when run from a Corvid project directory.
        file: Option<PathBuf>,
        /// Output target. `native` (default), `jobs`, `server`, `web`, `wasm`, `cdylib`, or `staticlib`.
        #[arg(long, default_value = crate::build_cmd::target::BuildTargetName::DEFAULT)]
        target: String,
        /// Path to a compiled `#[tool]` staticlib. When provided,
        /// tool-using native/library builds link `__corvid_tool_<name>`
        /// symbols against this archive.
        #[arg(long, value_name = "PATH")]
        with_tools_lib: Option<PathBuf>,
        /// Emit a companion C header alongside library targets.
        #[arg(long)]
        header: bool,
        /// Emit a companion ABI descriptor alongside cdylib targets.
        #[arg(long)]
        abi_descriptor: bool,
        /// Emit every supported companion artifact for the selected target.
        #[arg(long)]
        all_artifacts: bool,
        /// Sign the cdylib's embedded ABI descriptor and add a parallel
        /// `CORVID_ABI_ATTESTATION` symbol carrying a DSSE envelope. Hosts
        /// can verify the signature against an ed25519 public key with
        /// `corvid receipt verify-abi <library> --key <path>`. Accepts a path to a 64-char hex or
        /// 32-byte raw seed; falls back to `CORVID_SIGNING_KEY` env var
        /// when unset. Only valid for `cdylib` target.
        #[arg(long, value_name = "KEY_PATH")]
        sign: Option<PathBuf>,
        /// Opaque key identifier embedded in the DSSE envelope's
        /// `keyid` field. Free-form; typically a fingerprint or
        /// human-readable label. Defaults to "build-key" when
        /// `--sign` is used.
        #[arg(long, value_name = "ID")]
        key_id: Option<String>,
        /// A standalone Python already downloaded, for a build with no
        /// network: the file `[python] bundle` in `corvid.toml` asks for,
        /// checked against the same pinned SHA-256 as a download.
        #[arg(long, value_name = "FILE")]
        python_from: Option<PathBuf>,
        /// Build a program, job runner, server or library for tests: one
        /// that may be started with a test switch set
        /// (`CORVID_TEST_MOCK_LLM`, `CORVID_TEST_MOCK_TOOLS`,
        /// `CORVID_TEST_MOCK_INT_TOOLS`, `CORVID_APPROVE_AUTO`). Not for
        /// production. Not built yet: a program built without this flag
        /// still reads those switches too, where `corvid serve` already
        /// refuses to start with one set.
        #[arg(long)]
        for_tests: bool,
    },
    /// Build and run a Corvid source file. Picks the native AOT tier
    /// when the program stays within the current native command-line
    /// boundary; falls back to the interpreter otherwise with a one-line
    /// notice. Override with `--target`.
    Run {
        /// Source file. Defaults to `src/main.cor` when run from a Corvid project directory.
        file: Option<PathBuf>,
        /// Execution tier. `auto` (default) tries native first, falls
        /// back to interpreter when a feature isn't native-able yet.
        /// `native` requires native and errors out otherwise. `interp`
        /// / `interpreter` forces the interpreter tier.
        #[arg(long, default_value = "auto")]
        target: String,
        /// Path to a compiled `#[tool]` staticlib. When
        /// provided, tool-using programs compile and run natively; the
        /// linker resolves `__corvid_tool_<name>` symbols against this
        /// lib. Without it, tool-using programs fall back to the
        /// interpreter (auto) or error out (native).
        #[arg(long, value_name = "PATH")]
        with_tools_lib: Option<PathBuf>,
        /// Connector execution mode: `mock`, `replay`, or `real`.
        /// Required when the program declares a `connector` —
        /// there is no default, and the selected mode must be one the
        /// connector's `modes: [...]` allows. Omitting it for a
        /// connector program is a startup refusal.
        #[arg(long, value_name = "MODE")]
        mode: Option<String>,
        /// Ask the configured model for this run, even when the project
        /// answers from its recorded answers (`[models] answers =
        /// "recorded"` in `corvid.toml`).
        #[arg(long)]
        live: bool,
        /// Keep each model answer this run receives in `answers/`, so
        /// later runs answer the same question with no key and no cost.
        /// Taken from the run's trace. Use with `--live`.
        #[arg(long, requires = "live")]
        record: bool,
        /// Start this run for a test: with `CORVID_APPROVE_AUTO=1` set,
        /// every approval asked at the terminal is then answered yes.
        /// Without this flag, a run started with that variable set
        /// refuses to start. A run that honours a test switch says which
        /// on standard error as it starts. Give it before the program's
        /// own arguments. Not for production.
        #[arg(long)]
        for_tests: bool,
        /// Say on stderr which engine runs the program, native code or
        /// the interpreter, before it starts.
        #[arg(long)]
        show_engine: bool,
        /// Arguments for the entry agent, one per parameter, in order:
        /// `corvid run src/main.cor world 42`. Each is read by its
        /// parameter's type, as a route reads a query value, so a
        /// `Decimal`, a time or a choice is written as text too; one its
        /// type refuses stops the run and names the parameter.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Call a declared `action` from the command line, as in
    /// `corvid act move_card --card 3 --to Done --position 0`. Flags are
    /// read like form fields: one per field of the record the action
    /// takes, otherwise one per parameter; repeat a flag for a `List`.
    /// The result prints as JSON.
    Act {
        /// The action to call.
        action: String,
        /// Source file. Defaults to `src/main.cor` in a Corvid project.
        #[arg(long)]
        file: Option<PathBuf>,
        /// The whole input as JSON, instead of flags.
        #[arg(long, value_name = "JSON")]
        json: Option<String>,
        /// Connector execution mode: `mock`, `replay`, or `real`, as for
        /// `corvid run`.
        #[arg(long, value_name = "MODE")]
        mode: Option<String>,
        /// Call the action on a running server instead of here, with the
        /// grant in `--token-file`: `https://...`, or `http://` to this
        /// machine only.
        #[arg(long, value_name = "URL", requires = "token_file", conflicts_with = "mode")]
        server: Option<String>,
        /// The file holding a grant's token (`POST /__delegations`), readable
        /// by you alone.
        #[arg(long, value_name = "PATH", requires = "server")]
        token_file: Option<PathBuf>,
        /// Call the action for a test: with `CORVID_APPROVE_AUTO=1` set,
        /// every approval asked at the terminal is then answered yes.
        /// Without this flag, a call started with that variable set
        /// refuses to start. Give it before the action's own flags. Not
        /// for production, and not with `--server`.
        #[arg(long, conflicts_with = "server")]
        for_tests: bool,
        /// `--name value` for each input field or parameter.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        fields: Vec<String>,
    },
    /// Serve a Corvid app's `server` block over HTTP. Loads the app,
    /// builds the same interpreter runtime `corvid run` uses, and
    /// dispatches each route to its handler: pages, forms, JSON and
    /// streaming routes, with the sign-in, approval and upload routes
    /// the program declares. The routes served are listed at startup.
    Serve {
        /// Write one JSON access record per request to stderr.
        #[arg(long)]
        access_log: bool,
        /// Source file. Defaults to `src/main.cor` in a Corvid project.
        file: Option<PathBuf>,
        /// Address to bind, `host:port`. Composes with `--host` and
        /// `--port` — when either is provided, the explicit value wins over
        /// the corresponding half of `--listen`. `corvid serve` reads no
        /// `CORVID_HOST`/`CORVID_PORT`; those configure only a
        /// `corvid build --target=server` binary.
        #[arg(long, default_value = "127.0.0.1:8080")]
        listen: String,
        /// The host half of `--listen`, given on its own; overrides `--listen`'s host
        /// when provided.
        #[arg(long, value_name = "HOST")]
        host: Option<String>,
        /// The port half of `--listen`, given on its own, as in
        /// `corvid serve --port 8081`; overrides `--listen`'s port when
        /// provided.
        #[arg(long, value_name = "PORT")]
        port: Option<u16>,
        /// Path to a compiled `#[tool]` CDYLIB (`.so` / `.dylib` /
        /// `.dll`). When provided, `corvid serve` dlopens the cdylib
        /// at startup and registers each tool declared in the app
        /// (via the runtime's `corvid_register_tool` C-ABI) by
        /// resolving its `__corvid_tool_<name>` symbol against the
        /// loaded library. Required to demonstrate approval-gated
        /// dangerous tools over HTTP — without it, the interpreter's
        /// tool registry stays empty and approved actions fail with
        /// "no handler registered for tool `<name>`".
        ///
        /// NOTE: this is intentionally a CDYLIB, NOT the staticlib
        /// `corvid build --with-tools-lib <path>` accepts. The build path
        /// statically links at compile time; the serve path runs
        /// the interpreter and needs a dlopen-able shared library.
        /// Build your tools crate with `crate-type = ["cdylib"]` in
        /// its Cargo.toml.
        #[arg(long, value_name = "PATH")]
        with_tools_cdylib: Option<PathBuf>,
        /// Connector execution mode: `mock`, `replay`, or `real`. A
        /// program that declares connectors REQUIRES this — there is no
        /// default, and the selected mode must be one the connector's
        /// `modes: [...]` allows. Omitting it for a connector app is a
        /// startup refusal naming the decision, exactly as `corvid run
        /// --mode mock` behaves; a program with no connectors ignores it.
        #[arg(long, value_name = "MODE")]
        mode: Option<String>,
        /// Sign in on a local page instead of at a provider that has no
        /// credentials set, to try an app with an `identity` block on
        /// this computer. The page signs anyone in as any role: the
        /// server refuses to start with this flag unless it listens on
        /// this computer only. The users and sessions the page makes are
        /// kept apart from real ones: in memory, or, with
        /// `CORVID_SERVE_DATA_DIR` set, in `dev-sign-in.sqlite` there,
        /// where they survive a restart.
        #[arg(long)]
        dev_sign_in: bool,
        /// Start this server for a test. It then honours the test
        /// switches set in its environment (`CORVID_TEST_MOCK_LLM`,
        /// `CORVID_TEST_MOCK_TOOLS`, `CORVID_TEST_MOCK_INT_TOOLS`,
        /// `CORVID_APPROVE_AUTO`) and says which on standard error as it
        /// starts. Without this flag, a server started with one of them
        /// set refuses to start and names it. Not for production.
        #[arg(long)]
        for_tests: bool,
    },
    /// The universal contract-driven dev console. Builds the app's
    /// Application Contract and serves a single self-contained HTML
    /// console that renders forms for every public agent/prompt,
    /// sign-in buttons per identity provider, streaming execution with
    /// a typed event log, capability badges (streaming / grounded /
    /// approvals / cost / latency / pagination), a typed-error
    /// inspector, and a type browser — all from the contract, working
    /// for any Corvid app. Execution targets a backend base URL you set
    /// in the console (point it at a running `corvid serve`). With
    /// `--out <file>` it writes the console HTML instead of serving.
    Dev {
        /// Source file. Defaults to `src/main.cor` in a Corvid project.
        file: Option<PathBuf>,
        /// Address to bind, `host:port`.
        #[arg(long, default_value = "127.0.0.1:7878")]
        listen: String,
        /// Write the console HTML to this file instead of serving it.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Run a program's tests.
    ///
    /// `corvid test` in a project runs the tests of `src/main.cor`;
    /// `corvid test file.cor` runs that file's. To run some of them,
    /// `corvid test --only refund` runs the tests with `refund` in
    /// their name.
    ///
    /// Older verification targets, in place of a file:
    ///   `dimensions`    algebraic-law proptest over every custom dimension
    ///                   declared in corvid.toml
    ///   `spec`          recompile every .cor example in docs/internals/effect-spec/
    ///                   against the current toolchain; with --meta, run the
    ///                   self-verifying verification harness
    ///   `rewrites`      preserved-semantics rewrite fuzzing; failures name
    ///                   the rewrite rule and algebraic law that drifted
    ///   `adversarial`   LLM-driven bypass generation against the effect
    ///                   checker
    ///
    /// Passing a `.cor` file runs its `test` declarations.
    Test {
        /// Source file to test, or a legacy verification target.
        /// Mutually exclusive with `--from-traces`.
        #[arg(conflicts_with = "from_traces")]
        target: Option<String>,
        /// For `spec`: run the meta-verification harness (mutate the
        /// verifier, confirm each counter-example is still caught).
        #[arg(long)]
        meta: bool,
        /// For `spec`: render the executable spec as static HTML with
        /// Run-in-REPL buttons.
        #[arg(long, value_name = "DIR")]
        site_out: Option<PathBuf>,
        /// For `adversarial`: number of bypass programs to generate.
        #[arg(long, default_value = "100")]
        count: u32,
        /// For `adversarial`: model to drive the generator.
        #[arg(long, default_value = "opus")]
        model: String,
        /// Run only the tests whose names contain this text. The file's
        /// evals are left out of such a run.
        #[arg(long, value_name = "TEXT", conflicts_with_all = ["from_traces", "update_baseline"])]
        only: Option<String>,
        /// For `.cor` test files: rewrite existing snapshots when values change.
        #[arg(long)]
        update_snapshots: bool,
        /// For `.cor` test files: ask a model for each prompt, which costs
        /// money, instead of answering from the recorded answers in
        /// `answers/` (record them with `corvid run --live --record`).
        #[arg(long)]
        live: bool,
        /// For `.cor` test files: record the evals' scores as the baseline
        /// in `.corvid-evals/<file>.json`, which later runs are compared
        /// with. Commit it with the change that moved the scores.
        #[arg(long)]
        update_baseline: bool,
        /// Use recorded production runs as the test suite. Replay every `.jsonl`
        /// in `<DIR>` against the current code and report any
        /// behavior drift. Requires `--from-traces-source <FILE>`.
        #[arg(long, value_name = "DIR")]
        from_traces: Option<PathBuf>,
        /// For `--from-traces`: path to the Corvid source the
        /// traces were recorded against. Required today; becomes
        /// optional once `SchemaHeader.source_path` is populated
        /// at record time.
        #[arg(long, value_name = "FILE", requires = "from_traces")]
        from_traces_source: Option<PathBuf>,
        /// For `--from-traces`: differential replay against a
        /// different model. When
        /// present, every trace's recorded LLM results are compared
        /// against this model's live output; divergences surface in
        /// the regression report.
        #[arg(long, value_name = "ID", requires = "from_traces")]
        replay_model: Option<String>,
        /// For `--from-traces`: only include traces that hit a
        /// `@dangerous` tool. The Corvid approve-before-dangerous
        /// guarantee means traces with an `ApprovalRequest` event
        /// are exactly the dangerous-tool traces; no separate
        /// annotation needed.
        #[arg(long, requires = "from_traces")]
        only_dangerous: bool,
        /// For `--from-traces`: only include traces that exercise
        /// the named prompt.
        #[arg(long, value_name = "NAME", requires = "from_traces")]
        only_prompt: Option<String>,
        /// For `--from-traces`: only include traces that exercise
        /// the named tool.
        #[arg(long, value_name = "NAME", requires = "from_traces")]
        only_tool: Option<String>,
        /// For `--from-traces`: only include traces with at least
        /// one event at or after this RFC3339 timestamp (matches
        /// `corvid routing-report --since <timestamp>`).
        #[arg(long, value_name = "RFC3339", requires = "from_traces")]
        since: Option<String>,
        /// For `--from-traces`: promote mode. Divergences become
        /// interactively-accepted "golden" traces, overwriting the
        /// originals (Jest-snapshot-style). Mutually exclusive with
        /// `--replay-model` (promoting cross-model divergences would
        /// quietly steal your golden's model; re-record instead)
        /// and with `--flake-detect` (promoting a flaky result is
        /// a bug).
        #[arg(
            long,
            requires = "from_traces",
            conflicts_with = "replay_model",
            conflicts_with = "flake_detect"
        )]
        promote: bool,
        /// For `--from-traces`: flake-detection mode. Replay each
        /// trace N times; any trace producing different output
        /// across runs surfaces program-level nondeterminism the
        /// `@deterministic` attribute didn't catch. Since replay
        /// substitutes recorded responses, deterministic programs
        /// must produce identical output every time.
        #[arg(long, value_name = "N", requires = "from_traces")]
        flake_detect: Option<u32>,
    },
    /// Cross-verify effect profiles across checker, interpreter,
    /// native, and replay tiers.
    Verify {
        /// Verify every `.cor` file under this directory recursively.
        #[arg(long, value_name = "DIR", conflicts_with = "shrink")]
        corpus: Option<PathBuf>,
        /// Shrink a divergent program to a smaller reproducer.
        #[arg(long, value_name = "FILE", conflicts_with = "corpus")]
        shrink: Option<PathBuf>,
        /// Emit the structured report as JSON to stderr.
        #[arg(long)]
        json: bool,
    },
    /// Diff the composed effect profile between two revisions.
    /// Reports dimension-value drift per agent and constraints that
    /// newly fire or release because of the change.
    EffectDiff {
        /// Before revision (git ref or file path).
        before: String,
        /// After revision (git ref or file path).
        after: String,
    },
    /// Install a dimension from the Corvid effect registry.
    /// Verifies the dimension's signature, replays its algebraic-law
    /// proofs against the current toolchain, adds it to corvid.toml.
    AddDimension {
        /// Dimension spec in `name@version` form (e.g. `fairness@1.2`).
        spec: String,
        /// Effect registry index URL, local `index.toml` path, or registry directory.
        #[arg(long)]
        registry: Option<String>,
    },
    /// Remove a Corvid package dependency from corvid.toml and Corvid.lock.
    Remove {
        /// Package name in `@scope/name` form.
        name: String,
    },
    /// Refresh a Corvid package dependency through its registry.
    /// No Corvid-hosted package registry runs yet; use the manifest registry,
    /// --registry, or CORVID_PACKAGE_REGISTRY.
    Update {
        /// Package name in `@scope/name` form, or a full `@scope/name@version` spec.
        spec: String,
        /// Local or self-hosted registry index URL, directory, or `index.toml` path.
        /// Overrides the manifest registry.
        #[arg(long)]
        registry: Option<String>,
    },
    /// Aggregate routing and dispatch traces into an optimization report.
    RoutingReport {
        /// Only include events at or after this RFC3339 timestamp.
        #[arg(long)]
        since: Option<String>,
        /// Only include events at or after this git commit timestamp.
        #[arg(long)]
        since_commit: Option<String>,
        /// Emit the structured report as JSON.
        #[arg(long)]
        json: bool,
        /// Trace directory. Defaults to `target/trace`.
        #[arg(long, value_name = "PATH")]
        trace_dir: Option<PathBuf>,
    },
    /// Compute the cost / quality Pareto frontier for one prompt.
    ///
    /// Cost comes from `model_selected.cost_estimate` trace events. Quality
    /// comes from explicit eval host events named `corvid.eval.result`, so the
    /// command reports missing quality evidence instead of guessing.
    CostFrontier {
        /// Prompt to analyze.
        prompt: String,
        /// Only include events at or after this RFC3339 timestamp.
        #[arg(long)]
        since: Option<String>,
        /// Only include events at or after this git commit timestamp.
        #[arg(long)]
        since_commit: Option<String>,
        /// Emit the structured report as JSON.
        #[arg(long)]
        json: bool,
        /// Trace directory. Defaults to `target/trace`.
        #[arg(long, value_name = "PATH")]
        trace_dir: Option<PathBuf>,
    },
    /// Open runnable demos for Corvid's shipped inventions.
    Tour {
        /// List available invention demos.
        #[arg(long)]
        list: bool,
        /// Topic to load into the REPL.
        #[arg(long, value_name = "NAME")]
        topic: Option<String>,
    },
    /// Inspect semantic summaries for every Corvid import in a root file.
    ImportSummary {
        /// Root Corvid source file.
        file: PathBuf,
        /// Emit structured JSON.
        #[arg(long)]
        json: bool,
    },
    /// Run eval declarations or evaluate model migrations against traces.
    ///
    /// Default mode executes source-level `eval` declarations and writes
    /// a terminal report plus `target/eval/<file>/report.html`.
    ///
    /// `--swap-model` is the model migration mode:
    /// `corvid eval --swap-model <ID> --source <FILE> <TRACE_OR_DIR>...`.
    /// It replays recorded traces against the candidate model and reports
    /// semantic divergence without re-running unchanged tools.
    Eval {
        /// Corvid source file(s), or trace file(s)/directories with `--swap-model`.
        #[arg(value_name = "FILE_OR_TRACE")]
        inputs: Vec<PathBuf>,
        /// Corvid source the traces were recorded against.
        #[arg(long, value_name = "FILE")]
        source: Option<PathBuf>,
        /// Candidate model for retrospective migration analysis.
        #[arg(long, value_name = "ID")]
        swap_model: Option<String>,
        /// Maximum planned source-eval spend in USD.
        #[arg(long, value_name = "USD")]
        max_spend: Option<f64>,
        /// Replay a production trace directory as golden eval evidence.
        #[arg(long, value_name = "DIR")]
        golden_traces: Option<PathBuf>,
        /// Output directory for `corvid eval promote <trace.lineage.jsonl>`.
        #[arg(long, value_name = "DIR")]
        promote_out: Option<PathBuf>,
    },
    /// AI-assisted drift attribution: decompose drift between
    /// two trace runs into the four named dimensions (model /
    /// prompt / retrieval-index / input). Output's `sources`
    /// carry `(trace_id, span_id)` pairs of every event the
    /// analysis consulted — the `Grounded<T>` shape.
    EvalDrift {
        /// Baseline lineage file or directory.
        #[arg(long, value_name = "PATH")]
        baseline: PathBuf,
        /// Candidate lineage file or directory.
        #[arg(long, value_name = "PATH")]
        candidate: PathBuf,
        /// The output always includes an explanation. For example, run
        /// `corvid eval-drift --baseline old --candidate new --explain`.
        #[arg(long)]
        explain: bool,
    },
    /// AI-assisted eval fixture from a "wrong answer" feedback
    /// record. Reads the feedback JSON, looks up the matching
    /// trace, redacts via the production redaction policy, and
    /// writes a typed eval fixture to disk.
    EvalFromFeedback {
        /// Path to the feedback JSON record (must include
        /// `trace_id`, optionally `feedback_kind`,
        /// `user_correction`).
        #[arg(long, value_name = "FILE")]
        feedback: PathBuf,
        /// Trace directory. Defaults to `target/trace`.
        #[arg(long, value_name = "PATH", default_value = "target/trace")]
        trace_dir: PathBuf,
        /// Write the synthesised fixture to this path. Without
        /// `--out`, the helper prints the fixture summary to
        /// stdout and skips file emission.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
    },
    /// Re-execute a recorded trace deterministically.
    ///
    /// Default mode: substitute recorded responses for every
    /// live call and reproduce the original run byte-for-byte.
    ///
    /// With `--model <id>`: differential replay — instead of
    /// using recorded LLM results verbatim, issue each prompt
    /// against `<id>` and render a divergence report listing
    /// the steps whose output differs. Useful for testing a
    /// new model version against a corpus of prod traces
    /// without paying the full re-run cost.
    ///
    /// With `--mutate <STEP> <JSON>`: counterfactual replay —
    /// replay the trace with exactly one recorded response
    /// overridden and render the downstream behavior diff.
    /// `<STEP>` is the 1-based index among substitutable events
    /// (ToolCall / LlmCall / ApprovalRequest) as numbered in
    /// `corvid trace show <id>`.
    ///
    /// `--source <FILE>` points at the Corvid source the trace
    /// was recorded against. Eventually this will be inferred
    /// from `SchemaHeader.source_path` when populated; today
    /// it's required for any actually-execute mode (differential
    /// / plain). Modes that don't actually run (load-validation
    /// only) ignore it.
    Replay {
        /// Path to a JSONL trace file.
        trace: PathBuf,
        /// Path to the Corvid source the trace was recorded
        /// against. Required for modes that execute (default
        /// plain replay, `--model` differential, `--mutate`
        /// counterfactual). Once `SchemaHeader.source_path` is
        /// populated at record time, this flag becomes optional.
        #[arg(long, value_name = "FILE")]
        source: Option<PathBuf>,
        /// Target model for differential replay. When present,
        /// replays against this model and reports divergences
        /// against the recorded results. When absent, runs a
        /// plain reproduction. Mutually exclusive with
        /// `--mutate`.
        #[arg(long, value_name = "ID", conflicts_with = "mutate")]
        model: Option<String>,
        /// Counterfactual replay: replace the response of the
        /// substitutable event at 1-based `STEP` with `JSON`,
        /// then replay and diff. Mutually exclusive with
        /// `--model`.
        #[arg(
            long,
            num_args = 2,
            value_names = ["STEP", "JSON"],
            conflicts_with = "model",
        )]
        mutate: Option<Vec<String>>,
    },
    /// Inspect or verify the embedded Corvid ABI/capability descriptor.
    Abi {
        #[command(subcommand)]
        command: AbiCommand,
    },
    /// Generate Rust or Python host bindings from a Corvid ABI descriptor.
    Bind {
        /// Output language: `rust` or `python`.
        language: String,
        /// Path to a `.corvid-abi.json` descriptor.
        descriptor: PathBuf,
        /// Output directory for the generated crate/package.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
    },
    /// Work with reproducibility-spec bundles.
    Bundle {
        #[command(subcommand)]
        command: BundleCommand,
    },
    /// Check or simulate a Corvid approver source.
    Approver {
        #[command(subcommand)]
        command: ApproverCommand,
    },
    /// Package or replay a portable execution capsule containing
    /// the library, descriptor, trace, and manifest.
    Capsule {
        #[command(subcommand)]
        command: CapsuleCommand,
    },
    /// Inspect recorded traces under `target/trace/` (or a
    /// user-supplied directory).
    Trace {
        #[command(subcommand)]
        command: TraceCommand,
    },
    /// Inspect lineage observability stores.
    Observe {
        #[command(subcommand)]
        command: ObserveCommand,
    },
    /// Behavior-diff a PR: compile the source at two git
    /// revisions, extract the Corvid ABI descriptor from each,
    /// and render a PR behavior receipt describing every
    /// algebraic change (trust tier, `@dangerous`, `@replayable`,
    /// added / removed agents). Compares the *exported surface*
    /// — `pub extern "c"` agents and their transitive closure —
    /// since that is the AI-safety boundary a host consumes. The
    /// reviewer is itself a Corvid `@deterministic` agent (see
    /// `crates/corvid-cli/src/trace_diff/reviewer.cor`), so
    /// receipts are byte-identical across reruns. With `--traces
    /// <dir>`, each recorded trace is replayed against base and
    /// head; the receipt includes a counterfactual impact
    /// section reporting which traces would have newly diverged
    /// under the PR.
    TraceDiff {
        /// Git revision for the "before" side (typically the PR
        /// base branch tip).
        base_sha: String,
        /// Git revision for the "after" side (typically the PR
        /// head branch tip).
        head_sha: String,
        /// Path within the repo to the single `.cor` source file
        /// to compare. Multi-file sources are a follow-up slice.
        path: PathBuf,
        /// Optional directory of recorded `.jsonl` traces to
        /// replay against both SHAs. When present, the receipt
        /// gains a "Counterfactual Replay Impact" section with
        /// the newly-divergent trace population + an impact
        /// percentage.
        #[arg(long, value_name = "DIR")]
        traces: Option<PathBuf>,
        /// Whether the receipt's top-of-page prose summary is
        /// generated by an LLM. `auto` (default) uses the
        /// narrative when `CORVID_MODEL` + an `ANTHROPIC_API_KEY`
        /// / `OPENAI_API_KEY` is set, silently falls back to
        /// deterministic boilerplate otherwise. `on` hard-fails
        /// when no adapter is available. `off` skips the prompt
        /// entirely so the receipt is byte-deterministic — pick
        /// this for CI and reproducers.
        #[arg(long, value_name = "MODE", default_value = "auto")]
        narrative: String,
        /// Output format for the receipt. `markdown` (human
        /// review), `github-check` (GitHub Actions annotation
        /// commands on stdout), `json` (schema-versioned,
        /// bot-consumable), `in-toto` (SLSA/Sigstore-compatible
        /// Statement v1 with the Corvid receipt as predicate),
        /// `gitlab` (CodeClimate-compatible codequality JSON for
        /// GitLab MR widget via `artifacts.reports.codequality`),
        /// `watch` (local reactive mode comparing base SHA against
        /// the working-tree file and rerendering on change).
        /// `auto` (default) detects the environment: GitHub
        /// Actions → `github-check`, GitLab CI → `gitlab`, piped
        /// stdout → `json`, tty → `markdown`. Non-zero exit on
        /// any regression the default policy flags regardless
        /// of format.
        #[arg(long, value_name = "MODE", default_value = "auto")]
        format: String,
        /// Sign the canonical JSON receipt with the ed25519 key
        /// at the given path and emit a DSSE envelope instead
        /// of the raw `--format` output. The key file is read
        /// as 64 hex chars (32-byte ed25519 seed) or 32 raw
        /// bytes. When omitted, the CLI falls back to the
        /// `CORVID_SIGNING_KEY` env var (also hex or raw).
        /// With neither set, signing is skipped and the
        /// `--format` output prints unchanged.
        #[arg(long, value_name = "KEY_PATH")]
        sign: Option<PathBuf>,
        /// Key ID embedded in the DSSE envelope's
        /// `signatures[0].keyid` field. Free-form identifier
        /// useful for downstream verifiers to pick the right
        /// verifying key. Defaults to `corvid-default`.
        #[arg(long, value_name = "ID")]
        sign_key_id: Option<String>,
        /// Replace the baked trace-diff regression policy with a
        /// user-supplied Corvid policy body. The file must define
        /// `@deterministic agent apply_policy(receipt:
        /// PolicyReceipt) -> Verdict`; the CLI prepends the
        /// typed policy prelude so policy code reasons over
        /// structured safety facts, not raw delta-key strings.
        #[arg(long, value_name = "POLICY_COR")]
        policy: Option<PathBuf>,
        /// Enter stack mode: compose per-commit trace-diff
        /// receipts across a commit range into one algebraic
        /// `StackReceipt` with normal-form (cancelled) + history
        /// (preserved) views and `introduced_at` provenance per
        /// surviving delta. Without a value, the commit range is
        /// the positional `<base>..<head>`, always. `--stack=ci`
        /// takes the CI job's pull-request boundaries instead
        /// (`GITHUB_BASE_REF` / `CI_MERGE_REQUEST_DIFF_BASE_SHA`),
        /// and is refused outside such a job. Any other value is a
        /// git range expression (e.g. `main..feature`,
        /// `HEAD~5..HEAD`) or a comma-separated list of SHAs. Currently only emits
        /// `--format=json`; other renderers and `--sign` /
        /// `--traces` integration are not built yet.
        #[arg(
            long,
            value_name = "SPEC",
            num_args = 0..=1,
            default_missing_value = "",
        )]
        stack: Option<String>,
        /// Force full per-waypoint x per-trace replay in stack
        /// mode, disabling the algebra-directed skip that proves
        /// no-change (trace, commit) pairs don't need replay.
        /// Skip is active by default and is behaviorally
        /// equivalent to full replay; this flag exists for
        /// debugging, audit, and verifying the skip's correctness
        /// on new workloads. Not meaningful without `--stack
        /// --traces`; ignored otherwise.
        #[arg(long)]
        no_replay_skip: bool,
    },
    /// Work with receipts produced by `corvid trace-diff <base> <head> <path> --sign <key-file>`:
    /// show a receipt from the local cache by its hash, or verify
    /// a DSSE envelope against a supplied verifying key.
    Receipt {
        #[command(subcommand)]
        command: ReceiptCommand,
    },
    /// Publish and verify source packages for Corvid registries.
    Package {
        #[command(subcommand)]
        command: PackageCommand,
    },
    /// Emit a self-contained provenance statement for a Corvid cdylib.
    Claim {
        #[command(subcommand)]
        command: Option<ClaimCommand>,
        /// Print the claim explanation. Kept as an explicit flag so
        /// command transcripts read as `corvid claim --explain <cdylib>`.
        #[arg(long)]
        explain: bool,
        /// Emit the binary's guarantee rows for use with `upgrade check`.
        #[arg(long, requires = "explain")]
        json: bool,
        /// Path to the cdylib `.so` / `.dll` / `.dylib`.
        cdylib: Option<PathBuf>,
        /// Optional ed25519 verifying key. When supplied, the claim
        /// verifies the embedded ABI attestation and prints the key
        /// fingerprint.
        #[arg(long, value_name = "KEY_PATH")]
        key: Option<PathBuf>,
        /// Optional Corvid source file. When supplied, the claim
        /// independently rebuilds the ABI descriptor and proves it
        /// byte-matches the cdylib descriptor.
        #[arg(long, value_name = "SOURCE")]
        source: Option<PathBuf>,
    },
    /// Start the interactive Corvid REPL.
    Repl,
    /// Check the local environment for required tools.
    Doctor,
    /// Audit a Corvid project surface for launch-relevant risks.
    Audit {
        /// Root Corvid source file.
        file: PathBuf,
        /// Emit structured JSON.
        #[arg(long)]
        json: bool,
    },
    /// Deploy an app from what the program needs. `--plan` prints
    /// the deployment and anything that would stop it, and deploys nothing.
    Ship {
        /// App directory, holding `src/main.cor`.
        #[arg(default_value = ".")]
        app: PathBuf,
        /// Print the plan and stop. Nothing is built or published.
        #[arg(long)]
        plan: bool,
        /// How the app's connectors run once deployed: `mock`, `replay` or
        /// `real`. Required when the program declares connectors.
        #[arg(long, value_name = "MODE")]
        connector_mode: Option<String>,
        /// The host to deploy to: `fly`.
        #[arg(long, value_name = "HOST")]
        to: Option<String>,
        /// The app's name on the host. Required on the first deploy, then
        /// remembered.
        #[arg(long, value_name = "NAME")]
        name: Option<String>,
        /// Who may reach the app: `public` (anyone with the URL) or
        /// `private` (only the host's private network). Required on the
        /// first deploy, then remembered.
        #[arg(long, value_name = "WHO")]
        access: Option<String>,
        /// Where the app and its data run: a host region code, such as
        /// `ams` or `iad`. Required on the first deploy, then remembered.
        #[arg(long, value_name = "CODE")]
        region: Option<String>,
        /// The size in GB of the volume that keeps the app's files (a SQLite
        /// database, a traces folder), or `existing` when the app already
        /// has one. Required on the first deploy of an app that keeps files.
        #[arg(long, value_name = "GB")]
        volume_size: Option<String>,
        /// Answer yes to "this publishes the app", for scripts and CI.
        #[arg(long)]
        yes: bool,
        /// Redeploy the previous release (not built yet).
        #[arg(long)]
        rollback: bool,
        /// Build the signed image the deploy package describes, for a host
        /// Corvid has no adapter for, and publish nothing. Uses `docker`,
        /// or the tool `CORVID_CONTAINER` names. Needs
        /// `CORVID_DEPLOY_SIGNING_KEY`.
        #[arg(long)]
        image_only: bool,
        /// The image's tag with `--image-only`. Defaults to the app's name
        /// and the start of its source's SHA-256.
        #[arg(long, value_name = "TAG")]
        tag: Option<String>,
    },
    /// Generate deployment artifacts for a Corvid backend app.
    Deploy {
        #[command(subcommand)]
        command: DeployCommand,
    },
    /// Operator helpers for running the friends-and-family
    /// beta round: `synthesize-feedback`.
    Beta {
        #[command(subcommand)]
        command: super::beta::BetaCommand,
    },
    /// Produce signed release-channel artifacts (`release
    /// build`) or render structured release notes between two
    /// git refs (`release notes`).
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
    /// Check or apply source and stdlib migrations.
    Upgrade {
        #[command(subcommand)]
        command: UpgradeCommand,
    },
    /// Data keys for encryption at rest: `corvid keys new` prints one.
    Keys {
        #[command(subcommand)]
        command: crate::cli::keys::KeysCommand,
    },
    /// Inspect and apply checked-in database migrations.
    Migrate {
        #[command(subcommand)]
        command: MigrateCommand,
    },
    /// Enqueue and run durable local background jobs.
    Jobs {
        #[command(subcommand)]
        command: JobsCommand,
    },
    /// Governed cron: fire `schedule` declarations through the
    /// durable-jobs queue (tracing, retries, dead-letters, replay).
    Schedule {
        #[command(subcommand)]
        command: crate::cli::schedule::ScheduleCommand,
    },
    /// Inspect published orchestration-overhead benchmark archives.
    Bench {
        #[command(subcommand)]
        command: BenchCommand,
    },
    /// Inspect Corvid's canonical guarantee table — the public list of
    /// promises the compiler and runtime enforce, the pipeline phase
    /// each lives in, and the test references that prove each one.
    Contract {
        #[command(subcommand)]
        command: ContractCommand,
    },
    /// Generate a client SDK for a Corvid app from its Application
    /// Contract. `--language ts` emits the full TypeScript client
    /// (`--framework react` also drops a hooks example); `swift`,
    /// `kotlin`, and `python` emit typed models + a transport scaffold.
    /// Every language reads the same contract, so types never drift.
    Generate {
        #[command(subcommand)]
        command: GenerateCommand,
    },
    /// Inspect, validate, and exercise Corvid's built-in connectors
    /// (Gmail, Slack, GitHub/Linear tasks, Microsoft 365, calendar,
    /// local files). Real-mode operations gate on
    /// `CORVID_PROVIDER_LIVE=1` and the relevant per-provider
    /// credential env vars.
    Connectors {
        #[command(subcommand)]
        command: ConnectorsCommand,
    },
    /// Manage Corvid's auth surface: initialize the session / API
    /// key / approval stores, issue / revoke / rotate API keys.
    /// The stores are the ones `corvid serve` keeps in
    /// `CORVID_SERVE_DATA_DIR`, unless `--auth-state` or
    /// `--approvals-state` names another file; with neither, the command
    /// refuses.
    Auth {
        #[command(subcommand)]
        command: AuthCommand,
    },
    /// Manage the human-in-the-loop approval queue: list, inspect,
    /// approve, deny, expire, comment, delegate, batch-approve, and
    /// export approvals for a tenant. Every transition writes a
    /// trace + audit event the compliance review consumes.
    Approvals {
        #[command(subcommand)]
        command: ApprovalsCommand,
    },
    /// Per-app assistive helpers — deterministic typed classifiers
    /// over a Corvid app's ABI descriptor (boot summary, etc.).
    App {
        #[command(subcommand)]
        command: AppCommand,
    },
    /// Inspect the runtime's human-review queue. Reads
    /// `ReviewQueueRecord` JSONL captured by the host backend and
    /// optionally ranks by the `cost_of_being_wrong` policy so the
    /// highest-cost pending review surfaces at the top.
    ReviewQueue {
        #[command(subcommand)]
        command: ReviewQueueCommand,
    },
    /// Verify a signed `/__ops` snapshot from a live Corvid
    /// backend. Operators pipe `curl http://prod/__ops >
    /// ops.json` then run `corvid ops show --envelope-file
    /// ops.json --pubkey deploy.pub` to confirm the binary at
    /// the URL matches the expected signing key and the
    /// snapshot has not been tampered with in transit.
    Ops {
        #[command(subcommand)]
        command: OpsCommand,
    },
}

/// `corvid add <kind>` — the capability surface (Phase 49). One verb
/// for extending a project; each kind lands as visible source +
/// declarative config.
#[derive(clap::Subcommand, Debug)]
pub enum AddCommand {
    /// Add a skill: an effect-audited package vendored into
    /// `src/skills/<name>/`. The skill's capability label (what it
    /// uses, at what trust/cost, touching which data) is computed
    /// from its SOURCE, shown for consent, and re-verified on every
    /// check/run.
    Skill {
        /// Skill source: a local directory containing `skill.toml`,
        /// `github:org/repo[/subdir][@ref]`, or
        /// `git:<url>[#ref][//subdir]`.
        source: String,
        /// Accept the capability label non-interactively.
        #[arg(long)]
        yes: bool,
        /// Publisher's ed25519 verifying key (hex or raw 32 bytes)
        /// to verify the skill's `skill.sig` signature.
        #[arg(long)]
        publisher_key: Option<PathBuf>,
    },
    /// Add an MCP server: writes the `[mcp.servers.<name>]` entry,
    /// connects, discovers the server's tools, and generates a TYPED
    /// module (`src/mcp/<name>.cor`) — one typed wrapper per tool.
    /// Untrusted servers stay approval-gated.
    Mcp {
        /// Server name (becomes the config key and module name).
        name: String,
        /// Stdio transport: the command to spawn (repeat for args,
        /// e.g. `--cmd npx --cmd my-mcp-server`).
        #[arg(long = "cmd")]
        cmd: Vec<String>,
        /// HTTP transport: the server URL.
        #[arg(long)]
        url: Option<String>,
        /// Mark the server trusted (`trust = "autonomous"`): calls
        /// skip the approver. Default is approval-gated.
        #[arg(long)]
        trusted: bool,
    },
    /// Add a connector scaffold for a shipped provider: generates
    /// `src/connectors/<provider>.cor` from the connector's manifest
    /// (scopes become effects; approval-required operations are
    /// `dangerous`), with the setup checklist in the header.
    Connector {
        /// Provider name (see `corvid connectors list`).
        provider: String,
    },
    /// Add a Corvid package dependency and write/update Corvid.lock.
    /// No Corvid-hosted package registry runs yet; pass --registry or
    /// set CORVID_PACKAGE_REGISTRY to a local/self-hosted index.
    Package {
        /// Package spec in `@scope/name@version` form.
        spec: String,
        /// Local or self-hosted registry index URL, directory, or `index.toml` path.
        #[arg(long)]
        registry: Option<String>,
    },
}

/// `corvid skill <verb>` — publisher + maintenance verbs for skills.
#[derive(clap::Subcommand, Debug)]
pub enum SkillCommand {
    /// Sign a skill directory: write `skill.sig` (a DSSE envelope
    /// over the skill's content manifest) so consumers can verify
    /// publisher identity + content integrity at add time.
    Sign {
        /// The skill directory (contains `skill.toml`).
        dir: PathBuf,
        /// ed25519 signing key file (64 hex chars or 32 raw bytes).
        /// Falls back to the CORVID_SIGNING_KEY env var.
        #[arg(long)]
        key: Option<PathBuf>,
    },
    /// Re-fetch an installed skill from its pinned source; on
    /// change, show the new capability label and re-consent before
    /// replacing the vendored copy.
    Update {
        /// The installed skill's name (its `src/skills/<name>/`).
        name: String,
        /// Accept the new label non-interactively.
        #[arg(long)]
        yes: bool,
    },
}

/// `corvid mcp <verb>` — maintenance for configured MCP servers.
#[derive(clap::Subcommand, Debug)]
pub enum McpCommand {
    /// Run the compiler as an MCP server over stdio, so a coding assistant
    /// can ask about this project: its diagnostics, what an error code
    /// means, and its actions. Read-only: it never writes a file, runs a
    /// program or calls a model.
    Serve {
        /// The project directory (entry `src/main.cor`) or a `.cor` file.
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Re-discover a configured server's tools and regenerate its
    /// typed module (`src/mcp/<name>.cor`).
    Regen {
        /// The server name as configured in `[mcp.servers.<name>]`.
        name: String,
    },
}

/// How `corvid graph` writes the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum GraphFormat {
    Text,
    Mermaid,
    Json,
}
