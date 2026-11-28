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
    Setting {
        name: "CORVID_TOKEN_KEY",
        label: "connector token encryption key, 64 hex characters",
        valid: |v| v.len() == 64 && v.chars().all(|ch| ch.is_ascii_hexdigit()),
    },
];

pub(crate) fn cmd_doctor() -> Result<u8> {
    use corvid_driver::load_dotenv_walking;

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dotenv = load_dotenv_walking(&cwd);

    println!("corvid doctor\n");
    println!("First run");
    println!(
        "  OK ready: `corvid new notes && cd notes && corvid run` needs no account or key \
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
    optional(
        command_succeeds("cargo", &["--version"]) && command_succeeds("rustc", &["--version"]),
        "Rust toolchain",
        "Rust not installed: needed only to build Corvid from source or to write tools in Rust",
    );
    optional(
        command_output("rustup", &["target", "list", "--installed"])
            .is_some_and(|stdout| stdout.contains("wasm32-unknown-unknown")),
        "wasm32-unknown-unknown target",
        "wasm target not installed: needed only for `--target=wasm` (`rustup target add wasm32-unknown-unknown`)",
    );
    ok &= live_model_status();
    optional(
        command_succeeds("ollama", &["--version"]),
        "Ollama",
        "Ollama not installed: needed only for local-model demos",
    );
    optional(
        command_succeeds("python3", &["--version"]) || command_succeeds("python", &["--version"]),
        "Python",
        "Python not installed: needed only for tools written in Python (`tools.py`)",
    );

    println!("\nSettings");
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
    let model = std::env::var("CORVID_MODEL").ok();
    let anthropic = std::env::var("ANTHROPIC_API_KEY").is_ok();
    let openai = std::env::var("OPENAI_API_KEY").is_ok();
    let keys: Vec<&str> = [("ANTHROPIC_API_KEY", anthropic), ("OPENAI_API_KEY", openai)]
        .into_iter()
        .filter_map(|(name, set)| set.then_some(name))
        .collect();

    let Some(m) = model else {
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
    let needs = if m.starts_with("claude-") {
        Some(("ANTHROPIC_API_KEY", anthropic))
    } else if ["gpt-", "o1-", "o3-", "o4-"]
        .iter()
        .any(|prefix| m.starts_with(prefix))
    {
        Some(("OPENAI_API_KEY", openai))
    } else {
        None
    };
    match needs {
        Some((key, false)) => {
            println!("  XX CORVID_MODEL is `{m}` but {key} is not set");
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
