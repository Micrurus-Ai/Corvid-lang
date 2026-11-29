//! `tools.py` autoloader — slice 33Q1b.
//!
//! Companion to slice 33Q1a's `corvid serve --with-tools-cdylib`. When
//! a Corvid project ships a `tools.py` file next to the source (the
//! shape `corvid new` scaffolds), this module locates it, embeds the
//! `corvid_python` plugin (loaded on demand), walks the registered
//! `@tool("<name>")` implementations in
//! `corvid_runtime.registry._TOOL_IMPLS`, and returns a
//! [`crate::ToolRegistry`] whose handlers bridge each Corvid-side
//! tool call back into the user's Python coroutine via
//! `asyncio.run(coro)`.
//!
//! Compiled with `feature = "python"`. The runtime links no Python: the
//! plugin and Python load only when a project has a `tools.py`.
//!
//! Why `runtime/python/corvid_runtime/registry.py`'s `_TOOL_IMPLS` is
//! the right introspection target: when a user writes
//! `from corvid_runtime import tool` and decorates their async
//! function with `@tool("send_message")`, the decorator stores the
//! function in that module-level dict (`tool` in
//! `runtime/python/corvid_runtime/registry.py`). Importing
//! `tools.py` runs its top-level code and populates the dict; we
//! then iterate the dict to materialize Rust `ToolHandler`s.
//!
//! Why precedence is "cdylib wins": `corvid serve --with-tools-cdylib
//! <path>` is an explicit operator flag; `tools.py` autoload is
//! implicit (just file presence). Explicit beats implicit, so
//! `cmd_serve` registers the Python handlers FIRST and the cdylib
//! handlers SECOND, letting cdylib registrations overwrite tools.py
//! entries with the same name.

#![cfg(feature = "python")]

use std::path::Path;




use serde_json::{json, Value};

use crate::errors::RuntimeError;
use crate::tools::ToolRegistry;

/// Search results from [`find_tools_py`]: either the discovered
/// `tools.py` path or the not-found shape ("project has no
/// `tools.py`; autoloader is a no-op").
#[derive(Debug, Clone)]
pub enum ToolsPyDiscovery {
    Found {
        tools_py_path: std::path::PathBuf,
        project_root: std::path::PathBuf,
    },
    NotFound,
}

/// Locate `tools.py` for a given Corvid source file. The convention
/// `corvid new` scaffolds is `<project_root>/tools.py` alongside
/// `<project_root>/src/main.cor`. We walk up from the source file
/// looking for `tools.py`:
///
/// 1. Source's own directory (e.g. someone keeps `tools.py` next to a
///    single-file experiment).
/// 2. Source's parent directory's parent (project root when source is
///    under `src/`).
///
/// The walk stops at the first hit OR after one level up. We don't
/// walk all the way to the filesystem root because that risks picking
/// up a `tools.py` belonging to a different project sitting higher in
/// the tree.
pub fn find_tools_py(source_path: &Path) -> ToolsPyDiscovery {
    // Candidate 1: same directory as the source file.
    if let Some(parent) = source_path.parent() {
        let candidate = parent.join("tools.py");
        if candidate.is_file() {
            return ToolsPyDiscovery::Found {
                tools_py_path: candidate,
                project_root: parent.to_path_buf(),
            };
        }
        // Candidate 2: one directory up (the `corvid new` shape:
        // tools.py lives next to src/main.cor's PARENT, i.e. the
        // project root).
        if let Some(grandparent) = parent.parent() {
            let candidate = grandparent.join("tools.py");
            if candidate.is_file() {
                return ToolsPyDiscovery::Found {
                    tools_py_path: candidate,
                    project_root: grandparent.to_path_buf(),
                };
            }
        }
    }
    ToolsPyDiscovery::NotFound
}

/// Locate the bundled `corvid_runtime` Python package so the
/// autoloader doesn't require operators to set PYTHONPATH manually.
/// Returns the directory that should be prepended to `sys.path` (the
/// PARENT of the `corvid_runtime/` directory, so `import corvid_runtime`
/// resolves it).
///
/// Search order:
///
/// 1. **Install layout** — `<binary_parent>/../runtime-py/`. This is
///    where `release.yml` stages the package alongside the binary in
///    the release tarball (slice 33Q6's release-side change). The
///    install script extracts the tarball under `/opt/corvid/`, so a
///    binary at `/opt/corvid/bin/corvid` resolves to
///    `/opt/corvid/runtime-py/` here.
/// 2. **Dev layout** — `<exe_dir>/../../runtime/python/` (the
///    workspace's `runtime/python/` relative to `target/<profile>/`).
///    Matches `cargo run -p corvid-cli` from a source clone.
///
/// Returns `None` when neither path resolves — the autoloader then
/// falls back to whatever's on the operator's PYTHONPATH (the pre-33Q6
/// behaviour). That fallback is what dev environments with
/// system-wide `corvid_runtime` would use.
fn find_bundled_corvid_runtime() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let exe_dir = exe.parent()?;

    // Install layout: <binary_parent>/../runtime-py/
    // (binary at /opt/corvid/bin/corvid -> /opt/corvid/runtime-py/)
    if let Some(parent) = exe_dir.parent() {
        let candidate = parent.join("runtime-py");
        if candidate.join("corvid_runtime").is_dir() {
            return Some(candidate);
        }
    }

    // Dev layout: target/<profile>/../../runtime/python/
    // (target/debug/corvid -> ../../runtime/python -> runtime/python)
    if let Some(workspace_root) = exe_dir.parent().and_then(|p| p.parent()) {
        let candidate = workspace_root.join("runtime").join("python");
        if candidate.join("corvid_runtime").is_dir() {
            return Some(candidate);
        }
    }

    // Cargo can place debug binaries outside the checkout via CARGO_TARGET_DIR.
    #[cfg(debug_assertions)]
    if let Some(root) = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2) {
        let candidate = root.join("runtime/python");
        if candidate.join("corvid_runtime").is_dir() {
            return Some(candidate);
        }
    }

    None
}

/// Import the project's `tools.py` through the `corvid_python` plugin
/// (which runs its `@tool("...")` decorators), and return a
/// [`ToolRegistry`] whose handlers dispatch each call back to the plugin.
///
/// The plugin is loaded only here, when a `tools.py` exists, so a project
/// without one never needs Python. Failures surface as
/// [`RuntimeError::PythonFailed`] with Python's traceback ("tools.py raised
/// at import", "`corvid_runtime` package not importable"), or as
/// [`RuntimeError::PythonUnavailable`] naming what to install.
pub fn install_python_tools(source_path: &Path) -> Result<ToolRegistry, RuntimeError> {
    let ToolsPyDiscovery::Found { tools_py_path: _, project_root } = find_tools_py(source_path) else {
        return Ok(ToolRegistry::default());
    };
    // Slice 33Q6: the bundled `corvid_runtime` package comes first on
    // `sys.path`, so `from corvid_runtime import tool` works with no
    // PYTHONPATH (install layout `<bin>/../runtime-py/`, or the source
    // tree's `runtime/python/` in development).
    let runtime_py = find_bundled_corvid_runtime().and_then(|dir| dir.to_str().map(str::to_string));
    let request = json!({
        "op": "load_tools",
        "project_root": project_root.to_string_lossy(),
        "runtime_py": runtime_py,
    });
    let names = crate::python_plugin::request(&request)?.map_err(|error| RuntimeError::PythonFailed {
        module: error.module,
        function: error.function,
        traceback: error.traceback,
    })?;
    let mut registry = ToolRegistry::default();
    for name in names.as_array().into_iter().flatten().filter_map(Value::as_str) {
        register_python_tool(&mut registry, name.to_string());
    }
    Ok(registry)
}

/// Register a handler for the Python tool `name` that dispatches each call
/// to the plugin on a blocking thread, so the runtime's other tasks keep
/// running while Python executes.
fn register_python_tool(registry: &mut ToolRegistry, name: String) {
    let captured_name = name.clone();
    registry.register(name, move |args: Vec<Value>| {
        let tool = captured_name.clone();
        async move {
            let request = json!({"op": "invoke_tool", "name": tool, "args": args});
            let dispatch_tool = tool.clone();
            tokio::task::spawn_blocking(move || {
                crate::python_plugin::request(&request)?.map_err(|error| RuntimeError::ToolFailed {
                    tool: dispatch_tool,
                    message: error.traceback,
                })
            })
            .await
            .map_err(|join_err| RuntimeError::ToolFailed {
                tool: tool.clone(),
                message: format!("python tool join error: {join_err}"),
            })?
        }
    });
}
