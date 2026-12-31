//! `corvid build` CLI dispatch — slice 13 / artifact emission
//! surface, decomposed in Phase 20j-A1.
//!
//! Two entry points:
//!
//! - [`cmd_build`] dispatches on `--target` (the names in
//!   [`target::BuildTargetName::ALL`]) and writes the per-target
//!   artifact through `corvid_driver::build_*_to_disk` helpers.
//!   Optional flags emit a generated header file, the ABI
//!   descriptor, or a signed DSSE attestation.
//! - [`cmd_build_library`] is the shared helper for the
//!   library targets that write a `.so` / `.dll` / `.dylib`.

use anyhow::{Context, Result};
use corvid_driver::{
    build_job_runner_to_disk_with, build_native_to_disk_with, build_server_to_disk_with, build_target_to_disk_with,
    build_wasm_to_disk, render_all_pretty, BuildTarget, NativeBuildOptions,
};
use std::path::Path;

use corvid_driver::show_warnings;

pub(crate) mod target;
pub(crate) mod web;

use target::BuildTargetName;

pub(crate) fn cmd_build(
    file: &Path,
    target: &str,
    tools_lib: Option<&Path>,
    header: bool,
    abi_descriptor: bool,
    all_artifacts: bool,
    sign_key_path: Option<&Path>,
    key_id: Option<&str>,
    python_from: Option<&Path>,
    for_tests: bool,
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
    // Retired 2026-11-25: the Python transpiler predated most of the
    // language and degraded what it could not express, so a build
    // that looked successful was a partial translation.
    if matches!(target, "python" | "py") {
        anyhow::bail!(
            "the `python` build target was retired: it could not express tables, decimals, time, conflicts or most of the standard library. Build natively with `corvid build {}`, run the program with `corvid run`, or serve it with `corvid serve`",
            file.display()
        );
    }
    let Some(target) = BuildTargetName::named(target) else {
        anyhow::bail!("{}", BuildTargetName::unknown(target));
    };
    if sign_key_path.is_some() && target != BuildTargetName::Cdylib {
        anyhow::bail!(
            "`--sign` is only valid for `--target=cdylib` — descriptor attestations are bound to the embedded cdylib descriptor symbol"
        );
    }
    let extra_libs_owned: Vec<&Path> = tools_lib.iter().copied().collect();
    // A standalone Python goes beside a native program, job runner or
    // server; no other target places one, so the flag is refused there.
    if python_from.is_some() && !matches!(target, BuildTargetName::Native | BuildTargetName::Jobs | BuildTargetName::Server) {
        anyhow::bail!(
            "`--python-from` gives the standalone Python placed beside a native program, job runner or server; it is not valid for `{}`",
            target.name()
        );
    }
    // A build for tests makes something that runs natively; a web bundle
    // and a WebAssembly module read no test switch.
    if for_tests && matches!(target, BuildTargetName::Web | BuildTargetName::Wasm) {
        anyhow::bail!(
            "`--for-tests` builds a native program, job runner, server or library that may be started with a test switch set; it is not valid for `{}`",
            target.name()
        );
    }
    let options = NativeBuildOptions { python_from: python_from.map(Path::to_path_buf), for_tests };
    match target {
        BuildTargetName::Native => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_native_to_disk_with(file, &extra_libs_owned, &options)
                .with_context(|| format!("failed to build `{}` (native)", file.display()))?;
            show_warnings(&out.warnings, file, &out.source);
            if let Some(path) = out.output_path {
                println!("built: {} -> {}", file.display(), path.display());
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        // A job runner (native durable jobs ND-2): one binary that runs
        // whichever agent its durable job names, as a worker's job.
        BuildTargetName::Jobs => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_job_runner_to_disk_with(file, &extra_libs_owned, &options)
                .with_context(|| format!("failed to build `{}` (jobs)", file.display()))?;
            show_warnings(&out.warnings, file, &out.source);
            if let Some(path) = out.output_path {
                println!("built: {} -> {}", file.display(), path.display());
                println!("run a job with: CORVID_JOB_QUEUE=<queue database> CORVID_JOB_ID=<job id> {}", path.display());
                Ok(0)
            } else {
                eprint!("{}", render_all_pretty(&out.diagnostics, file, &out.source));
                Ok(1)
            }
        }
        BuildTargetName::Server => {
            if header || abi_descriptor {
                anyhow::bail!(
                    "`--header`, `--abi-descriptor`, and `--all-artifacts` are only valid for library targets"
                );
            }
            let out = build_server_to_disk_with(file, &extra_libs_owned, &options)
                .with_context(|| format!("failed to build `{}` (server)", file.display()))?;
            show_warnings(&out.warnings, file, &out.source);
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
        BuildTargetName::Web => {
            if header || abi_descriptor || tools_lib.is_some() {
                anyhow::bail!("web bundles accept a Corvid application entrypoint without library artifact flags");
            }
            web::build(file)
        }
        BuildTargetName::Wasm => {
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
            show_warnings(&out.warnings, file, &out.source);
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
        BuildTargetName::Cdylib => cmd_build_library(
            file,
            BuildTarget::Cdylib,
            &extra_libs_owned,
            header,
            abi_descriptor,
            sign_key_path,
            key_id,
            &options,
        ),
        BuildTargetName::Staticlib => {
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
                &options,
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
    options: &NativeBuildOptions,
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
    let out = build_target_to_disk_with(file, target, header, abi_descriptor, tools_libs, signing, options)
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
    show_warnings(&out.warnings, file, &out.source);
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
