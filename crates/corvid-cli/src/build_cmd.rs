//! `corvid build` CLI dispatch — slice 13 / artifact emission
//! surface, decomposed in Phase 20j-A1.
//!
//! Two entry points:
//!
//! - [`cmd_build`] dispatches on `--target`
//!   (`python` / `wasm` / `native` / `jobs` / `cdylib` / `staticlib` /
//!   `typescript` / `server`) and writes the per-target
//!   artifact through `corvid_driver::build_*_to_disk` helpers.
//!   Optional flags emit a generated header file, the ABI
//!   descriptor, or a signed DSSE attestation.
//! - [`cmd_build_library`] is the shared helper for the
//!   library targets that write a `.so` / `.dll` / `.dylib`.

use anyhow::{Context, Result};
use corvid_driver::{
    build_job_runner_to_disk, build_native_to_disk, build_server_to_disk, build_target_to_disk,
    build_wasm_to_disk, render_all_pretty, BuildTarget,
};
use std::path::Path;

mod web;

pub(crate) fn cmd_build(
    file: &Path,
    target: &str,
    tools_lib: Option<&Path>,
    header: bool,
    abi_descriptor: bool,
    all_artifacts: bool,
    sign_key_path: Option<&Path>,
    key_id: Option<&str>,
) -> Result<u8> {
    let header = header || all_artifacts;
    let abi_descriptor = abi_descriptor || all_artifacts;
    if let Some(lib) = tools_lib {
        if !lib.exists() {
            anyhow::bail!(
                "--with-tools-lib `{}` does not exist — build the tools crate first (`cargo build -p <your-tools-crate> --release`)",
                lib.display()
            );
        }
    }
    if sign_key_path.is_some() && target != "cdylib" {
        anyhow::bail!(
            "`--sign` is only valid for `--target=cdylib` — descriptor attestations are bound to the embedded cdylib descriptor symbol"
        );
    }
    let extra_libs_owned: Vec<&Path> = tools_lib.iter().copied().collect();
    match target {
        // Retired 2026-11-25: the Python transpiler predated most of the
        // language and degraded what it could not express, so a build
        // that looked successful was a partial translation.
        "python" | "py" => anyhow::bail!(
            "the `python` build target was retired: it could not express tables, decimals, time, conflicts or most of the standard library. Build natively with `corvid build {}`, run the program with `corvid run`, or serve it with `corvid serve`",
            file.display()
        ),
        "native" => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_native_to_disk(file, &extra_libs_owned)
                .with_context(|| format!("failed to build `{}` (native)", file.display()))?;
            if let Some(path) = out.output_path {
                println!("built: {} -> {}", file.display(), path.display());
                note_recorded_answers(file, &out.source);
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        // A job runner (native durable jobs ND-2): one binary that runs
        // whichever agent its durable job names, as a worker's job.
        "jobs" => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_job_runner_to_disk(file, &extra_libs_owned)
                .with_context(|| format!("failed to build `{}` (jobs)", file.display()))?;
            if let Some(path) = out.output_path {
                println!("built: {} -> {}", file.display(), path.display());
                println!("run a job with: CORVID_JOB_QUEUE=<queue database> CORVID_JOB_ID=<job id> {}", path.display());
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        "server" => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_server_to_disk(file, &extra_libs_owned)
                .with_context(|| format!("failed to build `{}` (server)", file.display()))?;
            if let Some(path) = out.output_path {
                println!("built: {} -> {}", file.display(), path.display());
                if let Some(handler) = out.handler_path {
                    println!("handler: {}", handler.display());
                }
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        "web" => {
            if header || abi_descriptor || tools_lib.is_some() {
                anyhow::bail!("web bundles accept a Corvid application entrypoint without library artifact flags");
            }
            web::build(file)
        }
        "wasm" => {
            if tools_lib.is_some() {
                anyhow::bail!(
                    "`--with-tools-lib` is not valid for `wasm`: a WebAssembly build cannot link a tools library yet. Build for the native target, or leave the flag out"
                );
            }
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_wasm_to_disk(file)
                .with_context(|| format!("failed to build `{}` (wasm)", file.display()))?;
            if let Some(path) = out.wasm_path {
                println!("built: {} -> {}", file.display(), path.display());
                if let Some(js) = out.js_loader_path {
                    println!("loader: {}", js.display());
                }
                if let Some(types) = out.ts_types_path {
                    println!("types: {}", types.display());
                }
                if let Some(manifest) = out.manifest_path {
                    println!("manifest: {}", manifest.display());
                }
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        "cdylib" => cmd_build_library(
            file,
            BuildTarget::Cdylib,
            &extra_libs_owned,
            header,
            abi_descriptor,
            sign_key_path,
            key_id,
        ),
        "staticlib" => {
            if abi_descriptor {
                anyhow::bail!(
                    "`--abi-descriptor` and `--all-artifacts` are only valid for `cdylib`"
                );
            }
            cmd_build_library(
                file,
                BuildTarget::Staticlib,
                &extra_libs_owned,
                header,
                false,
                None,
                None,
            )
        }
        other => {
            anyhow::bail!(
                "unknown target `{other}`; valid: `python` (default), `native`, `server`, `web`, `wasm`, `cdylib`, `staticlib`"
            )
        }
    }
}

fn cmd_build_library(
    file: &Path,
    target: BuildTarget,
    tools_libs: &[&Path],
    header: bool,
    abi_descriptor: bool,
    sign_key_path: Option<&Path>,
    key_id: Option<&str>,
) -> Result<u8> {
    // Resolve the signing key once at flag-parse time. The driver
    // stays string-typed; key parsing belongs at the CLI boundary
    // so failure modes surface with `--sign`'s context.
    let signing = match sign_key_path {
        Some(path) => {
            let key =
                corvid_abi::load_signing_key(&corvid_abi::KeySource::Path(path.to_path_buf()))
                    .with_context(|| format!("loading --sign key from `{}`", path.display()))?;
            Some(corvid_driver::SigningRequest {
                key,
                key_id: key_id.unwrap_or("build-key").to_string(),
            })
        }
        None => match std::env::var("CORVID_SIGNING_KEY") {
            Ok(value) if !value.is_empty() => {
                let key = corvid_abi::load_signing_key(&corvid_abi::KeySource::Env(value))
                    .context("loading signing key from CORVID_SIGNING_KEY env var")?;
                Some(corvid_driver::SigningRequest {
                    key,
                    key_id: key_id.unwrap_or("build-key").to_string(),
                })
            }
            _ => None,
        },
    };
    let out = build_target_to_disk(file, target, header, abi_descriptor, tools_libs, signing)
        .with_context(|| {
            format!(
                "failed to build `{}` ({})",
                file.display(),
                match target {
                    BuildTarget::Native => "native",
                    BuildTarget::Cdylib => "cdylib",
                    BuildTarget::Staticlib => "staticlib",
                }
            )
        })?;
    if let Some(path) = out.output_path {
        println!("built: {} -> {}", file.display(), path.display());
        if let Some(header_path) = out.header_path {
            println!("header: {}", header_path.display());
        }
        if let Some(abi_descriptor_path) = out.abi_descriptor_path {
            println!("abi descriptor: {}", abi_descriptor_path.display());
        }
        if out.signed {
            println!("attestation: signed (CORVID_ABI_ATTESTATION embedded)");
        }
        Ok(0)
    } else {
        eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
        Ok(1)
    }
}


/// A project that answers model calls from recordings under `corvid run`
/// builds a binary that asks a live model, so the starter's binary stops at
/// its first prompt with no model named. Say so when it is built, and how
/// to run it either way (first-hour audit, macOS stumble 33).
fn note_recorded_answers(file: &std::path::Path, source: &str) {
    let calls_models = corvid_driver::program_requirements(source, file).is_ok_and(|requirements| requirements.calls_models);
    let recorded = corvid_driver::load_recorded_answers(file).ok().flatten().is_some();
    if calls_models && recorded {
        eprintln!(
            "note: `corvid run` answers this program's model calls from the recordings in `{dir}`; the built binary asks a live model. To run it from the recordings, set {env}={dir}; to ask a model, set CORVID_MODEL and the provider's key.",
            dir = corvid_driver::answers_dir_for(file).display(),
            env = corvid_runtime::llm::providers::RECORDED_ANSWERS_DIR_ENV,
        );
    }
}
