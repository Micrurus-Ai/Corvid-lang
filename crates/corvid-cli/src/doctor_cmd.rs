//! `corvid doctor`: says whether this install can run a first project, then
//! what later features need and whether each is present.
//!
//! The output has three parts, in the order a newcomer needs them:
//!
//! 1. **First run.** `corvid new` and `corvid run` need nothing but this
//!    binary: a new project's AI step answers from recorded answers, with no
//!    account or key. Doctor says so in one line.
//! 2. **Later, when you need them.** A C compiler (native builds), Rust
//!    (building Corvid from source, Rust tools), the wasm target,
//!    a live model, Ollama and Python. A missing one is noted, never an error.
//! 3. **Settings.** Each `CORVID_*` setting that is set is validated, and a
//!    value that is set but invalid fails doctor with the value redacted.
//!    Unset settings are listed on one line: each has its documented default.

use anyhow::Result;
use std::path::{Path, PathBuf};

/// A setting doctor validates when it is set.
struct Setting {
    name: &'static str,
    label: &'static str,
    valid: fn(&str) -> bool,
}

const SETTINGS: &[Setting] = &[
    Setting {
        name: "CORVID_PORT",
        label: "backend listen port",
        valid: |v| v.parse::<u16>().is_ok(),
    },
    Setting {
        name: "CORVID_HANDLER_TIMEOUT_MS",
        label: "backend handler timeout",
        valid: |v| v.parse::<u64>().is_ok(),
    },
    Setting {
        name: "CORVID_MAX_REQUESTS",
        label: "backend graceful drain request limit",
        valid: |v| v.parse::<u64>().is_ok_and(|n| n > 0),
    },
];

pub(crate) fn cmd_doctor() -> Result<u8> {
    use corvid_driver::load_dotenv_walking;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dotenv = load_dotenv_walking(&cwd);

    println!("corvid doctor\n");
    println!("First run");
    println!(
        "  OK ready: `corvid new hello && cd hello && corvid run` needs no account or key \
         (a new project's AI step uses recorded answers)"
    );
    if let Some(p) = &dotenv {
        println!("  OK .env loaded from {}", p.display());
    }

    let mut ok = true;
    println!("\nLater, when you need them");
    match corvid_driver::native_linker_status() {
        Ok(path) => println!("  OK C compiler for native builds ({})", path.display()),
        Err(missing) => println!("  .. {missing}"),
    }
    // A server build compiles its wrapper with cargo: the build's own
    // check, so doctor and the build never disagree.
    match corvid_driver::server_build_toolchain_status() {
        Ok(()) => println!("  OK Rust, needed for `corvid build --target server`, to write tools in Rust and to build Corvid from source"),
        Err(corvid_driver::ServerToolchainMissing::NotInstalled) => println!("  .. Rust not installed: needed for `corvid build --target server`, to write tools in Rust and to build Corvid from source (`curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`)"),
        Err(corvid_driver::ServerToolchainMissing::DidNotRun(said)) => println!("  .. Rust is installed but cargo did not run, and `corvid build --target server` needs it (with rustup, `rustup default stable` chooses a toolchain for this home folder): {said}"),
    }
    optional(
        command_output("rustup", &["target", "list", "--installed"])
            .is_some_and(|stdout| stdout.contains("wasm32-unknown-unknown")),
        "wasm32-unknown-unknown target, needed only for `--target=wasm`",
        "wasm target not installed: needed only for `--target=wasm` (`rustup target add wasm32-unknown-unknown`)",
    );
    ok &= live_model_status();
    optional(
        command_succeeds("ollama", &["--version"]),
        "Ollama, needed only for local-model demos",
        "Ollama not installed: needed only for local-model demos",
    );
    // The same lookup a program's first Python call makes.
    match corvid_runtime::python_plugin::python_status() {
        Ok(_) => println!("  OK Python tools (`tools.py`) can load"),
        Err(missing) => println!("  .. Python tools unavailable, needed only for `tools.py`: {missing}"),
    }

    // These configure a server built with `corvid build --target=server`;
    // `corvid serve` takes `--port` instead (first-hour audit, macOS
    // stumble 34).
    println!("\nSettings for a server built with `corvid build --target=server`");
    let mut unset = Vec::new();
    for setting in SETTINGS {
        match std::env::var(setting.name) {
            Ok(value) if (setting.valid)(&value) => {
                println!("  OK {} valid ({})", setting.name, setting.label)
            }
            Ok(_) => {
                ok = false;
                println!(
                    "  XX {} invalid ({}); value redacted",
                    setting.name, setting.label
                );
            }
            Err(_) => unset.push(setting.name),
        }
    }
    // A setting no server reads any more, which a server refuses to start
    // with; the line says what it did and what to do instead.
    for line in corvid_runtime::retired_settings::set_in_environment() {
        ok = false;
        println!("  XX {line}");
    }
    // A setting still read for now, which a declaration in the program
    // replaces: a server warns as it starts.
    for line in corvid_runtime::retired_settings::retiring_in_environment() {
        println!("  .. {line}");
    }
    // A test switch that is on here. It is right for a test and wrong for
    // production, which only the reader knows, so it is said and not
    // marked as something to fix. The value is never shown.
    for switch in corvid_runtime::test_switches::SWITCHES {
        if switch.is_on(std::env::var(switch.name).ok().as_deref()) {
            println!(
                "  .. {} is set, a test switch. {}. `corvid serve` and a jobs worker refuse to start with it unless they are given `--for-tests`",
                switch.name, switch.refusal_says
            );
        }
    }
    if let Ok(value) = std::env::var("CORVID_APPROVER") {
        println!("  OK CORVID_APPROVER = {value}");
    }
    if !unset.is_empty() {
        println!("  .. not set, defaults apply: {}", unset.join(", "));
    }
    if let Some(path) = find_upward(&cwd, "Corvid.lock") {
        println!("  OK registry lockfile found at {}", path.display());
    }

    println!();
    if ok {
        println!("Nothing to fix.");
    } else {
        println!("Fix the lines marked XX above.");
    }
    Ok(if ok { 0 } else { 1 })
}

/// Prints a later-only need: present, or a note saying when it is needed.
fn optional(present: bool, name: &str, missing: &str) {
    if present {
        println!("  OK {name}");
    } else {
        println!("  .. {missing}");
    }
}

/// Reports whether live model calls are configured. Returns false only when
/// the configuration contradicts itself: a model is chosen whose provider
/// has no key.
fn live_model_status() -> bool {
    use corvid_runtime::llm::providers::{provider_for_model, PROVIDERS};
    let keys: Vec<&str> = PROVIDERS
        .iter()
        .filter(|provider| provider.key_required && provider.key_from_env().is_some())
        .map(|provider| provider.key_vars[0])
        .collect();

    let Ok(m) = std::env::var("CORVID_MODEL") else {
        if keys.is_empty() {
            println!(
                "  .. live model not configured: needed only for `corvid run --live`; \
                 set CORVID_MODEL and the provider's key"
            );
        } else {
            println!(
                "  .. {} set, but CORVID_MODEL is not: set it to use `corvid run --live`",
                keys.join(" and ")
            );
        }
        return true;
    };
    // The provider table the runtime wires from says which key `m` needs.
    match provider_for_model(&m) {
        Some(provider) if provider.key_required && provider.key_from_env().is_none() => {
            println!("  XX CORVID_MODEL is `{m}` but {} is not set", provider.key_vars.join(" or "));
            false
        }
        _ => {
            println!("  OK live model: CORVID_MODEL = {m}");
            true
        }
    }
}

fn command_succeeds(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

fn command_output(program: &str, args: &[&str]) -> Option<String> {
    std::process::Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).to_string())
}

fn find_upward(start: &Path, name: &str) -> Option<PathBuf> {
    let mut current = Some(start);
    while let Some(dir) = current {
        let candidate = dir.join(name);
        if candidate.exists() {
            return Some(candidate);
        }
        current = dir.parent();
    }
    None
}
