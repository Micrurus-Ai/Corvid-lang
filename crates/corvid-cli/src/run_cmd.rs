//! `corvid run` CLI dispatch — slice 14 / program-execution
//! surface, decomposed in Phase 20j-A1.
//!
//! Dispatches on the runtime target:
//!
//! - `auto` (default): native AOT tier when the IR is tool-free
//!   and uses only supported command-line boundary types, or when
//!   tool-using code has a companion tools staticlib provided;
//!   interpreter otherwise (with a stderr notice).
//! - `native`: forces the native AOT tier; errors if the program
//!   is not eligible.
//! - `interp` / `interpreter`: forces the interpreter tier.

use anyhow::{Context, Result};
use corvid_ast::ConnectorMode;
use corvid_driver::{load_corvid_config_for, run_showing_engine, RunTarget};
use std::path::Path;

/// Parse the `--mode` value into a connector execution mode. `None`
/// (the flag omitted) stays `None` — a connector program then refuses
/// to start at the connector startup closure, naming the decision.
///
/// Shared with `corvid serve` so the two entry points resolve the mode
/// identically; a second copy would be a place for them to drift.
pub(crate) fn parse_connector_mode(mode: Option<&str>) -> Result<Option<ConnectorMode>> {
    match mode {
        None => Ok(None),
        Some("mock") => Ok(Some(ConnectorMode::Mock)),
        Some("replay") => Ok(Some(ConnectorMode::Replay)),
        Some("real") => Ok(Some(ConnectorMode::Real)),
        Some(other) => anyhow::bail!(
            "unknown connector `--mode {other}`; valid: `mock`, `replay`, `real`"
        ),
    }
}

pub(crate) fn cmd_run(
    file: &Path,
    target: &str,
    tools_lib: Option<&Path>,
    mode: Option<&str>,
    show_engine: bool,
    args: &[String],
    for_tests: bool,
) -> Result<u8> {
    let connector_mode = parse_connector_mode(mode)?;
    if let Some(code) = crate::commands::misc::fail_on_skill_label_violations(file) {
        return Ok(code);
    }
    let configured_target;
    let target = if target == "auto" {
        configured_target = load_corvid_config_for(file)
            .and_then(|config| config.run.target)
            .unwrap_or_else(|| "auto".to_string());
        configured_target.as_str()
    } else {
        target
    };

    let rt = match target {
        "auto" => RunTarget::Auto,
        "native" => RunTarget::Native,
        "interp" | "interpreter" => RunTarget::Interpreter,
        other => anyhow::bail!(
            "unknown target `{other}`; valid: `auto` (default), `native`, `interpreter`"
        ),
    };
    if let Some(lib) = tools_lib {
        if !lib.exists() {
            anyhow::bail!(
                "--with-tools-lib `{}` does not exist — build the tools crate first (`cargo build -p <your-tools-crate> --release`)",
                lib.display()
            );
        }
    }
    // Auto: native AOT tier when the IR is tool-free and uses only
    // supported command-line boundary types, or when tool-using code
    // has a companion tools staticlib provided.
    // Interpreter otherwise (with a stderr notice). Native-required
    // and interpreter-forced are the explicit overrides. See
    // `RunTarget` docs in corvid-driver for the exact semantics.
    // `--for-tests` asks for a test run: only then is `CORVID_APPROVE_AUTO`
    // honoured. The driver decides, after the project's `.env` files are
    // read and before anything is built or started.
    let made_for = corvid_runtime::test_switches::MadeFor::developer_command("corvid run", for_tests);
    run_showing_engine(file, rt, tools_lib, args, connector_mode, show_engine, &made_for)
        .with_context(|| format!("failed to run `{}`", file.display()))
}
