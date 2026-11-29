//! `corvid mcp serve`: the compiler as a Model Context Protocol server, so
//! a coding assistant asks the compiler about a project instead of
//! guessing from text (compiler questions for coding AIs, CQ-1).
//!
//! It speaks MCP over stdio, one JSON-RPC message per line. It is
//! read-only: it compiles and reports, and never writes a file, runs a
//! program or calls a model. Each tool reads the code path the build
//! already uses:
//!
//! - `check()`: the project's diagnostics, from the same compile
//!   `corvid check` runs;
//! - `explain(code)`: an error code's meaning, from the diagnostic kinds
//!   the error reference is generated from;
//! - `callers_of(name)`: every use of a declaration, in every tier and
//!   module, from the resolver's bindings (`corvid_driver::callers`);
//! - `actions()`: every action, from the Application Contract.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::mcp_protocol;

/// The project the server answers about: its entry source.
struct Project {
    entry: PathBuf,
}

impl Project {
    /// `path` is a project directory (its entry is `src/main.cor`) or a
    /// `.cor` file.
    fn at(path: &Path) -> Result<Self> {
        let entry = if path.is_dir() { path.join("src").join("main.cor") } else { path.to_path_buf() };
        if !entry.is_file() {
            anyhow::bail!(
                "`corvid mcp serve` answers about a Corvid project, and `{}` does not exist. Run it in a \
                 project directory, or pass the project or a `.cor` file",
                entry.display()
            );
        }
        Ok(Self { entry })
    }

    fn source(&self) -> Result<String, String> {
        std::fs::read_to_string(&self.entry).map_err(|e| format!("read `{}`: {e}", self.entry.display()))
    }
}

fn tool_descriptions() -> Value {
    let no_input = json!({ "type": "object", "properties": {}, "additionalProperties": false });
    json!([
        {
            "name": "check",
            "description": "The project's compiler diagnostics: each with its code, message, the compiler's hint, file, line and column. An empty list means the project compiles.",
            "inputSchema": no_input,
        },
        {
            "name": "explain",
            "description": "What a Corvid error or warning code means (for example E0208), from the compiler's own reference.",
            "inputSchema": {
                "type": "object",
                "properties": { "code": { "type": "string", "description": "A diagnostic code such as E0208 or W0280." } },
                "required": ["code"],
                "additionalProperties": false,
            },
        },
        {
            "name": "callers_of",
            "description": "Every use of an action, agent, prompt, tool or function, in every tier and module: each call, form (form_for), button (button_for), route handler or other reference, and an action's assistant exposure, with the declaration that holds it, file, line and column.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "description": "The declaration's name, such as move_card." } },
                "required": ["name"],
                "additionalProperties": false,
            },
        },
        {
            "name": "actions",
            "description": "Every action the program declares, with its inputs, result, permission and whether assistants are offered it, from the Application Contract.",
            "inputSchema": no_input,
        },
    ])
}

/// A tool result: the answer as structured content and as JSON text.
fn tool_result(answer: Value, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&answer).unwrap_or_default() }],
        "structuredContent": answer,
        "isError": is_error,
    })
}

/// 1-based line and column (in characters) of a byte offset.
fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let before = &source[..offset.min(source.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

fn check(project: &Project) -> Value {
    let source = match project.source() {
        Ok(source) => source,
        Err(problem) => return tool_result(json!({ "error": problem }), true),
    };
    let config = corvid_driver::load_corvid_config_for(&project.entry);
    let diagnostics = match corvid_driver::compile_to_ir_with_config_at_path(&source, &project.entry, config.as_ref()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    };
    let listed: Vec<Value> = diagnostics
        .iter()
        .map(|diagnostic| {
            let (file, text) = match &diagnostic.origin {
                Some((path, text)) => (path.display().to_string(), text.as_str()),
                None => (project.entry.display().to_string(), source.as_str()),
            };
            let (line, column) = line_column(text, diagnostic.span.start);
            json!({
                "code": diagnostic.code,
                "severity": if diagnostic.code.starts_with('W') { "warning" } else { "error" },
                "message": diagnostic.message,
                "hint": diagnostic.hint,
                "file": file,
                "line": line,
                "column": column,
            })
        })
        .collect();
    tool_result(json!({ "compiles": listed.iter().all(|d| d["severity"] != "error"), "diagnostics": listed }), false)
}

fn explain(arguments: &Value) -> Value {
    let code = arguments["code"].as_str().unwrap_or_default().trim().to_ascii_uppercase();
    match corvid_driver::error_reference::explain(&code) {
        Some((kind, meaning)) => tool_result(json!({ "code": code, "kind": kind, "meaning": meaning }), false),
        None => tool_result(json!({ "error": format!("`{code}` is not a Corvid diagnostic code") }), true),
    }
}

fn callers_of(project: &Project, arguments: &Value) -> Value {
    let source = match project.source() {
        Ok(source) => source,
        Err(problem) => return tool_result(json!({ "error": problem }), true),
    };
    let name = arguments["name"].as_str().unwrap_or_default().trim();
    match corvid_driver::callers::callers_of(&source, &project.entry, name) {
        Ok(callers) => tool_result(json!({ "name": name, "callers": callers }), false),
        Err(problem) => tool_result(json!({ "error": problem }), true),
    }
}

fn actions(project: &Project) -> Value {
    let source = match project.source() {
        Ok(source) => source,
        Err(problem) => return tool_result(json!({ "error": problem }), true),
    };
    let config = corvid_driver::load_corvid_config_for(&project.entry);
    let path = project.entry.display().to_string();
    match corvid_driver::compile_to_application_contract_with_config(&source, &path, "", config.as_ref()) {
        Ok(contract) => tool_result(json!({ "actions": contract.actions }), false),
        Err(diagnostics) => tool_result(
            json!({ "error": format!("the project does not compile ({} diagnostic(s)); call `check` to see them", diagnostics.len()) }),
            true,
        ),
    }
}

/// One JSON-RPC request's reply, or `None` for a notification.
fn handle(project: &Project, request: &Value) -> Option<Value> {
    let id = request.get("id").cloned()?;
    let method = request["method"].as_str().unwrap_or_default();
    Some(match method {
        "initialize" => mcp_protocol::result(id, mcp_protocol::initialize_result(request)),
        "ping" => mcp_protocol::result(id, json!({})),
        "tools/list" => mcp_protocol::result(id, json!({ "tools": tool_descriptions() })),
        "tools/call" => {
            let arguments = &request["params"]["arguments"];
            match request["params"]["name"].as_str().unwrap_or_default() {
                "check" => mcp_protocol::result(id, check(project)),
                "explain" => mcp_protocol::result(id, explain(arguments)),
                "callers_of" => mcp_protocol::result(id, callers_of(project, arguments)),
                "actions" => mcp_protocol::result(id, actions(project)),
                other => mcp_protocol::error(id, -32602, &format!("unknown tool `{other}`")),
            }
        }
        other => mcp_protocol::error(id, -32601, &format!("method `{other}` not found")),
    })
}

pub(crate) fn cmd_mcp_serve(path: &Path) -> Result<u8> {
    let project = Project::at(path)?;
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.context("read an MCP message")?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(request) => handle(&project, &request),
            Err(problem) => Some(mcp_protocol::error(Value::Null, -32700, &format!("parse error: {problem}"))),
        };
        if let Some(reply) = reply {
            writeln!(stdout, "{reply}")?;
            stdout.flush()?;
        }
    }
    Ok(0)
}
