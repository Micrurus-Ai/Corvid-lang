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
//! - `impact_of_change()`: what the working tree's changes do against the
//!   last commit, from `corvid_driver::change_impact` with git supplying
//!   the last commit's files;
//! - `effects_of(name)`: an agent's or action's effects, approvals,
//!   dangerous calls and worst-case cost, from the graph `corvid graph`
//!   draws (`corvid_driver::agent_graph`), whose numbers are `@budget`'s;
//! - `actions()`: every action, from the Application Contract.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{json, Value};

use crate::mcp_protocol;

/// The project the server answers about: its entry source, and the
/// folder its own files are in.
struct Project {
    entry: PathBuf,
    root: PathBuf,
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
        let root = if path.is_dir() { path.to_path_buf() } else { entry.parent().map(Path::to_path_buf).unwrap_or_default() };
        Ok(Self { entry, root })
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
            "name": "impact_of_change",
            "description": "What the working tree's uncommitted changes do to the application, against the last commit: each declaration changed, added or removed, every use of each in every tier (calls, forms, buttons, routes, assistant exposure, tests), and each action change a client of the published contract would see, breaking ones first. Answers even when the change stops the program compiling.",
            "inputSchema": no_input,
        },
        {
            "name": "effects_of",
            "description": "What an agent or action can do and cost: every effect a step under it declares, each approval it asks for and the dangerous tool it guards, each dangerous call, its worst-case cost by dimension (the numbers @budget checks; null when a loop has no bound) and its declared @budget. For an action, also its route, permission and assistant offer.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "description": "The agent's or action's name, such as refund_bot." } },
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

/// The last commit of the git repository the project is in.
struct LastCommit {
    top: PathBuf,
}

impl LastCommit {
    fn of(project: &Project) -> Result<Self, String> {
        let folder = project.root.canonicalize().map_err(|e| format!("`{}`: {e}", project.root.display()))?;
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&folder).args(args).output();
        let top = git(&["rev-parse", "--show-toplevel"])
            .ok()
            .filter(|out| out.status.success())
            .map(|out| PathBuf::from(String::from_utf8_lossy(&out.stdout).trim()))
            .ok_or_else(|| format!("`impact_of_change` compares with the last commit, and `{}` is not in a git repository", folder.display()))?;
        if !git(&["rev-parse", "--verify", "--quiet", "HEAD"]).is_ok_and(|out| out.status.success()) {
            return Err("`impact_of_change` compares with the last commit, and the repository has no commit yet".into());
        }
        let top = top.canonicalize().unwrap_or(top);
        Ok(Self { top })
    }

    fn git(&self, args: &[&str]) -> Option<String> {
        let out = std::process::Command::new("git").arg("-C").arg(&self.top).args(args).output().ok()?;
        out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// `path` relative to the repository, with `/` separators, as git
    /// names it. A file that no longer exists is found through its folder.
    fn relative(&self, path: &Path) -> Option<String> {
        let absolute = if path.is_absolute() { path.to_path_buf() } else { std::env::current_dir().ok()?.join(path) };
        let canonical = absolute.canonicalize().ok().or_else(|| {
            let folder = absolute.parent()?.canonicalize().ok()?;
            Some(folder.join(absolute.file_name()?))
        })?;
        let relative = canonical.strip_prefix(&self.top).ok()?;
        Some(relative.to_string_lossy().replace('\\', "/"))
    }

    /// The file's text in the last commit, or `None` when it is not there.
    fn read(&self, path: &Path) -> Option<String> {
        self.git(&["show", &format!("HEAD:{}", self.relative(path)?)])
    }

    /// The `.cor` files under `folder` that differ from the last commit,
    /// changed or new.
    fn changed_files(&self, folder: &Path) -> Vec<PathBuf> {
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
        let changed = self.git(&["diff", "--name-only", "HEAD", "--", "*.cor"]).unwrap_or_default();
        let added = self.git(&["ls-files", "--others", "--exclude-standard", "--", "*.cor"]).unwrap_or_default();
        changed
            .lines()
            .chain(added.lines())
            .map(|line| self.top.join(line.trim()))
            .filter(|path| path.starts_with(&folder))
            .collect()
    }
}

fn impact_of_change(project: &Project) -> Value {
    let commit = match LastCommit::of(project) {
        Ok(commit) => commit,
        Err(problem) => return tool_result(json!({ "error": problem }), true),
    };
    let files = commit.changed_files(&project.root);
    match corvid_driver::change_impact::impact_of_change(&project.entry, &files, &|path| commit.read(path)) {
        Ok(impact) => tool_result(json!({ "against": "the last commit", "impact": impact }), false),
        Err(problem) => tool_result(json!({ "error": problem }), true),
    }
}

/// Each approval and each dangerous call under `steps`, through every
/// branch, loop and called agent.
fn approvals_and_dangerous_calls(steps: &[corvid_driver::agent_graph::GraphStep], approvals: &mut Vec<Value>, dangerous: &mut Vec<Value>) {
    use corvid_driver::agent_graph::StepKind;
    for step in steps {
        match step.kind {
            StepKind::Approval => approvals.push(json!({
                "label": step.name,
                "guards": step.guards,
                "dangerous": step.dangerous,
                "location": step.location,
            })),
            StepKind::Tool | StepKind::ConnectorOperation if step.dangerous == Some(true) => dangerous.push(json!({
                "kind": step.kind.word(),
                "name": step.name,
                "location": step.location,
            })),
            _ => {}
        }
        approvals_and_dangerous_calls(&step.steps, approvals, dangerous);
        for path in &step.paths {
            approvals_and_dangerous_calls(path, approvals, dangerous);
        }
    }
}

fn effects_of(project: &Project, arguments: &Value) -> Value {
    use corvid_driver::agent_graph::{agent_graph, AgentGraphError, GraphDocument};
    let source = match project.source() {
        Ok(source) => source,
        Err(problem) => return tool_result(json!({ "error": problem }), true),
    };
    let name = arguments["name"].as_str().unwrap_or_default().trim();
    let config = corvid_driver::load_corvid_config_for(&project.entry);
    let graph = match agent_graph(&source, &project.entry, config.as_ref(), Some(name)) {
        Ok(graph) => graph,
        Err(AgentGraphError::NoSuchAgent(name)) => {
            return tool_result(json!({ "error": format!("`{name}` is not an agent or action of the program") }), true)
        }
        Err(AgentGraphError::Diagnostics(diagnostics)) => {
            return tool_result(
                json!({ "error": format!("the project does not compile ({} diagnostic(s)); call `check` to see them", diagnostics.len()) }),
                true,
            )
        }
    };
    let file = project.entry.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let document = GraphDocument::new(&graph, &file, &source);
    let Some(entry) = document.entries.iter().find(|entry| entry.name == name) else {
        return tool_result(json!({ "error": format!("`{name}` is not an agent or action of the program") }), true);
    };
    let mut approvals = Vec::new();
    let mut dangerous = Vec::new();
    approvals_and_dangerous_calls(&entry.steps, &mut approvals, &mut dangerous);
    tool_result(
        json!({
            "name": entry.name,
            "kind": entry.kind.word(),
            "location": entry.location,
            "effects": entry.effects,
            "approvals": approvals,
            "dangerous_calls": dangerous,
            "worst_case": entry.worst_case,
            "unbounded": entry.worst_case.is_none(),
            "budget": declared_budget(&source, name),
            "action": entry.action,
        }),
        false,
    )
}

/// The `@budget(...)` written above the declaration `name`, as written.
fn declared_budget(source: &str, name: &str) -> Option<String> {
    let tokens = corvid_syntax::lex(source).ok()?;
    let (file, _) = corvid_syntax::parse_file(&tokens);
    let texts = corvid_driver::declaration_text::declaration_texts(source, &file);
    let index = file.decls.iter().position(|decl| corvid_resolve::decl_name(decl) == Some(name))?;
    texts[index].lines().map(str::trim).find(|line| line.starts_with("@budget")).map(str::to_string)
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
                "impact_of_change" => mcp_protocol::result(id, impact_of_change(project)),
                "effects_of" => mcp_protocol::result(id, effects_of(project, arguments)),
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
