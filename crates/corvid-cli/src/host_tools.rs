//! A program's host tools, the tools the program declares and a host
//! implements: a project's `tools.py` and a Rust tools library loaded at
//! start. `corvid serve`, `corvid jobs run` and `corvid schedule run` load
//! them through [`host_tools`], so a tool works the same under each (worker
//! tools WT-1).

use std::ffi::CString;
use std::path::Path;

use anyhow::{Context, Result};
use corvid_ir::IrFile;
use corvid_runtime::catalog_c_api::{corvid_register_tool, CorvidToolFn};
use corvid_driver::ToolRegistry;
use libloading::{Library, Symbol};

/// Load the host's tools cdylib and register one interpreter
/// `ToolHandler` per declared tool that bridges through the runtime's
/// C-ABI tool registry — the unblocker for slice 33Q1a's
/// "Surface 3 (approval-gated dangerous tool) is undemonstrable over
/// HTTP" gap surfaced by the anonymous-2026-06-04 round-2 trial.
///
/// **Two layers of registration** because the runtime keeps two distinct
/// tool registries:
///
/// 1. **C-ABI registry** (`crates/corvid-runtime/src/catalog_c_api/tool_bridge.rs`).
///    A global static keyed by name → fn pointer. Populated via
///    `corvid_register_tool`. This is the registry every cdylib build
///    targets when it self-registers, and what `corvid_invoke_tool`
///    (the native-codegen tool-dispatch path) reads.
/// 2. **Rust `ToolRegistry`** (`crates/corvid-runtime/src/tools.rs`).
///    A `HashMap<String, ToolHandler>` on each `Runtime` instance, used
///    by the *interpreter* tier (which `corvid serve` runs). We populate
///    each app-declared tool with a Rust handler that internally calls
///    `dispatch_host_tool` — the public Rust-callable shim over the
///    C registry's dispatch core.
///
/// **Cdylib lifetime.** The loaded `Library` handle is leaked
/// (`Box::leak`) so the cdylib stays mapped for the rest of the
/// process. Unloading mid-serve would invalidate the fn pointers we
/// just registered into the C registry, and the next tool invocation
/// would crash inside `corvid_invoke_tool` with no Rust-side recovery
/// path. The leak is one-time at startup and bounded by the cdylib's
/// own footprint; the trade-off favours operator safety over the
/// memory we don't reclaim on shutdown (which `corvid serve` doesn't
/// gracefully execute today anyway — Ctrl-C tears the process down
/// before any handle cleanup would run).
///
/// **Missing symbols are not fatal.** An app may declare tools that
/// the cdylib doesn't implement (e.g. some are host-supplied
/// elsewhere, or the cdylib is a subset). Missing tools log a startup
/// warning and stay unregistered; the interpreter's existing
/// `UnknownTool` error surfaces the gap at call time, which is the
/// honest behaviour. If the operator wants startup-fail-fast
/// semantics, the right future surface is `--require-tools-cdylib`
/// (filed under 33Q1's slice notes; not in this commit).
fn register_cdylib_tool_handlers(ir: &IrFile, cdylib_path: &Path, command: &str) -> Result<ToolRegistry> {
    if !cdylib_path.exists() {
        anyhow::bail!(
            "--with-tools-cdylib `{}` does not exist — build your tools crate first \
             (`cargo build -p <tools-crate> --release` with `crate-type = [\"cdylib\"]` \
             in its Cargo.toml)",
            cdylib_path.display()
        );
    }

    // SAFETY: dlopen / LoadLibrary on a path supplied by the operator.
    // `libloading::Library::new` is documented unsafe because loading a
    // shared library executes its static constructors in the host
    // process. The operator running `corvid serve --with-tools-cdylib`
    // explicitly chose to trust that file; that is the trust boundary.
    let library = unsafe { Library::new(cdylib_path) }
        .with_context(|| format!("dlopen `{}`", cdylib_path.display()))?;

    let mut registry = ToolRegistry::default();
    let mut registered_tools: Vec<String> = Vec::new();
    let mut missing_tools: Vec<String> = Vec::new();

    for tool in &ir.tools {
        let symbol_name = corvid_runtime::catalog_c_api::tool_entry_symbol(&tool.name);
        // SAFETY: dlsym for a symbol name string. The signature
        // `CorvidToolFn` is the ABI the `#[tool]` proc-macro emits — see
        // `crates/corvid-runtime/src/catalog_c_api/tool_bridge.rs::CorvidToolFn`.
        let fn_ptr: Result<Symbol<CorvidToolFn>, libloading::Error> =
            unsafe { library.get(symbol_name.as_bytes()) };

        let Ok(symbol) = fn_ptr else {
            missing_tools.push(tool.name.clone());
            continue;
        };

        // Copy the raw fn pointer OUT of the `Symbol<'_>` lifetime
        // wrapper. The `Symbol` borrow's lifetime is tied to the
        // `Library`, but we're about to leak the library anyway, so
        // promoting to a raw `CorvidToolFn` is the cleanest fit for
        // the C-ABI `corvid_register_tool` signature.
        let raw_fn: CorvidToolFn = *symbol;

        // Register in the C-ABI registry. `corvid_register_tool` is the
        // CLI's statically-linked corvid-runtime entry; calling it
        // updates the CLI process's global tool registry that
        // `dispatch_host_tool` reads. The cdylib's own copy of the
        // registry (it also statically links corvid-runtime) is a
        // separate static and stays empty here — that's expected.
        let name_c = CString::new(tool.name.clone()).with_context(|| {
            format!(
                "tool name `{}` contains an interior NUL byte (cannot pass to C ABI)",
                tool.name
            )
        })?;
        unsafe {
            corvid_register_tool(name_c.as_ptr(), Some(raw_fn), std::ptr::null_mut());
        }

        // Register a Rust handler in the returned `ToolRegistry` that
        // bridges through `dispatch_host_tool` back into the C
        // registry we just populated. The interpreter calls
        // `runtime.tools.call(name, args)` for every tool invocation;
        // without this Rust handler the interpreter would still
        // return `UnknownTool` even though the C registry has the
        // fn pointer. Returning a `ToolRegistry` rather than mutating
        // a `RuntimeBuilder` lets `cmd_serve` clone the same
        // registry into both the main runtime and the `/approve`
        // bypass runtime so the re-executed agent sees the same
        // handler set as the original request.
        let tool_name_owned = tool.name.clone();
        registry.register(tool_name_owned.clone(), move |args| {
            let tool_name = tool_name_owned.clone();
            // The runtime's one reading of a host tool's answer and its
            // failures, the one compiled and interpreted calls use.
            async move { corvid_runtime::catalog_c_api::call_registered_host_tool(&tool_name, &args) }
        });

        registered_tools.push(tool.name.clone());
    }

    // Leak the library so it stays mapped for the process lifetime.
    // See doc comment above for rationale.
    Box::leak(Box::new(library));

    eprintln!(
        "{command}: linked {}/{} tool(s) from `{}`",
        registered_tools.len(),
        ir.tools.len(),
        cdylib_path.display()
    );
    if !registered_tools.is_empty() {
        registered_tools.sort();
        eprintln!("  registered: {}", registered_tools.join(", "));
    }
    if !missing_tools.is_empty() {
        missing_tools.sort();
        eprintln!(
            "  declared in app but missing from cdylib: {} (a call to one fails, naming the tool)",
            missing_tools.join(", ")
        );
    }

    Ok(registry)
}

/// The host tools of the program at `file`, for `command`: its `tools.py`
/// autoloaded, then the Rust tools library `--with-tools-cdylib` names.
/// The library's tools take precedence over same-named Python ones: the
/// explicit flag wins over the implicit file.
pub(crate) fn host_tools(file: &Path, ir: &IrFile, cdylib: Option<&Path>, command: &str) -> Result<ToolRegistry> {
    let mut tools = corvid_runtime::python_tools::install_python_tools(file).context("autoload tools.py")?;
    if let Some(cdylib) = cdylib {
        tools.extend(register_cdylib_tool_handlers(ir, cdylib, command)?);
    }
    Ok(tools)
}

/// [`host_tools`] for a job worker, with every declared tool that nothing
/// implements failing loudly when called: by name, with the flag that
/// supplies it. A job runs unattended, so its failure must say what to do.
/// The tools the runtime implements are dispatched before the registry is
/// read, so a stand-in here never hides one; a connector operation is left
/// to the runtime's own message.
pub(crate) fn worker_tools(file: &Path, ir: &IrFile, cdylib: Option<&Path>, command: &str) -> Result<ToolRegistry> {
    let mut tools = host_tools(file, ir, cdylib, command)?;
    let connector_operations: std::collections::HashSet<_> =
        ir.connectors.iter().flat_map(|connector| connector.operations.iter().map(|op| op.tool_id)).collect();
    for tool in &ir.tools {
        if tool.python.is_some() || connector_operations.contains(&tool.id) || tools.has(&tool.name) {
            continue;
        }
        let message = format!(
            "no handler registered for tool `{0}`: start `{command}` with `--with-tools-cdylib <library>` whose `__corvid_tool_{0}` implements it, or implement it in `tools.py` beside the program",
            tool.name
        );
        tools.register(tool.name.clone(), move |_args| {
            let message = message.clone();
            async move { Err(corvid_runtime::RuntimeError::Other(message)) }
        });
    }
    Ok(tools)
}
