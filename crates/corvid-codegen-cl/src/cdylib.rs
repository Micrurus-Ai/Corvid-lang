use crate::errors::CodegenError;
use crate::link::binary_path_for;
use crate::target::{
    object_extension, shared_library_path_for, static_library_path_for, BuildTarget,
};
use corvid_ir::{IrExternAbi, IrFile};
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn build_library_to_disk(
    ir: &IrFile,
    module_name: &str,
    requested_path: &Path,
    build_target: BuildTarget,
    extra_tool_libs: &[&Path],
    embedded_descriptor: Option<&[u8]>,
    embedded_attestation: Option<&[u8]>,
    built_for: crate::BuiltFor,
) -> Result<PathBuf, CodegenError> {
    if !ir
        .agents
        .iter()
        .any(|agent| matches!(agent.extern_abi, Some(IrExternAbi::C)))
    {
        // Slice 33Q12c (maintainer-as-reviewer-2026-06-05 Minor):
        // anchor the diagnostic at the first agent's declaration
        // span when the file HAS any agents (so the reviewer sees
        // "add `pub extern \"c\"` before this agent" rendered
        // inline) instead of the prior `0..0` zero-width anchor at
        // the file start. Falls back to `0..0` only when the file
        // declares no agents at all — at that point there's no
        // useful source location to point at and the message text
        // is the only signal.
        let anchor_span = ir
            .agents
            .first()
            .map(|a| a.span)
            .unwrap_or_else(|| corvid_ast::Span::new(0, 0));
        return Err(CodegenError::not_supported(
            "library targets (cdylib / staticlib) need at least one \
             `pub extern \"c\"` agent — the C-ABI entry point the \
             linker exports. Add `pub extern \"c\"` to an agent that \
             takes scalar parameters (Int / Float / Bool / String) and \
             returns a scalar / `Grounded<scalar>` / `Nothing`. See \
             `docs/reference/exported-abi.md` for the full ABI surface",
            anchor_span,
        ));
    }

    let out_path = match build_target {
        BuildTarget::Cdylib => shared_library_path_for(
            requested_path.parent().unwrap_or(Path::new(".")),
            requested_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(module_name),
        ),
        BuildTarget::Staticlib => static_library_path_for(
            requested_path.parent().unwrap_or(Path::new(".")),
            requested_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(module_name),
        ),
        BuildTarget::Native => binary_path_for(
            requested_path.parent().unwrap_or(Path::new(".")),
            requested_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(module_name),
        ),
    };

    let obj_dir = tempfile::Builder::new()
        .prefix("corvid-lib-obj-")
        .tempdir()
        .map_err(|e| CodegenError::io(format!("tempdir: {e}")))?;
    let object_path = obj_dir
        .path()
        .join(format!("{module_name}.{}", object_extension()));
    crate::compile_object(
        ir,
        module_name,
        &object_path,
        crate::ObjectEntry::Library,
        embedded_descriptor,
        embedded_attestation,
        // Library target: dispatch tool calls through the runtime
        // registry so the cdylib/staticlib links without the host's
        // tools (the host registers them at load).
        true,
        built_for,
    )?;

    match build_target {
        BuildTarget::Cdylib => link_shared_library(
            &object_path,
            &out_path,
            extra_tool_libs,
            exported_symbols(ir, embedded_attestation.is_some()),
        )?,
        BuildTarget::Staticlib => link_static_archive(&object_path, &out_path)?,
        BuildTarget::Native => unreachable!("library builder called with native target"),
    }

    Ok(out_path)
}

fn exported_symbols(ir: &IrFile, has_attestation: bool) -> Vec<String> {
    let mut exports = ir
        .agents
        .iter()
        .filter(|agent| matches!(agent.extern_abi, Some(IrExternAbi::C)))
        .map(|agent| agent.name.clone())
        .collect::<Vec<_>>();
    if ir.agents.iter().any(|agent| {
        matches!(agent.extern_abi, Some(IrExternAbi::C))
            && match &agent.return_ty {
                corvid_types::Type::String => true,
                corvid_types::Type::Grounded(inner) => {
                    matches!(&**inner, corvid_types::Type::String)
                }
                // Slice 33Q8: struct extern-c returns leave the
                // wrapper as `const char*` JSON, allocated via
                // `corvid_string_into_cstr`. The C caller must
                // free them via `corvid_free_string`, so the
                // symbol needs export whenever any extern-c agent
                // returns a struct.
                corvid_types::Type::Struct(_)
                | corvid_types::Type::ImportedStruct(_) => true,
                _ => false,
            }
    }) {
        exports.push("corvid_free_string".into());
    }
    if has_attestation {
        exports.push(corvid_abi::CORVID_ABI_ATTESTATION_SYMBOL.to_string());
    }
    exports.extend(
        [
            corvid_abi::CORVID_ABI_DESCRIPTOR_SYMBOL,
            "corvid_abi_descriptor_json",
            "corvid_abi_descriptor_hash",
            "corvid_abi_verify",
            "corvid_list_agents",
            "corvid_find_agents_where",
            "corvid_agent_signature_json",
            "corvid_pre_flight",
            "corvid_call_agent",
            "corvid_free_result",
            // Why a direct call failed, which the header tells a host to
            // ask after any status but OK.
            "corvid_last_failure",
            "corvid_grounded_sources",
            "corvid_grounded_confidence",
            "corvid_grounded_release",
            "corvid_observation_cost_usd",
            "corvid_begin_direct_observation",
            "corvid_finish_direct_observation",
            "corvid_observation_latency_ms",
            "corvid_observation_tokens_in",
            "corvid_observation_tokens_out",
            "corvid_observation_exceeded_bound",
            "corvid_observation_release",
            "corvid_record_host_event",
            "corvid_register_approver",
            "corvid_register_approver_from_source",
            "corvid_clear_approver",
            "corvid_mark_preapproved_request",
            "corvid_approval_predicate_json",
            "corvid_evaluate_approval_predicate",
            // Host-registered tools (G0-tools): a host loading the cdylib
            // registers tool implementations through these, which the
            // codegen-emitted tool calls dispatch to.
            "corvid_register_tool",
            "corvid_clear_tools",
            // Portable tool-result allocation: callbacks must return
            // buffers from THIS library's allocator (reclaimed via
            // CString::from_raw); host malloc only matches on
            // linux-gnu.
            "corvid_alloc_result",
            // What the library declares (its models, `traces:` block,
            // tables, Python calls and what it was built for), which its
            // runtime looks up in the library it runs in before it starts.
            // MSVC exports only what is named, so without this a Windows
            // library started with none of them.
            crate::lowering::LIBRARY_DECLARE_SYMBOL,
        ]
        .into_iter()
        .map(str::to_string),
    );
    exports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_exports_what_its_runtime_looks_up_before_it_starts() {
        let source = "agent answer() -> Int:\n    return 1\n";
        let tokens = corvid_syntax::lex(source).expect("lex");
        let (file, errors) = corvid_syntax::parse_file(&tokens);
        assert!(errors.is_empty(), "{errors:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "{:?}", checked.errors);
        let ir = corvid_ir::lower(&file, &resolved, &checked);
        let exports = exported_symbols(&ir, false);
        assert!(
            exports.iter().any(|symbol| symbol == crate::lowering::LIBRARY_DECLARE_SYMBOL),
            "a library must export `{}`, or a Windows library starts without its declarations: {exports:?}",
            crate::lowering::LIBRARY_DECLARE_SYMBOL,
        );
    }
}

fn link_shared_library(
    object_path: &Path,
    output_path: &Path,
    extra_tool_libs: &[&Path],
    exported_symbols: Vec<String>,
) -> Result<(), CodegenError> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CodegenError::io(format!("create {}: {e}", parent.display())))?;
    }
    let compiler = crate::host_compiler::host_compiler()?;

    let runtime_staticlib_path = crate::runtime_staticlib::runtime_staticlib_path(&compiler)?;
    let link_standalone_runtime = extra_tool_libs.is_empty();
    let mut cmd = Command::new(compiler.path());
    for (k, v) in compiler.env() {
        cmd.env(k, v);
    }

    if compiler.is_like_msvc() {
        cmd.arg("/LD")
            .arg(object_path)
            .arg(format!("/Fe:{}", output_path.display()));
        if link_standalone_runtime {
            cmd.arg(&runtime_staticlib_path);
        }
        for lib in extra_tool_libs {
            cmd.arg(lib);
        }
        cmd.arg("/link")
            .arg(format!(
                "/IMPLIB:{}",
                output_path.with_extension("lib").display()
            ))
            // Make the PE deterministic so bundle rebuild verification
            // can compare committed and rebuilt shared libraries
            // byte-for-byte on MSVC hosts.
            .arg("/BREPRO")
            // `secur32.lib` is needed by the bundled `whoami` crate
            // (`GetUserNameExW` import). Mirror of the same fix in
            // `link.rs::link_binary` — Phase 35V-T1-H landed both
            // call sites together so the bilateral-verifier test
            // run that 35-H ships as evidence can actually link
            // its temporary cdylib on Windows.
            .arg("secur32.lib")
            .arg("bcrypt.lib")
            .arg("advapi32.lib")
            .arg("kernel32.lib")
            .arg("ntdll.lib")
            .arg("userenv.lib")
            .arg("ws2_32.lib")
            .arg("dbghelp.lib")
            .arg("legacy_stdio_definitions.lib");
        for symbol in exported_symbols {
            cmd.arg(format!("/EXPORT:{symbol}"));
        }
    } else {
        cmd.arg("-shared").arg(object_path);
        // Each symbol the library exports is required up front, as
        // `/EXPORT` does on MSVC, so the linker takes it from the runtime
        // archive even when nothing in the library calls it.
        // `corvid_register_approver_from_source` lives in
        // `corvid-native-runtime` beside the interpreter it installs, and
        // only this reference brings the two into a library; an
        // executable never makes it, so it never links the interpreter.
        let prefix = if cfg!(target_os = "macos") { "_" } else { "" };
        for symbol in &exported_symbols {
            cmd.arg(format!("-Wl,-u,{prefix}{symbol}"));
        }
        if link_standalone_runtime {
            cmd.arg(&runtime_staticlib_path);
        }
        // Tool staticlibs are linked positionally. The
        // `#[tool]` proc-macro's `inventory::submit!`
        // constructors get dead-stripped by GNU `ld` in this
        // mode, so the inventory-walked runtime tool registry
        // ends up empty at dlopen — agents that call a tool
        // then panic with `corvid tool <name> is not registered`.
        //
        // The previous formulation wrapped each lib in
        // `-Wl,--whole-archive` to force-include the inventory
        // entries. That worked for thin tool libs but broke the
        // test-time setup where `CORVID_RUNTIME_STATICLIB_OVERRIDE`
        // points the runtime override at a tools lib that
        // transitively bundles all of corvid-runtime — forcing
        // every object in that archive into the cdylib pulled
        // in static constructors that fired before
        // `corvid_runtime_init`, surfacing as silent
        // process-aborts on Linux (no panic message, empty
        // stderr).
        //
        // The architecturally correct integration is for the
        // host to register tools explicitly via the
        // `corvid_register_tool` C ABI after dlopen — see the
        // `examples/shared_library_catalog/host_c/host.c` change
        // that lands alongside this commit for the pattern.
        // The `#[tool]` macro still emits `__corvid_tool_<name>`
        // wrappers that the host dlsym's, so the host's
        // registration call points at the cdylib's own
        // implementation of the tool.
        for lib in extra_tool_libs {
            cmd.arg(lib);
        }
        cmd.arg("-lpthread").arg("-ldl").arg("-lm");
        cmd.args(crate::host_compiler::cxx_runtime_libs());
        if cfg!(target_os = "macos") {
            for framework in crate::host_compiler::macos_frameworks() {
                cmd.arg("-framework").arg(framework);
            }
        } else if cfg!(target_os = "linux") {
            cmd.arg("-lutil");
        }
        cmd.arg("-o").arg(output_path);
    }

    let output = cmd
        .output()
        .map_err(|e| crate::host_compiler::spawn_error("linker", compiler.path(), e))?;
    if !output.status.success() {
        return Err(CodegenError::link(format!(
            "shared-library linker exited {}: {}{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout),
        )));
    }
    Ok(())
}

fn link_static_archive(object_path: &Path, output_path: &Path) -> Result<(), CodegenError> {
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CodegenError::io(format!("create {}: {e}", parent.display())))?;
    }
    if cfg!(windows) {
        let compiler = crate::host_compiler::host_compiler()?;
        let lib_exe = compiler.path().with_file_name("lib.exe");
        let output = Command::new(&lib_exe)
            .arg(format!("/OUT:{}", output_path.display()))
            .arg(object_path)
            .output()
            .map_err(|e| crate::host_compiler::spawn_error("static librarian", &lib_exe, e))?;
        if !output.status.success() {
            return Err(CodegenError::link(format!(
                "static librarian exited {}: {}{}",
                output.status,
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&output.stdout),
            )));
        }
        Ok(())
    } else {
        let output = Command::new("ar")
            .arg("crus")
            .arg(output_path)
            .arg(object_path)
            .output()
            .map_err(|e| {
                crate::host_compiler::spawn_error("static librarian", Path::new("ar"), e)
            })?;
        if !output.status.success() {
            return Err(CodegenError::link(format!(
                "ar exited {}: {}{}",
                output.status,
                String::from_utf8_lossy(&output.stderr),
                String::from_utf8_lossy(&output.stdout),
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::exported_symbols;
    use corvid_ir::IrFile;

    fn checked(source: &str) -> IrFile {
        let tokens = corvid_syntax::lex(source).expect("lex");
        let (file, errors) = corvid_syntax::parse_file(&tokens);
        assert!(errors.is_empty(), "{errors:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "{:?}", checked.errors);
        corvid_ir::lower(&file, &resolved, &checked)
    }

    /// The names the text calls as functions: `corvid_` or the agent's own
    /// name, followed by `(`.
    fn functions_declared(header: &str) -> Vec<String> {
        let mut names = Vec::new();
        for (at, _) in header.match_indices('(') {
            let name: String = header[..at].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<Vec<_>>().into_iter().rev().collect();
            if name.starts_with("corvid_") && !names.contains(&name) {
                names.push(name);
            }
        }
        names
    }

    /// A host is given the header and the library: a function the header
    /// declares and the library does not export cannot be called. Linux
    /// and macOS export every function of a library, so the fault shows
    /// only on Windows, where a library exports what its link names:
    /// `corvid_last_failure` was declared and not named, and a host that
    /// asked for it there was told the procedure could not be found.
    #[test]
    fn a_library_exports_every_function_its_header_declares() {
        let ir = checked("pub extern \"c\"\nagent classify(text: String) -> String:\n    return text\n");
        let header = corvid_c_header::emit_header(&ir, &corvid_c_header::HeaderOptions { library_name: "classify".into() });
        let declared = functions_declared(&header);
        assert!(declared.contains(&"corvid_call_agent".to_string()) && declared.contains(&"corvid_last_failure".to_string()), "{declared:?}");
        let exported = exported_symbols(&ir, false);
        let missing: Vec<&String> = declared.iter().filter(|name| !exported.contains(name)).collect();
        assert!(missing.is_empty(), "declared in the header and not exported: {missing:?}");
    }
}
