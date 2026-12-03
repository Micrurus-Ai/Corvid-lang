//! Interactive Corvid REPL.

mod carried_function;
mod file_watch;
mod replay;
mod session_source;
mod source_import;
mod step_hook;
mod trace_import;
mod turn_diagnostics;

use std::collections::HashSet;
use std::io::IsTerminal;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};

use corvid_ast::Decl;
use corvid_driver::{CompiledProgram, Diagnostic};
use corvid_ir::{IrBlock, IrFile, IrStmt};
use corvid_resolve::{ReplResolveSession, ResolvedTurn};
use corvid_runtime::Runtime;
use corvid_syntax::{lex, parse_repl_input, ReplItem};
use corvid_types::{Checked, Type};
use corvid_vm::{
    render_value, run_agent_stepping, Env, ExecutionTrace, InterpError, InterpErrorKind,
    RecordingHook, ReplayForkHook, StepAction, StepEvent, StepHook, StepMode, Value,
};
use replay::ReplaySession;
use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;

const PROMPT: &str = ">>> ";
const CONT_PROMPT: &str = "... ";
const REPL_AGENT_NAME: &str = session_source::TURN_AGENT_NAME;
const HISTORY_FILE: &str = "history";

#[derive(Clone)]
struct StoredLocal {
    name: String,
    ty: Type,
    /// `ty` as source, for the next turn agent's parameter.
    ty_source: String,
    value: Value,
    /// A function that calls a declaration, carried as its source instead
    /// of as a parameter, so each later turn declares it again and checks
    /// its calls (`docs/proposals/repl-functions-that-call-declarations.md`).
    source: Option<Box<CarriedLambda>>,
}

/// A function carried as its source: the lambda as the person typed it,
/// and the values its body read when it was made, each carried as a
/// hidden parameter so the function sees exactly those values.
#[derive(Clone)]
struct CarriedLambda {
    lambda: String,
    /// The lambda as the person typed it, shown in an error, and where
    /// each rename in `lambda` is: its start, the hidden name's length and
    /// the typed name's, so an error's column maps back to `written`.
    written: String,
    renames: Vec<(usize, usize, usize)>,
    captures: Vec<StoredLocal>,
    /// The functions carried as their source that this one calls, each a
    /// snapshot taken when this one was made, under a hidden name its
    /// `lambda` was rewritten to use. Each is declared again just before
    /// this one, so a later turn checks its calls too, and binding the
    /// original name to another function later does not change this one.
    uses: Vec<StoredLocal>,
}

/// Each local in the order a turn agent declares it: a function carried
/// as its source comes after every function it uses, which come first in
/// their own order.
/// Each comes with the function that uses it, when it is a snapshot.
fn declaration_order(locals: &[StoredLocal]) -> Vec<(&StoredLocal, Option<&str>)> {
    fn push<'a>(local: &'a StoredLocal, user: Option<&'a str>, order: &mut Vec<(&'a StoredLocal, Option<&'a str>)>) {
        if let Some(function) = &local.source {
            for used in &function.uses {
                push(used, Some(shown_local_name(&local.name)), order);
            }
        }
        order.push((local, user));
    }
    let mut order = Vec::new();
    for local in locals {
        push(local, None, &mut order);
    }
    order
}

/// The name a person gave a local: a used function's snapshot shows the
/// name it was bound to.
fn shown_local_name(name: &str) -> &str {
    name.strip_prefix("__repl_uses")
        .and_then(|rest| rest.split_once('_'))
        .filter(|(number, _)| number.chars().all(|c| c.is_ascii_digit()))
        .map_or(name, |(_, used)| used)
}

/// A name for a used function's snapshot that no other local has: hidden,
/// so it is never the person's, and numbered, so two snapshots of
/// functions once bound to the same name never meet in one turn.
fn snapshot_name(used: &str) -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let number = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("__repl_uses{number}_{used}")
}

pub struct Repl {
    /// The session's declarations as source, compiled as one file each turn.
    session: session_source::SessionSource,
    /// The declarations as last compiled, for the commands that read them.
    resolver: ReplResolveSession,
    locals: Vec<StoredLocal>,
    runtime: Runtime,
    tokio: tokio::runtime::Runtime,
    replay: Option<ReplayState>,
    step_mode: StepMode,
    last_trace: Option<ExecutionTrace>,
    last_ir: Option<IrFile>,
    watcher: Option<file_watch::FileWatchManager>,
    /// Turns that printed compiler errors, so a tour can say its demo
    /// did not load cleanly.
    failed_turns: std::cell::Cell<usize>,
}

enum ReadTurn {
    Source(String),
    Cancelled,
    Eof,
}

enum TurnEval {
    Completed(Env),
    Cancelled,
    Error(InterpError),
}

struct ReplayState {
    session: ReplaySession,
    current: Option<usize>,
    next: usize,
}

struct RecordBoundaryHook;

#[async_trait::async_trait]
impl StepHook for RecordBoundaryHook {
    async fn on_step(&self, _event: &StepEvent) -> StepAction {
        StepAction::StepOver
    }
}

impl Repl {
    pub fn new() -> io::Result<Self> {
        let tokio = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            session: session_source::SessionSource::default(),
            resolver: ReplResolveSession::new(),
            locals: Vec::new(),
            runtime: Runtime::builder().build(),
            tokio,
            replay: None,
            step_mode: StepMode::Run,
            last_trace: None,
            last_ir: None,
            watcher: None,
            failed_turns: std::cell::Cell::new(0),
        })
    }

    /// Read REPL turns until EOF. Multi-line mode begins when a turn's
    /// first line ends in `:` and finishes on a blank line.
    pub fn run<R: BufRead, W: Write>(input: R, output: &mut W) -> io::Result<()> {
        let mut repl = Self::new()?;
        repl.run_loop(input, output)
    }

    pub fn run_stdio() -> io::Result<()> {
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            let mut repl = Self::new()?;
            repl.run_interactive()
        } else {
            let stdin = io::stdin();
            let stdout = io::stdout();
            let reader = io::BufReader::new(stdin.lock());
            let mut writer = io::BufWriter::new(stdout.lock());
            Self::run(reader, &mut writer)
        }
    }

    /// Play a tour topic: load its demo, then say what to try next, the
    /// topic's own `next_step` when it has one.
    pub fn run_tour_stdio(title: &str, source: &str, next_step: Option<&str>) -> io::Result<()> {
        let mut repl = Self::new()?;
        {
            let stdout = io::stdout();
            let mut writer = io::BufWriter::new(stdout.lock());
            writeln!(writer, "Corvid tour: {title}")?;
            writeln!(writer, "Loading demo into the REPL:\n")?;
            writeln!(writer, "{source}")?;
            repl.load_source(source, next_step, &mut writer)?;
            let failed = repl.failed_turns.get();
            if failed > 0 {
                writeln!(
                    writer,
                    "
This demo did not load cleanly: {failed} of its turns did not compile. Please report it."
                )?;
            }
            writer.flush()?;
        }

        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            repl.run_interactive()
        } else {
            let stdin = io::stdin();
            let stdout = io::stdout();
            let reader = io::BufReader::new(stdin.lock());
            let mut writer = io::BufWriter::new(stdout.lock());
            repl.run_loop(reader, &mut writer)
        }
    }

    fn run_loop<R: BufRead, W: Write>(&mut self, mut input: R, output: &mut W) -> io::Result<()> {
        while let Some(source) = self.read_turn(&mut input, output)? {
            self.process_source(&source, output, false)?;
        }
        Ok(())
    }

    /// Load a demo the way a file is compiled: all its declarations at
    /// once, so one may use a name declared below it. Then say what to try:
    /// `next_step` when the demo has its own, else [`Self::what_to_try`].
    fn load_source<W: Write>(&mut self, source: &str, next_step: Option<&str>, output: &mut W) -> io::Result<()> {
        let parsed = match source_import::parse_text(source.to_string(), &session_source::session_path()) {
            Ok(parsed) => parsed,
            Err(message) => {
                self.failed_turns.set(self.failed_turns.get() + 1);
                writeln!(output, "{message}")?;
                return output.flush();
            }
        };
        let result = source_import::import_all(&parsed);
        if let Some(names) = self.accept_decls(result.decls, output)? {
            writeln!(output, "loaded: {}", names.join(", "))?;
            match next_step {
                Some(step) => write!(output, "{step}")?,
                None => write!(output, "{}", self.what_to_try())?,
            }
        }
        output.flush()
    }

    /// What a person can do next with a loaded demo, named from its own
    /// declarations, so a tour does not end at a bare prompt (first-hour
    /// audit, macOS stumble 14).
    fn what_to_try(&self) -> String {
        let agent = self.resolver.decls().iter().find_map(|decl| match decl {
            Decl::Agent(agent) if agent.action.is_none() => Some(agent.name.name.clone()),
            _ => None,
        });
        let first = self.resolver.decls().iter().find_map(|decl| corvid_resolve::decl_name(decl).map(str::to_string));
        let mut ideas = Vec::new();
        if let Some(name) = first.as_deref() {
            ideas.push(format!("`:inspect {name}` to see a declaration"));
        }
        if let Some(agent) = agent.as_deref() {
            ideas.push(format!("`:cost {agent}` for an agent's worst-case cost"));
        }
        ideas.push("or type an expression to run it".to_string());
        format!("\nTry {}. `:help` lists every command; Ctrl-D leaves.\n", ideas.join(", "))
    }

    fn run_interactive(&mut self) -> io::Result<()> {
        let mut editor = DefaultEditor::new().map_err(io::Error::other)?;
        let history_path = history_path()?;
        if history_path.exists() {
            let _ = editor.load_history(&history_path);
        }

        loop {
            self.check_hot_reload(&mut io::stderr().lock())?;
            match self.read_turn_interactive(&mut editor)? {
                ReadTurn::Source(source) => {
                    self.process_source(&source, &mut io::stdout().lock(), true)?;
                    let entry = source.trim_end();
                    if !entry.trim().is_empty() {
                        let _ = editor.add_history_entry(entry);
                    }
                }
                ReadTurn::Cancelled => {
                    println!("^C");
                }
                ReadTurn::Eof => break,
            }
        }

        ensure_parent_dir(&history_path)?;
        let _ = editor.save_history(&history_path);
        Ok(())
    }

    fn read_turn<R: BufRead, W: Write>(
        &self,
        input: &mut R,
        output: &mut W,
    ) -> io::Result<Option<String>> {
        let mut source = String::new();
        let mut line = String::new();

        loop {
            output.write_all(if source.is_empty() { PROMPT.as_bytes() } else { CONT_PROMPT.as_bytes() })?;
            output.flush()?;

            line.clear();
            let read = input.read_line(&mut line)?;
            if read == 0 {
                if source.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(source));
            }

            if source.is_empty() && line.trim().is_empty() && self.replay.is_none() {
                continue;
            }

            let is_blank = line.trim().is_empty();
            source.push_str(&line);

            if is_single_line_turn(&source) {
                return Ok(Some(source));
            }

            if is_blank {
                return Ok(Some(source));
            }
        }
    }

    fn read_turn_interactive(&self, editor: &mut DefaultEditor) -> io::Result<ReadTurn> {
        let mut source = String::new();

        loop {
            let prompt = if source.is_empty() { PROMPT } else { CONT_PROMPT };
            match editor.readline(prompt) {
                Ok(line) => {
                    let is_blank = line.trim().is_empty();
                    if source.is_empty() && is_blank && self.replay.is_none() {
                        continue;
                    }

                    source.push_str(&line);
                    source.push('\n');

                    if is_single_line_turn(&source) {
                        return Ok(ReadTurn::Source(source));
                    }

                    if is_blank {
                        return Ok(ReadTurn::Source(source));
                    }
                }
                Err(ReadlineError::Interrupted) => return Ok(ReadTurn::Cancelled),
                Err(ReadlineError::Eof) => {
                    if source.is_empty() {
                        return Ok(ReadTurn::Eof);
                    }
                    return Ok(ReadTurn::Source(source));
                }
                Err(err) => return Err(io::Error::other(err)),
            }
        }
    }

    fn process_source<W: Write>(
        &mut self,
        source: &str,
        output: &mut W,
        allow_interrupt: bool,
    ) -> io::Result<()> {
        if self.try_handle_command(source, output)? {
            return Ok(());
        }
        if self.replay.is_some() {
            writeln!(output, "replay mode accepts only :step, :run, :show, :where, and :quit")?;
            output.flush()?;
            return Ok(());
        }
        if source.trim().is_empty() {
            return Ok(());
        }
        match lex(source) {
            Ok(tokens) => match parse_repl_input(&tokens) {
                Ok(item) => self.handle_item(item, source, output, allow_interrupt)?,
                Err(errors) => self.write_errors(errors, output)?,
            },
            Err(errors) => self.write_errors(errors, output)?,
        }
        Ok(())
    }

    fn try_handle_command<W: Write>(&mut self, source: &str, output: &mut W) -> io::Result<bool> {
        let trimmed = source.trim();

        if self.replay.is_some() && trimmed.is_empty() {
            self.step_replay(1, output)?;
            return Ok(true);
        }

        if !trimmed.starts_with(':') {
            return Ok(false);
        }

        let mut parts = trimmed.split_whitespace();
        let command = parts.next().unwrap_or_default();
        match command {
            ":replay" => {
                let path = trimmed[command.len()..].trim();
                if path.is_empty() {
                    writeln!(output, "usage: :replay <trace-path>")?;
                    output.flush()?;
                    return Ok(true);
                }
                if path == "last" {
                    self.enter_last_replay(output)?;
                } else {
                    self.enter_replay(path, output)?;
                }
                Ok(true)
            }
            ":step" | ":s" => {
                let rest = trimmed[command.len()..].trim();
                let count = if rest.is_empty() {
                    1
                } else {
                    rest.parse::<usize>().map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidInput, "invalid step count")
                    })?
                };
                self.step_replay(count, output)?;
                Ok(true)
            }
            ":run" => {
                self.run_replay(output)?;
                Ok(true)
            }
            ":show" => {
                self.show_replay(output)?;
                Ok(true)
            }
            ":where" => {
                self.where_replay(output)?;
                Ok(true)
            }
            ":quit" | ":q" => {
                self.quit_replay(output)?;
                Ok(true)
            }
            ":stepon" => {
                self.step_mode = StepMode::Boundary;
                writeln!(output, "step-through enabled (pauses at tool/prompt/approval boundaries)")?;
                output.flush()?;
                Ok(true)
            }
            ":stepinto" => {
                self.step_mode = StepMode::Statement;
                writeln!(output, "step-through enabled (pauses at every statement)")?;
                output.flush()?;
                Ok(true)
            }
            ":stepoff" => {
                self.step_mode = StepMode::Run;
                writeln!(output, "step-through disabled")?;
                output.flush()?;
                Ok(true)
            }
            ":whatif" => {
                let rest = trimmed[command.len()..].trim();
                let (target, json_str) = match rest.split_once(" returns ") {
                    Some((t, j)) => (t.trim(), j.trim()),
                    None => {
                        writeln!(output, "usage: :whatif <tool_or_prompt> returns <json>")?;
                        output.flush()?;
                        return Ok(true);
                    }
                };
                match serde_json::from_str::<serde_json::Value>(json_str) {
                    Ok(val) => self.eval_whatif(target, val, output)?,
                    Err(e) => {
                        writeln!(output, "invalid JSON: {e}")?;
                        output.flush()?;
                    }
                }
                Ok(true)
            }
            ":trace" => {
                match &self.last_trace {
                    Some(trace) => {
                        let boundaries = trace.boundaries();
                        if boundaries.is_empty() {
                            writeln!(output, "last trace: {} checkpoint(s), no boundary events", trace.len())?;
                        } else {
                            writeln!(output, "last trace: {} checkpoint(s), {} boundary event(s):", trace.len(), boundaries.len())?;
                            for cp in &boundaries {
                                let label = match &cp.event {
                                    corvid_vm::StepEvent::BeforeToolCall { tool_name, input_confidence, confidence_gate, .. } => {
                                        let gate = confidence_gate.as_ref().map(format_confidence_gate).unwrap_or_default();
                                        format!("  [{:>3}] tool call: {tool_name} confidence={input_confidence:.3}{gate}", cp.index)
                                    }
                                    corvid_vm::StepEvent::AfterToolCall { tool_name, elapsed_ms, result_confidence, .. } => format!("  [{:>3}] tool result: {tool_name} ({elapsed_ms}ms) confidence={result_confidence:.3}", cp.index),
                                    corvid_vm::StepEvent::BeforePromptCall { prompt_name, input_confidence, .. } => format!("  [{:>3}] prompt call: {prompt_name} confidence={input_confidence:.3}", cp.index),
                                    corvid_vm::StepEvent::AfterPromptCall { prompt_name, elapsed_ms, result_confidence, .. } => format!("  [{:>3}] prompt result: {prompt_name} ({elapsed_ms}ms) confidence={result_confidence:.3}", cp.index),
                                    corvid_vm::StepEvent::BeforeApproval { label, confidence_gate, .. } => {
                                        let gate = confidence_gate.as_ref().map(format_confidence_gate).unwrap_or_default();
                                        format!("  [{:>3}] approval: {label}{gate}", cp.index)
                                    }
                                    corvid_vm::StepEvent::AfterApproval { label, approved, .. } => format!("  [{:>3}] approval result: {label} -> {}", cp.index, if *approved { "yes" } else { "no" }),
                                    corvid_vm::StepEvent::BeforeAgentCall { agent_name, input_confidence, .. } => format!("  [{:>3}] agent call: {agent_name} confidence={input_confidence:.3}", cp.index),
                                    corvid_vm::StepEvent::AfterAgentCall { agent_name, result_confidence, .. } => format!("  [{:>3}] agent result: {agent_name} confidence={result_confidence:.3}", cp.index),
                                    _ => continue,
                                };
                                writeln!(output, "{label}")?;
                            }
                        }
                    }
                    None => {
                        writeln!(output, "no execution trace available (run with :stepon first)")?;
                    }
                }
                output.flush()?;
                Ok(true)
            }
            ":why" => {
                self.cmd_why(output)?;
                Ok(true)
            }
            ":scratch" => {
                let rest = trimmed[command.len()..].trim();
                self.cmd_scratch(rest, output)?;
                Ok(true)
            }
            ":help" | ":h" => {
                self.cmd_help(output)?;
                Ok(true)
            }
            ":type" | ":t" => {
                let rest = trimmed[command.len()..].trim();
                if rest.is_empty() {
                    writeln!(output, "usage: :type <expression>")?;
                    output.flush()?;
                } else {
                    self.cmd_type(rest, output)?;
                }
                Ok(true)
            }
            ":reset" => {
                let rest = trimmed[command.len()..].trim();
                self.cmd_reset(rest, output)?;
                Ok(true)
            }
            ":inspect" | ":i" => {
                let rest = trimmed[command.len()..].trim();
                if rest.is_empty() {
                    writeln!(output, "usage: :inspect <name>")?;
                    output.flush()?;
                } else {
                    self.cmd_inspect(rest, output)?;
                }
                Ok(true)
            }
            ":locals" | ":env" => {
                self.cmd_locals(output)?;
                Ok(true)
            }
            ":cost" => {
                let rest = trimmed[command.len()..].trim();
                if rest.is_empty() {
                    writeln!(output, "usage: :cost <agent_name>")?;
                    output.flush()?;
                } else {
                    self.cmd_cost(rest, output)?;
                }
                Ok(true)
            }
            ":import-trace" => {
                let path = trimmed[command.len()..].trim().trim_matches('"');
                if path.is_empty() {
                    writeln!(output, "usage: :import-trace <trace.jsonl>")?;
                    output.flush()?;
                } else {
                    self.cmd_import_trace(path, output)?;
                }
                Ok(true)
            }
            ":import" => {
                let rest = trimmed[command.len()..].trim();
                if rest.is_empty() {
                    writeln!(output, "usage: :import \"<path.cor>\" or :import <name> from \"<path.cor>\"")?;
                    output.flush()?;
                } else {
                    self.cmd_import_source(rest, output)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn handle_item<W: Write>(
        &mut self,
        item: ReplItem,
        source: &str,
        output: &mut W,
        allow_interrupt: bool,
    ) -> io::Result<()> {
        match item {
            ReplItem::Decl(decl) => self.handle_decl_turn(decl, source, output),
            ReplItem::Stmt(_) => self.handle_run_turn(source, false, output, allow_interrupt),
            ReplItem::Expr(_) => self.handle_run_turn(source, true, output, allow_interrupt),
        }
    }

    /// A declaration joins the session's text, replacing an earlier one of
    /// the same name, and the whole session compiles as a file. A turn that
    /// does not compile leaves the session as it was.
    fn handle_decl_turn<W: Write>(&mut self, decl: Decl, source: &str, output: &mut W) -> io::Result<()> {
        let import = matches!(decl, Decl::Import(_));
        let key = session_key(&decl);
        let (staged, replaced, typed) = self.session.with_decl(key.as_deref(), import, source);
        let before = self.resolver.clone();
        if !self.accept_session(staged, Some(typed), output)? {
            return Ok(());
        }
        if replaced && !import {
            if let Some(result) = before.clone().redefine_decl(decl) {
                writeln!(
                    output,
                    "\x1b[33m(redefined {kind} `{name}`)\x1b[0m",
                    kind = result.new_kind,
                    name = result.name,
                )?;
                if !result.affected_names.is_empty() {
                    writeln!(
                        output,
                        "  \x1b[2maffected: {}\x1b[0m",
                        result.affected_names.join(", ")
                    )?;
                }
                output.flush()?;
            }
        }
        Ok(())
    }

    /// Compile `staged` as the session's file and, when it compiles, make
    /// it the session. Prints the diagnostics and returns false when not;
    /// errors in `typed`, the declaration just typed, show in its lines.
    fn accept_session<W: Write>(
        &mut self,
        staged: session_source::SessionSource,
        typed: Option<usize>,
        output: &mut W,
    ) -> io::Result<bool> {
        let layout = staged.layout(None, typed);
        match session_source::compile(&layout.text) {
            Ok(program) => {
                self.resolver = ReplResolveSession::from_decls(program.file.decls);
                self.session = staged;
                Ok(true)
            }
            Err(diagnostics) => {
                self.write_diagnostics(&diagnostics, &layout, output)?;
                Ok(false)
            }
        }
    }

    /// Add several declarations, each with its text, and compile once.
    /// Returns the names they define, or `None` (with the diagnostics
    /// printed) when the session with them does not compile.
    fn accept_decls<W: Write>(
        &mut self,
        decls: Vec<(Decl, String)>,
        output: &mut W,
    ) -> io::Result<Option<Vec<String>>> {
        let mut staged = self.session.clone();
        let mut names = Vec::new();
        for (decl, text) in &decls {
            let key = session_key(decl);
            let import = matches!(decl, Decl::Import(_));
            staged = staged.with_decl(key.as_deref(), import, text).0;
            if let (Some(name), false) = (key, import) {
                names.push(session_source::shown_name(&name).to_string());
            }
        }
        Ok(self.accept_session(staged, None, output)?.then_some(names))
    }

    /// Compile the session with `source` as the body of a turn agent whose
    /// parameters are the locals so far.
    fn compile_turn(
        &self,
        source: &str,
        expression: bool,
    ) -> (session_source::Layout, Result<CompiledProgram, Vec<Diagnostic>>) {
        let mut params: Vec<(String, String)> = Vec::new();
        let mut carried = Vec::new();
        for (local, user) in declaration_order(&self.locals) {
            match &local.source {
                None => params.push((local.name.clone(), local.ty_source.clone())),
                Some(function) => {
                    for capture in &function.captures {
                        params.push((session_source::capture_param(&local.name, &capture.name), capture.ty_source.clone()));
                    }
                    carried.push(session_source::CarriedSource {
                        name: &local.name,
                        label: match user {
                            None => format!("<carried `{}`>", local.name),
                            Some(user) => format!("<carried `{}`, as `{user}` uses it>", shown_local_name(&local.name)),
                        },
                        written: &function.written,
                        renames: &function.renames,
                        lambda: &function.lambda,
                        captures: function.captures.iter().map(|c| (c.name.as_str(), c.ty_source.as_str())).collect(),
                    });
                }
            }
        }
        let agent = session_source::turn_agent(&params, &carried, source, expression);
        let layout = self.session.layout(Some(&agent), None);
        let compiled = session_source::compile(&layout.text);
        (layout.with_preamble(agent.preamble_statements), compiled)
    }

    /// The values a turn agent is called with, in its parameters' order:
    /// each local carried as a parameter, and each value a function
    /// carried as its source captured.
    fn turn_args(&self) -> Vec<Value> {
        let mut args = Vec::new();
        for (local, _) in declaration_order(&self.locals) {
            match &local.source {
                None => args.push(local.value.clone()),
                Some(function) => args.extend(function.captures.iter().map(|c| c.value.clone())),
            }
        }
        args
    }

    /// A statement or expression runs in the turn agent; its locals carry
    /// into the next turn, and an expression's value is printed.
    fn handle_run_turn<W: Write>(
        &mut self,
        source: &str,
        expression: bool,
        output: &mut W,
        allow_interrupt: bool,
    ) -> io::Result<()> {
        let (layout, program) = match self.compile_turn(source, expression) {
            (layout, Ok(program)) => (layout, program),
            (layout, Err(diagnostics)) => return self.write_diagnostics(&diagnostics, &layout, output),
        };
        let env = match self.eval_turn(&program.ir, output, allow_interrupt)? {
            Some(env) => env,
            None => return Ok(()),
        };
        let result_name = expression.then_some(session_source::TURN_VALUE_NAME);
        let (result, not_kept) = self.commit_turn_locals(&program, &env, result_name, &layout);
        for (name, reason) in not_kept {
            writeln!(output, "`{name}` is not kept for later turns: {reason}")?;
        }
        if let Some(value) = result {
            writeln!(output, "{}", render_value(&value))?;
        }
        output.flush()
    }

    fn eval_turn<W: Write>(
        &mut self,
        ir: &IrFile,
        output: &mut W,
        allow_interrupt: bool,
    ) -> io::Result<Option<Env>> {
        self.last_ir = Some(ir.clone());
        let args: Vec<Value> = self.turn_args();
        let step_mode = self.step_mode;
        let trace_store = std::sync::Arc::new(std::sync::Mutex::new(ExecutionTrace::default()));
        let trace_clone = std::sync::Arc::clone(&trace_store);

        let outcome = self.tokio.block_on(async {
            if step_mode != StepMode::Run {
                let hook: std::sync::Arc<dyn corvid_vm::StepHook> =
                    std::sync::Arc::new(step_hook::ReplStepHook);
                let recording = std::sync::Arc::new(RecordingHook::new(hook));
                let trace_ref = recording.trace_ref();
                match run_agent_stepping(
                    ir, REPL_AGENT_NAME, args, &self.runtime,
                    recording, step_mode,
                ).await {
                    Ok((_, env)) => {
                        *trace_clone.lock().unwrap() = trace_ref.lock().unwrap().clone();
                        TurnEval::Completed(env)
                    }
                    Err(error) => {
                        *trace_clone.lock().unwrap() = trace_ref.lock().unwrap().clone();
                        TurnEval::Error(error)
                    }
                }
            } else if allow_interrupt {
                let recording = std::sync::Arc::new(RecordingHook::new(std::sync::Arc::new(
                    RecordBoundaryHook,
                )));
                let trace_ref = recording.trace_ref();
                tokio::select! {
                    result = run_agent_stepping(
                        ir, REPL_AGENT_NAME, args, &self.runtime,
                        recording, StepMode::Boundary,
                    ) => {
                        *trace_clone.lock().unwrap() = trace_ref.lock().unwrap().clone();
                        match result {
                            Ok((_value, env)) => TurnEval::Completed(env),
                            Err(error) => TurnEval::Error(error),
                        }
                    }
                    signal = tokio::signal::ctrl_c() => {
                        match signal {
                            Ok(()) => TurnEval::Cancelled,
                            Err(error) => TurnEval::Error(InterpError::new(
                                InterpErrorKind::Other(format!("failed to listen for ctrl-c: {error}")),
                                corvid_ast::Span::new(0, 0),
                            )),
                        }
                    }
                }
            } else {
                let recording = std::sync::Arc::new(RecordingHook::new(std::sync::Arc::new(
                    RecordBoundaryHook,
                )));
                let trace_ref = recording.trace_ref();
                match run_agent_stepping(
                    ir, REPL_AGENT_NAME, args, &self.runtime,
                    recording, StepMode::Boundary,
                ).await {
                    Ok((_value, env)) => {
                        *trace_clone.lock().unwrap() = trace_ref.lock().unwrap().clone();
                        TurnEval::Completed(env)
                    }
                    Err(error) => {
                        *trace_clone.lock().unwrap() = trace_ref.lock().unwrap().clone();
                        TurnEval::Error(error)
                    }
                }
            }
        });
        self.last_trace = Some(trace_store.lock().unwrap().clone());

        match outcome {
            TurnEval::Completed(env) => Ok(Some(env)),
            TurnEval::Cancelled => {
                writeln!(output, "^C")?;
                output.flush()?;
                Ok(None)
            }
            TurnEval::Error(error) => {
                writeln!(output, "{error}")?;
                output.flush()?;
                Ok(None)
            }
        }
    }

    #[allow(dead_code)]
    fn eval_turn_recording<W: Write>(
        &mut self,
        ir: &IrFile,
        output: &mut W,
        step_mode: StepMode,
    ) -> io::Result<(Option<Env>, Option<ExecutionTrace>)> {
        self.last_ir = Some(ir.clone());
        let args: Vec<Value> = self.turn_args();

        let trace_store = std::sync::Arc::new(std::sync::Mutex::new(ExecutionTrace::default()));
        let trace_clone = std::sync::Arc::clone(&trace_store);

        let outcome = self.tokio.block_on(async {
            let inner: std::sync::Arc<dyn corvid_vm::StepHook> =
                std::sync::Arc::new(step_hook::ReplStepHook);
            let recording = std::sync::Arc::new(RecordingHook::new(inner));
            let trace_ref = recording.trace_ref();
            let result = run_agent_stepping(
                ir, REPL_AGENT_NAME, args, &self.runtime,
                recording, step_mode,
            ).await;
            let trace = trace_ref.lock().unwrap().clone();
            *trace_clone.lock().unwrap() = trace;
            match result {
                Ok((_, env)) => TurnEval::Completed(env),
                Err(error) => TurnEval::Error(error),
            }
        });

        let trace = trace_store.lock().unwrap().clone();
        self.last_trace = Some(trace.clone());

        match outcome {
            TurnEval::Completed(env) => Ok((Some(env), Some(trace))),
            TurnEval::Cancelled => {
                writeln!(output, "^C")?;
                output.flush()?;
                Ok((None, Some(trace)))
            }
            TurnEval::Error(error) => {
                writeln!(output, "{error}")?;
                output.flush()?;
                Ok((None, Some(trace)))
            }
        }
    }

    fn eval_whatif<W: Write>(
        &mut self,
        target: &str,
        override_json: serde_json::Value,
        output: &mut W,
    ) -> io::Result<()> {
        let trace = match self.last_trace.as_ref() {
            Some(t) => t.clone(),
            None => {
                writeln!(output, "no execution trace available (run with :stepon first)")?;
                output.flush()?;
                return Ok(());
            }
        };
        let ir = match self.last_ir.as_ref() {
            Some(ir) => ir.clone(),
            None => {
                writeln!(output, "no IR available from the last execution")?;
                output.flush()?;
                return Ok(());
            }
        };

        let fork_at = trace
            .find_tool_call(target)
            .or_else(|| trace.find_prompt_call(target))
            .or_else(|| trace.find_approval(target));

        let fork_at = match fork_at {
            Some(idx) => idx,
            None => {
                writeln!(output, "no tool, prompt, or approval named `{target}` in the last trace")?;
                output.flush()?;
                return Ok(());
            }
        };

        writeln!(
            output,
            "forking at checkpoint {fork_at}, overriding `{target}` with {}",
            serde_json::to_string(&override_json).unwrap_or_default()
        )?;
        output.flush()?;

        let args: Vec<Value> = self.turn_args();
        let outcome = self.tokio.block_on(async {
            let live: std::sync::Arc<dyn corvid_vm::StepHook> =
                std::sync::Arc::new(step_hook::ReplStepHook);
            let fork_hook = std::sync::Arc::new(ReplayForkHook::new(
                trace, fork_at, Some(override_json), live,
            ));
            match run_agent_stepping(
                &ir, REPL_AGENT_NAME, args, &self.runtime,
                fork_hook, StepMode::Boundary,
            ).await {
                Ok((_, env)) => TurnEval::Completed(env),
                Err(error) => TurnEval::Error(error),
            }
        });

        match outcome {
            TurnEval::Completed(env) => {
                // For whatif runs we show the return value directly without
                // committing locals — the session state stays as it was
                // before the counterfactual.
                let agent = ir.agents.iter().find(|a| a.name == REPL_AGENT_NAME);
                if let Some(agent) = agent {
                    if let Some(last_param) = agent.params.last() {
                        if let Some(val) = env.lookup(last_param.local_id) {
                            writeln!(output, "= {}", render_value(&val))?;
                            output.flush()?;
                        }
                    }
                }
            }
            TurnEval::Cancelled => {
                writeln!(output, "^C")?;
                output.flush()?;
            }
            TurnEval::Error(error) => {
                writeln!(output, "{error}")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    fn cmd_help<W: Write>(&self, output: &mut W) -> io::Result<()> {
        let step_status = match self.step_mode {
            StepMode::Run => "off",
            StepMode::Boundary => "on (boundary)",
            StepMode::Statement => "on (statement)",
        };

        writeln!(output, "\x1b[1mCorvid REPL\x1b[0m")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mExecution:\x1b[0m")?;
        writeln!(output, "  <expression>     evaluate and print result")?;
        writeln!(output, "  <statement>      execute (let, if, for, return)")?;
        writeln!(output, "  <declaration>    define agent/type/tool/prompt")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mStep-through:\x1b[0m  (current: {step_status})")?;
        writeln!(output, "  :stepon          pause at tool/prompt/approval boundaries")?;
        writeln!(output, "  :stepinto        pause at every statement")?;
        writeln!(output, "  :stepoff         normal execution")?;
        writeln!(output, "  :trace           show last execution trace")?;
        writeln!(output, "  :why             explain last run's gates, routes, and AI boundaries")?;
        writeln!(output, "  :scratch [agent] AI scratchpad summary for effects, cost, and trace")?;
        writeln!(output, "  :whatif <name> returns <json>")?;
        writeln!(output, "                   re-run with a counterfactual result")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mInspection:\x1b[0m")?;
        writeln!(output, "  :type <expr>     show inferred type without executing")?;
        writeln!(output, "  :cost <agent>    show worst-case multi-dimensional cost")?;
        writeln!(output, "  :inspect <name>  show declaration details + dependencies")?;
        writeln!(output, "  :locals          show current local bindings")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mImport:\x1b[0m")?;
        writeln!(output, "  :import \"path.cor\"          import all declarations from file")?;
        writeln!(output, "  :import name from \"path.cor\" import one decl + dependencies")?;
        writeln!(output, "  :import-trace \"trace.jsonl\"  mock tools/prompts from trace")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mSession:\x1b[0m")?;
        writeln!(output, "  :reset           clear everything (locals + declarations)")?;
        writeln!(output, "  :reset locals    clear local values, keep declarations")?;
        writeln!(output, "  :help            this message")?;
        writeln!(output)?;
        writeln!(output, "\x1b[1mReplay:\x1b[0m")?;
        writeln!(output, "  :replay <path>   load a JSONL trace file")?;
        writeln!(output, "  :replay last     replay the last REPL run's boundary trace")?;
        writeln!(output, "  :step [n]        advance n replay steps")?;
        writeln!(output, "  :run             run remaining replay steps")?;
        writeln!(output, "  :show            re-display current replay step")?;
        writeln!(output, "  :where           show replay position")?;
        writeln!(output, "  :quit            exit replay mode")?;
        writeln!(output)?;

        // Session state summary
        let decls = self.resolver.decls();
        let agents: Vec<&str> = decls.iter().filter_map(|d| match d {
            Decl::Agent(a) => Some(a.name.name.as_str()),
            _ => None,
        }).collect();
        let types: Vec<&str> = decls.iter().filter_map(|d| match d {
            Decl::Type(t) => Some(t.name.name.as_str()),
            _ => None,
        }).collect();
        let tools: Vec<&str> = decls.iter().filter_map(|d| match d {
            Decl::Tool(t) => Some(t.name.name.as_str()),
            _ => None,
        }).collect();
        let prompts: Vec<&str> = decls.iter().filter_map(|d| match d {
            Decl::Prompt(p) => Some(p.name.name.as_str()),
            _ => None,
        }).collect();

        if !agents.is_empty() || !types.is_empty() || !tools.is_empty() || !prompts.is_empty() {
            writeln!(output, "\x1b[1mSession:\x1b[0m")?;
            if !agents.is_empty() {
                writeln!(output, "  agents:  {}", agents.join(", "))?;
            }
            if !types.is_empty() {
                writeln!(output, "  types:   {}", types.join(", "))?;
            }
            if !tools.is_empty() {
                writeln!(output, "  tools:   {}", tools.join(", "))?;
            }
            if !prompts.is_empty() {
                writeln!(output, "  prompts: {}", prompts.join(", "))?;
            }
        }
        if !self.locals.is_empty() {
            writeln!(output, "  locals:  {}", self.locals.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join(", "))?;
        }

        output.flush()
    }

    fn cmd_why<W: Write>(&self, output: &mut W) -> io::Result<()> {
        let Some(trace) = &self.last_trace else {
            writeln!(output, "no execution trace available (run an expression or command first)")?;
            output.flush()?;
            return Ok(());
        };

        if trace.is_empty() {
            writeln!(output, "last run produced no trace checkpoints")?;
            output.flush()?;
            return Ok(());
        }

        let mut explanations = Vec::new();
        for checkpoint in trace.boundaries() {
            match &checkpoint.event {
                corvid_vm::StepEvent::BeforeToolCall {
                    tool_name,
                    input_confidence,
                    confidence_gate,
                    ..
                } => {
                    let mut line = format!(
                        "[{}] tool `{tool_name}` was called because execution reached that tool boundary with input confidence {:.3}",
                        checkpoint.index,
                        input_confidence.clamp(0.0, 1.0)
                    );
                    if let Some(gate) = confidence_gate {
                        append_confidence_gate_reason(&mut line, gate);
                    }
                    explanations.push(line);
                }
                corvid_vm::StepEvent::AfterToolCall {
                    tool_name,
                    result_confidence,
                    elapsed_ms,
                    ..
                } => explanations.push(format!(
                    "[{}] tool `{tool_name}` returned in {elapsed_ms}ms with result confidence {:.3}",
                    checkpoint.index,
                    result_confidence.clamp(0.0, 1.0)
                )),
                corvid_vm::StepEvent::BeforePromptCall {
                    prompt_name,
                    model,
                    input_confidence,
                    ..
                } => {
                    let route = model
                        .as_deref()
                        .map(|model| format!(" routed to model `{model}`"))
                        .unwrap_or_else(|| " used the runtime default model route".to_string());
                    explanations.push(format!(
                        "[{}] prompt `{prompt_name}`{route}; input confidence entering the LLM boundary was {:.3}",
                        checkpoint.index,
                        input_confidence.clamp(0.0, 1.0)
                    ));
                }
                corvid_vm::StepEvent::AfterPromptCall {
                    prompt_name,
                    result_confidence,
                    elapsed_ms,
                    ..
                } => explanations.push(format!(
                    "[{}] prompt `{prompt_name}` returned in {elapsed_ms}ms with result confidence {:.3}",
                    checkpoint.index,
                    result_confidence.clamp(0.0, 1.0)
                )),
                corvid_vm::StepEvent::BeforeApproval {
                    label,
                    confidence_gate,
                    ..
                } => {
                    let mut line = format!(
                        "[{}] approval `{label}` was requested because execution reached a human boundary",
                        checkpoint.index
                    );
                    if let Some(gate) = confidence_gate {
                        append_confidence_gate_reason(&mut line, gate);
                    }
                    explanations.push(line);
                }
                corvid_vm::StepEvent::AfterApproval {
                    label, approved, ..
                } => explanations.push(format!(
                    "[{}] approval `{label}` resolved to {}",
                    checkpoint.index,
                    if *approved { "approved" } else { "denied" }
                )),
                corvid_vm::StepEvent::BeforeAgentCall {
                    agent_name,
                    input_confidence,
                    ..
                } => explanations.push(format!(
                    "[{}] agent `{agent_name}` was called with input confidence {:.3}",
                    checkpoint.index,
                    input_confidence.clamp(0.0, 1.0)
                )),
                corvid_vm::StepEvent::AfterAgentCall {
                    agent_name,
                    result_confidence,
                    ..
                } => explanations.push(format!(
                    "[{}] agent `{agent_name}` returned with confidence {:.3}",
                    checkpoint.index,
                    result_confidence.clamp(0.0, 1.0)
                )),
                _ => {}
            }
        }

        if explanations.is_empty() {
            writeln!(
                output,
                "last run was deterministic local computation: no tool, prompt, approval, or agent-call boundary was reached"
            )?;
        } else {
            writeln!(output, "why last run behaved that way:")?;
            for explanation in explanations {
                writeln!(output, "  - {explanation}")?;
            }
        }
        output.flush()
    }

    fn cmd_scratch<W: Write>(&self, agent_name: &str, output: &mut W) -> io::Result<()> {
        let turn = self.resolver.resolve_current();
        if self.write_resolve_errors(&turn, output)? {
            return Ok(());
        }

        let agents: Vec<_> = turn
            .file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Agent(agent) => Some(agent.name.name.as_str()),
                _ => None,
            })
            .collect();
        let tools: Vec<_> = turn
            .file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Tool(tool) => Some(tool.name.name.as_str()),
                _ => None,
            })
            .collect();
        let prompts: Vec<_> = turn
            .file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Prompt(prompt) => Some(prompt.name.name.as_str()),
                _ => None,
            })
            .collect();

        writeln!(output, "\x1b[1mAI scratchpad\x1b[0m")?;
        writeln!(
            output,
            "  session: {} agent(s), {} tool(s), {} prompt(s), {} local(s)",
            agents.len(),
            tools.len(),
            prompts.len(),
            self.locals.len()
        )?;
        if !tools.is_empty() {
            writeln!(output, "  tools: {}", tools.join(", "))?;
        }
        if !prompts.is_empty() {
            writeln!(output, "  prompts: {}", prompts.join(", "))?;
        }

        let selected_agent = if !agent_name.is_empty() {
            Some(agent_name)
        } else if agents.len() == 1 {
            agents.first().copied()
        } else {
            None
        };

        if let Some(name) = selected_agent {
            self.render_scratch_agent(name, &turn, output)?;
        } else if agents.len() > 1 {
            writeln!(
                output,
                "  agent: choose one with `:scratch <agent>` ({})",
                agents.join(", ")
            )?;
        } else {
            writeln!(output, "  agent: none defined yet")?;
        }

        self.render_scratch_trace(output)?;
        output.flush()
    }

    fn render_scratch_agent<W: Write>(
        &self,
        name: &str,
        turn: &ResolvedTurn,
        output: &mut W,
    ) -> io::Result<()> {
        let Some(Decl::Agent(agent)) = turn
            .file
            .decls
            .iter()
            .find(|decl| corvid_resolve::decl_name(decl) == Some(name))
        else {
            writeln!(output, "  agent `{name}`: not found")?;
            return Ok(());
        };

        let params: Vec<String> = agent
            .params
            .iter()
            .map(|param| format!("{}: {}", param.name.name, format_typeref(&param.ty)))
            .collect();
        writeln!(
            output,
            "  agent: {name}({}) -> {}",
            params.join(", "),
            format_typeref(&agent.return_ty)
        )?;

        // From the session compiled as a turn is, so an imported tool's
        // effects are listed, as the checker counts them.
        if let Some(summary) = session_source::agent_effects(&self.session, name) {
            if summary.composed.dimensions.is_empty() {
                writeln!(output, "  effects: none")?;
            } else {
                let mut dims: Vec<_> = summary.composed.dimensions.iter().collect();
                dims.sort_by(|(left, _), (right, _)| left.cmp(right));
                let rendered = dims
                    .into_iter()
                    .map(|(dim, value)| format!("{dim}={}", format_dimension_value(value)))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(output, "  effects: {rendered}")?;
            }
        }

        if let Some(estimate) =
            session_source::cost_estimate(&self.session, name)
        {
            let dimension = |name: &str| estimate.dimensions.get(name).map_or(0.0, |value| value.to_float());
            let cost = dimension("cost");
            let tokens = dimension("tokens");
            let latency = dimension("latency_ms");
            writeln!(
                output,
                "  cost: ${cost:.4}, tokens: {tokens:.0}, latency_ms: {latency:.0}"
            )?;
            if !estimate.warnings.is_empty() {
                writeln!(output, "  cost warnings: {}", estimate.warnings.len())?;
            }
        }
        Ok(())
    }

    fn render_scratch_trace<W: Write>(&self, output: &mut W) -> io::Result<()> {
        let Some(trace) = &self.last_trace else {
            writeln!(output, "  last run: none")?;
            return Ok(());
        };

        let boundaries = trace.boundaries();
        if boundaries.is_empty() {
            writeln!(output, "  last run: deterministic local computation")?;
            return Ok(());
        }

        writeln!(
            output,
            "  last run: {} checkpoint(s), {} boundary event(s)",
            trace.len(),
            boundaries.len()
        )?;
        for checkpoint in boundaries.iter().take(6) {
            match &checkpoint.event {
                corvid_vm::StepEvent::BeforeToolCall { tool_name, .. } => {
                    writeln!(output, "    - tool call: {tool_name}")?;
                }
                corvid_vm::StepEvent::BeforePromptCall {
                    prompt_name, model, ..
                } => {
                    writeln!(
                        output,
                        "    - prompt call: {prompt_name} via {}",
                        model.as_deref().unwrap_or("<default>")
                    )?;
                }
                corvid_vm::StepEvent::BeforeApproval { label, .. } => {
                    writeln!(output, "    - approval: {label}")?;
                }
                corvid_vm::StepEvent::BeforeAgentCall { agent_name, .. } => {
                    writeln!(output, "    - agent call: {agent_name}")?;
                }
                _ => {}
            }
        }
        if boundaries.len() > 6 {
            writeln!(output, "    - ... {} more", boundaries.len() - 6)?;
        }
        Ok(())
    }

    fn cmd_type<W: Write>(&mut self, expr_src: &str, output: &mut W) -> io::Result<()> {
        let tokens = match lex(expr_src) {
            Ok(t) => t,
            Err(errors) => {
                self.write_errors(errors, output)?;
                return Ok(());
            }
        };
        match parse_repl_input(&tokens) {
            Ok(ReplItem::Expr(_)) => {}
            Ok(_) => {
                writeln!(output, ":type expects an expression, not a statement or declaration")?;
                output.flush()?;
                return Ok(());
            }
            Err(errors) => {
                self.write_errors(errors, output)?;
                return Ok(());
            }
        };

        let program = match self.compile_turn(expr_src, true) {
            (_, Ok(program)) => program,
            (layout, Err(diagnostics)) => return self.write_diagnostics(&diagnostics, &layout, output),
        };
        let value_ty = program
            .ir
            .agents
            .iter()
            .find(|agent| agent.name == REPL_AGENT_NAME)
            .and_then(|agent| {
                agent.body.stmts.iter().find_map(|stmt| match stmt {
                    IrStmt::Let { name, ty, .. } if name == session_source::TURN_VALUE_NAME => Some(ty.clone()),
                    _ => None,
                })
            });
        match value_ty {
            Some(ty) => writeln!(output, "{}", display_type_rich(&ty, &program.resolved.symbols))?,
            None => writeln!(output, "<could not infer type>")?,
        }
        output.flush()
    }

    fn cmd_reset<W: Write>(&mut self, scope: &str, output: &mut W) -> io::Result<()> {
        match scope {
            "" | "all" => {
                self.session = session_source::SessionSource::default();
                self.resolver = corvid_resolve::ReplResolveSession::new();
                self.locals.clear();
                self.last_trace = None;
                self.last_ir = None;
                writeln!(output, "session reset (all declarations and locals cleared)")?;
            }
            "locals" => {
                self.locals.clear();
                writeln!(output, "locals cleared (declarations preserved)")?;
            }
            other => {
                writeln!(output, "unknown reset scope `{other}` (use :reset, :reset all, or :reset locals)")?;
            }
        }
        output.flush()
    }

    fn cmd_inspect<W: Write>(&self, name: &str, output: &mut W) -> io::Result<()> {
        // Check locals first
        if let Some(local) = self.locals.iter().find(|l| l.name == name) {
            writeln!(output, "\x1b[1m{name}\x1b[0m: {} = {}",
                local.ty.display_name(),
                render_value(&local.value)
            )?;
            output.flush()?;
            return Ok(());
        }

        // Check declarations
        let decls = self.resolver.decls();
        let decl = decls.iter().find(|d| corvid_resolve::decl_name(d) == Some(name));
        let decl = match decl {
            Some(d) => d,
            None => {
                writeln!(output, "`{name}` is not defined in this session")?;
                output.flush()?;
                return Ok(());
            }
        };

        match decl {
            Decl::Agent(a) => {
                let params: Vec<String> = a.params.iter().map(|p| {
                    format!("{}: {}", p.name.name, format_typeref(&p.ty))
                }).collect();
                writeln!(output, "\x1b[1magent {name}\x1b[0m({}) -> {}",
                    params.join(", "),
                    format_typeref(&a.return_ty),
                )?;
                writeln!(output, "  body: {} statement(s)", a.body.stmts.len())?;
            }
            Decl::Type(t) => {
                writeln!(output, "\x1b[1mtype {name}\x1b[0m:")?;
                for field in &t.fields {
                    writeln!(output, "    {}: {}", field.name.name, format_typeref(&field.ty))?;
                }
            }
            Decl::Tool(t) => {
                let params: Vec<String> = t.params.iter().map(|p| {
                    format!("{}: {}", p.name.name, format_typeref(&p.ty))
                }).collect();
                let effect = match t.effect {
                    corvid_ast::Effect::Safe => "",
                    corvid_ast::Effect::Dangerous => " dangerous",
                };
                writeln!(output, "\x1b[1mtool {name}\x1b[0m({}) -> {}{effect}",
                    params.join(", "),
                    format_typeref(&t.return_ty),
                )?;
            }
            Decl::Prompt(p) => {
                let params: Vec<String> = p.params.iter().map(|pp| {
                    format!("{}: {}", pp.name.name, format_typeref(&pp.ty))
                }).collect();
                writeln!(output, "\x1b[1mprompt {name}\x1b[0m({}) -> {}",
                    params.join(", "),
                    format_typeref(&p.return_ty),
                )?;
                writeln!(output, "  template: \"{}\"",
                    if p.template.len() > 80 {
                        format!("{}...", &p.template[..80])
                    } else {
                        p.template.clone()
                    }
                )?;
            }
            _ => {
                writeln!(output, "{name}: (no details available)")?;
            }
        }

        // Show dependency info
        let turn = self.resolver.resolve_current();
        let dep_graph = corvid_resolve::build_dep_graph(&turn.file, &turn.resolved);
        if let Some(def_id) = turn.resolved.symbols.lookup_def(name) {
            let uses = dep_graph.dependencies_of(def_id);
            let used_by = dep_graph.dependents_of(def_id);

            if !uses.is_empty() {
                let names: Vec<String> = uses.iter().filter_map(|&id| {
                    Some(turn.resolved.symbols.get(id).name.clone())
                }).collect();
                writeln!(output, "  \x1b[2muses: {}\x1b[0m", names.join(", "))?;
            }
            if !used_by.is_empty() {
                let names: Vec<String> = used_by.iter().filter_map(|&id| {
                    Some(turn.resolved.symbols.get(id).name.clone())
                }).collect();
                writeln!(output, "  \x1b[2mused by: {}\x1b[0m", names.join(", "))?;
            }
        }

        output.flush()
    }

    fn cmd_cost<W: Write>(&self, name: &str, output: &mut W) -> io::Result<()> {
        let turn = self.resolver.resolve_current();
        if !turn.resolved.errors.is_empty() {
            self.write_resolve_errors(&turn, output)?;
            return Ok(());
        }

        let decl = turn
            .file
            .decls
            .iter()
            .find(|decl| corvid_resolve::decl_name(decl) == Some(name));
        let Some(Decl::Agent(agent)) = decl else {
            writeln!(output, "`{name}` is not a known agent in this session")?;
            output.flush()?;
            return Ok(());
        };

        // Costed from the session compiled as a turn is, with its imports,
        // so an agent that calls an imported tool gets its estimate.
        let Some(estimate) = session_source::cost_estimate(&self.session, name) else {
            writeln!(output, "no cost estimate available for `{name}`")?;
            output.flush()?;
            return Ok(());
        };

        writeln!(
            output,
            "{}",
            corvid_types::render_cost_tree(&estimate.tree, Some(&agent.constraints))
        )?;
        if !estimate.warnings.is_empty() {
            writeln!(output)?;
            for warning in estimate.warnings {
                match warning.kind {
                    corvid_types::CostWarningKind::UnboundedLoop { message, .. } => {
                        writeln!(output, "warning: {message}")?;
                    }
                }
            }
        }
        output.flush()
    }

    fn cmd_import_trace<W: Write>(&mut self, path: &str, output: &mut W) -> io::Result<()> {
        let path = std::path::Path::new(path);
        let mocks = match trace_import::load_trace(path) {
            Ok(m) => m,
            Err(e) => {
                writeln!(output, "{e}")?;
                output.flush()?;
                return Ok(());
            }
        };

        if mocks.tools.is_empty() && mocks.prompts.is_empty() {
            writeln!(output, "trace contains no tool or prompt calls to import")?;
            output.flush()?;
            return Ok(());
        }

        let result = trace_import::build_import(&mocks);

        // Add generated declarations to the session, written as source.
        let decls = result
            .decls
            .iter()
            .map(|decl| (decl.clone(), trace_import::decl_source(decl)))
            .collect();
        if self.accept_decls(decls, output)?.is_none() {
            return Ok(());
        }

        // Replace the runtime with the one carrying mock handlers.
        self.runtime = result.runtime;

        writeln!(output, "\x1b[1mimported from trace:\x1b[0m")?;
        for name in &result.tool_names {
            let call_count = mocks.tools.get(name).map(|c| c.len()).unwrap_or(0);
            writeln!(output, "  tool \x1b[36m{name}\x1b[0m ({call_count} recorded call(s))")?;
        }
        for name in &result.prompt_names {
            let call_count = mocks.prompts.get(name).map(|c| c.len()).unwrap_or(0);
            writeln!(output, "  prompt \x1b[35m{name}\x1b[0m ({call_count} recorded call(s))")?;
        }
        output.flush()
    }

    fn cmd_import_source<W: Write>(&mut self, rest: &str, output: &mut W) -> io::Result<()> {
        // Parse: `:import "path.cor"` or `:import name from "path.cor"`
        //        optionally with "watching" suffix
        let watching = rest.trim_end().ends_with(" watching")
            || rest.trim_end().ends_with("\" watching");
        let rest_clean = if watching {
            rest.trim_end()
                .strip_suffix(" watching")
                .unwrap_or(rest)
                .trim()
        } else {
            rest.trim()
        };

        let (target_name, path_str) = if let Some(idx) = rest_clean.find(" from ") {
            let name = rest_clean[..idx].trim().to_string();
            let path = rest_clean[idx + 6..].trim().trim_matches('"').to_string();
            (Some(name), path)
        } else {
            let path = rest_clean.trim().trim_matches('"').to_string();
            (None, path)
        };

        let path = std::path::Path::new(&path_str);
        let source = match source_import::parse_source(path) {
            Ok(s) => s,
            Err(e) => {
                writeln!(output, "{e}")?;
                output.flush()?;
                return Ok(());
            }
        };

        if !source.errors.is_empty() {
            writeln!(output, "resolution errors in `{}`:", path.display())?;
            for err in &source.errors {
                writeln!(output, "  {err}")?;
            }
            output.flush()?;
            return Ok(());
        }

        let import_result = if let Some(ref name) = target_name {
            match source_import::import_selective(&source, name) {
                Ok(r) => r,
                Err(e) => {
                    writeln!(output, "{e}")?;
                    output.flush()?;
                    return Ok(());
                }
            }
        } else {
            source_import::import_all(&source)
        };

        if self.accept_decls(import_result.decls, output)?.is_none() {
            return Ok(());
        }

        writeln!(output, "\x1b[1mimported from `{}`:\x1b[0m", path.display())?;
        for name in &import_result.imported_names {
            writeln!(output, "  \x1b[32m{name}\x1b[0m")?;
        }
        if !import_result.dependency_names.is_empty() {
            writeln!(
                output,
                "  \x1b[2m+ {} dependencies: {}\x1b[0m",
                import_result.dependency_names.len(),
                import_result.dependency_names.join(", ")
            )?;
        }

        if watching {
            let watcher = self.watcher.get_or_insert_with(|| {
                file_watch::FileWatchManager::new()
                    .expect("failed to create file watcher")
            });
            match watcher.watch(path) {
                Ok(()) => {
                    writeln!(output, "  \x1b[34mwatching {} for changes\x1b[0m", path.display())?;
                }
                Err(e) => {
                    writeln!(output, "  \x1b[31mfailed to watch: {e}\x1b[0m")?;
                }
            }
        }

        output.flush()
    }

    fn check_hot_reload<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        let changes = match self.watcher.as_mut() {
            Some(w) => w.poll_changes(),
            None => return Ok(()),
        };

        for change in changes {
            let display_path = change.path.display().to_string();
            match source_import::parse_source(&change.path) {
                Ok(source) => {
                    if !source.errors.is_empty() {
                        writeln!(
                            output,
                            "\x1b[33m(hot-reload) `{}` has resolution errors; skipping\x1b[0m",
                            display_path
                        )?;
                        continue;
                    }

                    let result = source_import::import_all(&source);
                    let Some(redefined) = self.accept_decls(result.decls, output)? else {
                        continue;
                    };

                    if !redefined.is_empty() {
                        writeln!(
                            output,
                            "\x1b[34m(hot-reload)\x1b[0m `{}`: redefined {}",
                            display_path,
                            redefined.join(", ")
                        )?;
                    }
                }
                Err(e) => {
                    writeln!(
                        output,
                        "\x1b[33m(hot-reload) `{}`: {e}\x1b[0m",
                        display_path
                    )?;
                }
            }
        }
        output.flush()
    }

    fn cmd_locals<W: Write>(&self, output: &mut W) -> io::Result<()> {
        if self.locals.is_empty() {
            writeln!(output, "(no locals)")?;
        } else {
            for local in &self.locals {
                let carried = if local.source.is_some() { "  (carried as its source)" } else { "" };
                writeln!(output, "  {}: {} = {}{carried}",
                    local.name,
                    local.ty.display_name(),
                    render_value(&local.value),
                )?;
            }
        }
        output.flush()
    }

    /// Keep the turn's locals for the next turn: its parameters and every
    /// binding it made. A local whose type cannot be written as a
    /// parameter is not kept. A function that uses more than built-in
    /// operations (`carried_function`) is carried as its source when the
    /// person bound it to a lambda, and otherwise not kept. What is not
    /// kept is returned with the reason so the person is told. Returns the
    /// expression's value too, when there is one.
    fn commit_turn_locals(
        &mut self,
        program: &CompiledProgram,
        env: &Env,
        result_name: Option<&str>,
        layout: &session_source::Layout,
    ) -> (Option<Value>, Vec<(String, String)>) {
        let agent = program
            .ir
            .agents
            .iter()
            .find(|agent| agent.name == REPL_AGENT_NAME)
            .expect("synthetic repl agent must exist");

        let mut committed = Vec::new();
        let mut seen_names = HashSet::new();

        for param in &agent.params {
            if session_source::is_hidden(&param.name) {
                continue;
            }
            if let Some(value) = env.lookup(param.local_id) {
                seen_names.insert(param.name.clone());
                committed.push(StoredLocal {
                    name: param.name.clone(),
                    ty: param.ty.clone(),
                    ty_source: String::new(),
                    value,
                    source: None,
                });
            }
        }

        // The person's own statements, after the lines that declared the
        // carried functions again.
        let typed = IrBlock {
            stmts: agent.body.stmts.iter().skip(layout.preamble_statements()).cloned().collect(),
            span: agent.body.span,
        };
        let result = collect_turn_locals(&typed, &program.checked, env, result_name, &mut seen_names, &mut committed);
        committed.retain(|local| !session_source::is_hidden(&local.name));

        // A function carried as its source stays unless this turn bound its
        // name again.
        let previous: Vec<StoredLocal> = self.locals.iter().filter(|local| local.source.is_some()).cloned().collect();
        // The lines that declared each earlier carried function again, by
        // the local each bound, so a new function that captured one can
        // take a snapshot of it.
        let mut declared_again = std::collections::HashMap::new();
        for stmt in agent.body.stmts.iter().take(layout.preamble_statements()) {
            if let IrStmt::Let { local_id, name, .. } = stmt {
                if let Some(local) = previous.iter().find(|local| local.name == *name) {
                    declared_again.insert(*local_id, local.clone());
                }
            }
        }

        let symbols = &program.resolved.symbols;
        let modules = program.modules.as_ref();
        let imported = |ty: &corvid_types::ImportedStructType| session_source::imported_type_ref(modules, ty);
        let write_type = |ty: &Type| corvid_types::type_source(ty, symbols, &imported);
        let mut not_kept = Vec::new();
        let mut kept: Vec<StoredLocal> = Vec::new();
        for mut local in committed {
            let reason = match write_type(&local.ty) {
                None if local.ty.mentions(&|ty| matches!(ty, Type::Function { .. })) => {
                    "annotate the lambda's parameters, as in `fn (x: Int) -> x * 2`".to_string()
                }
                None => format!("a `{}` cannot be written as a parameter yet", local.ty.display_name()),
                Some(source) => {
                    local.ty_source = source;
                    match carried_function::why_not_carried(&local.value) {
                        None => {
                            kept.push(local);
                            continue;
                        }
                        Some(reason) => match carried_lambda(&typed, &local, agent, &program.checked, layout, &write_type, &declared_again) {
                            Ok(function) => {
                                local.source = Some(Box::new(function));
                                kept.push(local);
                                continue;
                            }
                            Err(None) => format!("{reason}, and only a function bound to a lambda at the prompt is carried when it does"),
                            Err(Some(why)) => why,
                        },
                    }
                }
            };
            not_kept.push((local.name, reason));
        }
        for local in previous {
            if !kept.iter().any(|kept| kept.name == local.name) && !not_kept.iter().any(|(name, _)| *name == local.name) {
                kept.push(local);
            }
        }
        self.locals = kept;
        (result, not_kept)
    }

    /// The compiler's diagnostics for a turn, each shown in the text it
    /// falls in: the turn's own input, or the earlier declaration.
    fn write_diagnostics<W: Write>(
        &self,
        diagnostics: &[Diagnostic],
        layout: &session_source::Layout,
        output: &mut W,
    ) -> io::Result<()> {
        self.failed_turns.set(self.failed_turns.get() + 1);
        for diagnostic in diagnostics {
            write!(output, "{}", turn_diagnostics::render(diagnostic, layout))?;
        }
        output.flush()
    }

    fn write_resolve_errors<W: Write>(
        &self,
        turn: &ResolvedTurn,
        output: &mut W,
    ) -> io::Result<bool> {
        if turn.resolved.errors.is_empty() {
            return Ok(false);
        }
        self.write_errors(turn.resolved.errors.iter(), output)?;
        Ok(true)
    }

    fn write_errors<W: Write, I, E>(&self, errors: I, output: &mut W) -> io::Result<()>
    where
        I: IntoIterator<Item = E>,
        E: std::fmt::Display,
    {
        self.failed_turns.set(self.failed_turns.get() + 1);
        for error in errors {
            writeln!(output, "{error}")?;
        }
        output.flush()
    }

    fn enter_replay<W: Write>(&mut self, path: &str, output: &mut W) -> io::Result<()> {
        match ReplaySession::load(path) {
            Ok(session) => {
                writeln!(output, "{}", session.summary_line())?;
                output.flush()?;
                self.replay = Some(ReplayState {
                    session,
                    current: None,
                    next: 0,
                });
            }
            Err(error) => {
                writeln!(output, "{error}")?;
                output.flush()?;
            }
        }
        Ok(())
    }

    fn enter_last_replay<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        let Some(trace) = self.last_trace.as_ref() else {
            writeln!(output, "no last run is available to replay")?;
            output.flush()?;
            return Ok(());
        };

        let Some(session) = ReplaySession::from_execution_trace(trace) else {
            writeln!(output, "last run has no replayable boundary events")?;
            output.flush()?;
            return Ok(());
        };

        writeln!(output, "{}", session.summary_line())?;
        output.flush()?;
        self.replay = Some(ReplayState {
            session,
            current: None,
            next: 0,
        });
        Ok(())
    }

    fn step_replay<W: Write>(&mut self, count: usize, output: &mut W) -> io::Result<()> {
        let Some(replay) = self.replay.as_mut() else {
            writeln!(output, "replay mode is not active")?;
            output.flush()?;
            return Ok(());
        };

        if replay.next >= replay.session.steps.len() {
            writeln!(output, "end of replay ({})", replay.session.final_status)?;
            output.flush()?;
            return Ok(());
        }

        let total = replay.session.steps.len();
        for _ in 0..count.max(1) {
            if replay.next >= total {
                break;
            }
            let index = replay.next;
            let step = &replay.session.steps[index];
            writeln!(output, "[step {}/{}] {}", index + 1, total, step.title())?;
            writeln!(output, "{}", step.render())?;
            replay.current = Some(index);
            replay.next += 1;
        }
        if replay.next >= total {
            writeln!(output, "end of replay ({})", replay.session.final_status)?;
        }
        output.flush()
    }

    fn run_replay<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        let remaining = self
            .replay
            .as_ref()
            .map(|replay| replay.session.steps.len().saturating_sub(replay.next))
            .unwrap_or(0);
        self.step_replay(remaining.max(1), output)
    }

    fn show_replay<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        let Some(replay) = self.replay.as_ref() else {
            writeln!(output, "replay mode is not active")?;
            output.flush()?;
            return Ok(());
        };
        match replay.current.and_then(|index| replay.session.steps.get(index)) {
            Some(step) => {
                writeln!(output, "{}", step.render())?;
            }
            None => {
                writeln!(output, "replay is loaded but no step has been shown yet")?;
            }
        }
        output.flush()
    }

    fn where_replay<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        let Some(replay) = self.replay.as_ref() else {
            writeln!(output, "replay mode is not active")?;
            output.flush()?;
            return Ok(());
        };
        let current = replay.current.map(|index| index + 1).unwrap_or(0);
        writeln!(
            output,
            "replay position: {}/{}",
            current,
            replay.session.steps.len()
        )?;
        output.flush()
    }

    fn quit_replay<W: Write>(&mut self, output: &mut W) -> io::Result<()> {
        if self.replay.take().is_some() {
            writeln!(output, "left replay mode")?;
        } else {
            writeln!(output, "replay mode is not active")?;
        }
        output.flush()
    }
}

fn display_type_rich(ty: &Type, symbols: &corvid_resolve::SymbolTable) -> String {
    match ty {
        Type::Struct(def_id) => {
            let entry = symbols.get(*def_id);
            entry.name.clone()
        }
        other => other.display_name(),
    }
}

fn format_confidence_gate(gate: &corvid_vm::ConfidenceGateStep) -> String {
    let status = if gate.triggered { "triggered" } else { "clear" };
    format!(
        " gate={:.3}/{:.3}:{status}",
        gate.actual.clamp(0.0, 1.0),
        gate.threshold.clamp(0.0, 1.0)
    )
}

fn append_confidence_gate_reason(line: &mut String, gate: &corvid_vm::ConfidenceGateStep) {
    if gate.triggered {
        line.push_str(&format!(
            "; confidence gate triggered because {:.3} < {:.3}",
            gate.actual.clamp(0.0, 1.0),
            gate.threshold.clamp(0.0, 1.0)
        ));
    } else {
        line.push_str(&format!(
            "; confidence gate stayed clear because {:.3} >= {:.3}",
            gate.actual.clamp(0.0, 1.0),
            gate.threshold.clamp(0.0, 1.0)
        ));
    }
}

fn format_dimension_value(value: &corvid_ast::DimensionValue) -> String {
    match value {
        corvid_ast::DimensionValue::Bool(value) => value.to_string(),
        corvid_ast::DimensionValue::Name(value) => value.clone(),
        corvid_ast::DimensionValue::Cost(value) => format!("${value:.4}"),
        corvid_ast::DimensionValue::Number(value) => format!("{value}"),
        corvid_ast::DimensionValue::Streaming { backpressure } => {
            format!("streaming({})", backpressure.label())
        }
        corvid_ast::DimensionValue::ConfidenceGated {
            threshold,
            above,
            below,
        } => {
            format!("autonomous_if_confident({threshold:.3}, above={above}, below={below})")
        }
    }
}

fn format_typeref(ty: &corvid_ast::TypeRef) -> String {
    ty.source_text()
}

/// `local` as a function carried by its source: the lambda the person
/// bound it to in this turn, with the values its body reads. `Err(None)`
/// when it was not bound to a lambda at the prompt; `Err(Some(reason))`
/// when it was, but cannot be carried yet.
fn carried_lambda(
    typed: &IrBlock,
    local: &StoredLocal,
    agent: &corvid_ir::IrAgent,
    checked: &Checked,
    layout: &session_source::Layout,
    write_type: &dyn Fn(&Type) -> Option<String>,
    declared_again: &std::collections::HashMap<corvid_resolve::LocalId, StoredLocal>,
) -> Result<CarriedLambda, Option<String>> {
    let Value::Closure(closure) = &local.value else { return Err(None) };
    let lambda_expr = typed
        .stmts
        .iter()
        .rev()
        .find_map(|stmt| match stmt {
            IrStmt::Let { name, value, .. } if *name == local.name && matches!(value.kind, corvid_ir::IrExprKind::Lambda { .. }) => Some(value),
            _ => None,
        })
        .ok_or(None)?;
    let lambda = layout.text.get(lambda_expr.span.start..lambda_expr.span.end).ok_or(None)?;
    if lambda.contains('\n') {
        return Err(Some("a function carried as its source must be written on one line".into()));
    }
    let mut names = std::collections::HashMap::new();
    for param in &agent.params {
        names.insert(param.local_id, (param.name.clone(), param.ty.clone()));
    }
    for stmt in &agent.body.stmts {
        if let IrStmt::Let { local_id, name, ty, .. } = stmt {
            names.insert(*local_id, (name.clone(), ty.clone()));
        }
    }
    let mut captures = Vec::new();
    let mut uses = Vec::new();
    let mut renames = Vec::new();
    for (local_id, value) in carried_function::captured(closure) {
        let Some((name, ty)) = names.get(&local_id).cloned() else {
            return Err(Some("it captures a value the REPL cannot name".into()));
        };
        // A function carried as its source that this one calls: an earlier
        // turn's, declared again at the top of this turn. (A turn is one
        // statement, so no function this turn made can be captured.)
        if let Some(mut used) = declared_again.get(&local_id).cloned() {
            let hidden = snapshot_name(&name);
            renames.push((local_id, name.clone(), hidden.clone()));
            used.name = hidden;
            uses.push(used);
            continue;
        }
        let ty = checked.local_types.get(&local_id).cloned().unwrap_or(ty);
        if session_source::is_hidden(&name) {
            return Err(Some(format!("it captures `{name}`, a name the REPL keeps for itself")));
        }
        if let Some(reason) = carried_function::why_not_carried(&value) {
            return Err(Some(format!("it captures `{name}`: {reason}")));
        }
        let Some(ty_source) = write_type(&ty) else {
            return Err(Some(format!("it captures `{name}`, a `{}` that cannot be written as a parameter yet", ty.display_name())));
        };
        captures.push(StoredLocal { name, ty, ty_source, value, source: None });
    }
    let written = lambda.to_string();
    let (lambda, renames) = rename_uses(lambda, lambda_expr, &renames)?;
    Ok(CarriedLambda { lambda, written, renames, captures, uses })
}

/// `lambda`'s text with each read or call of a used function renamed to
/// its snapshot's hidden name, found by the local it reads, so a string or
/// another name that merely spells the same word is left alone.
fn rename_uses(
    lambda: &str,
    lambda_expr: &corvid_ir::IrExpr,
    renames: &[(corvid_resolve::LocalId, String, String)],
) -> Result<(String, Vec<(usize, usize, usize)>), Option<String>> {
    let mut places = Vec::new();
    corvid_ir::for_each_subexpr(lambda_expr, &mut |expr| {
        let read = match &expr.kind {
            corvid_ir::IrExprKind::Local { local_id, .. } => Some(*local_id),
            corvid_ir::IrExprKind::Call { kind: corvid_ir::IrCallKind::ClosureLocal { local_id, .. }, .. } => Some(*local_id),
            _ => None,
        };
        if let Some((_, name, hidden)) = read.and_then(|read| renames.iter().find(|(local_id, _, _)| *local_id == read)) {
            places.push((expr.span.start - lambda_expr.span.start, name.clone(), hidden.clone()));
        }
    });
    places.sort_by(|a, b| b.0.cmp(&a.0));
    places.dedup_by_key(|place| place.0);
    // Renamed from the end, so each earlier start still holds.
    let mut text = lambda.to_string();
    for (start, name, hidden) in &places {
        if text.get(*start..start + name.len()) != Some(name.as_str()) {
            return Err(Some(format!("it calls `{name}` in a way the REPL cannot carry yet")));
        }
        text.replace_range(*start..start + name.len(), hidden);
    }
    // Where each rename sits in the renamed text, first to last.
    let mut shift = 0;
    let mut renames = Vec::new();
    for (start, name, hidden) in places.iter().rev() {
        renames.push((start + shift, hidden.len(), name.len()));
        shift += hidden.len() - name.len();
    }
    Ok((text, renames))
}

fn collect_turn_locals(
    block: &IrBlock,
    checked: &Checked,
    env: &Env,
    result_name: Option<&str>,
    seen_names: &mut HashSet<String>,
    committed: &mut Vec<StoredLocal>,
) -> Option<Value> {
    let mut result = None;

    for stmt in &block.stmts {
        match stmt {
            IrStmt::Let {
                local_id,
                name,
                ty,
                ..
            } => {
                if Some(name.as_str()) == result_name {
                    result = env.lookup(*local_id);
                    continue;
                }
                if seen_names.insert(name.clone()) {
                    if let Some(value) = env.lookup(*local_id) {
                        committed.push(StoredLocal {
                            name: name.clone(),
                            ty: ty.clone(),
                            ty_source: String::new(),
                            value,
                            source: None,
                        });
                    }
                }
            }
            IrStmt::If {
                then_block,
                else_block,
                ..
            } => {
                result = result.or_else(|| {
                    collect_turn_locals(
                        then_block,
                        checked,
                        env,
                        result_name,
                        seen_names,
                        committed,
                    )
                });
                if let Some(block) = else_block {
                    result = result.or_else(|| {
                        collect_turn_locals(
                            block,
                            checked,
                            env,
                            result_name,
                            seen_names,
                            committed,
                        )
                    });
                }
            }
            IrStmt::For {
                var_local,
                var_name,
                body,
                ..
            } => {
                if Some(var_name.as_str()) != result_name && seen_names.insert(var_name.clone()) {
                    if let Some(value) = env.lookup(*var_local) {
                        let ty = checked
                            .local_types
                            .get(var_local)
                            .cloned()
                            .unwrap_or(Type::Unknown);
                        committed.push(StoredLocal {
                            name: var_name.clone(),
                            ty,
                            ty_source: String::new(),
                            value,
                            source: None,
                        });
                    }
                }
                result = result.or_else(|| {
                    collect_turn_locals(
                        body,
                        checked,
                        env,
                        result_name,
                        seen_names,
                        committed,
                    )
                });
            }
            _ => {}
        }
    }

    result
}

/// The name a declaration holds its place in the session by, so a later
/// one of the same name replaces it. An `effect` or `model` is named
/// too, though name resolution does not list them.
fn session_key(decl: &Decl) -> Option<String> {
    match decl {
        Decl::Effect(effect) => Some(format!("effect {}", effect.name.name)),
        Decl::Model(model) => Some(format!("model {}", model.name.name)),
        _ => corvid_resolve::decl_name(decl).map(str::to_string),
    }
}

/// Whether a turn ends with its first line: true for a one-line turn, and
/// false for a block whose head line ends with `:` (it runs to a blank
/// line). Leading `@` annotation lines belong to the declaration below
/// them, so the head is the first line that is not an annotation; until
/// that line arrives the turn is still open.
fn is_single_line_turn(source: &str) -> bool {
    match source.lines().find(|line| !line.trim_start().starts_with('@')) {
        Some(head) => !head.trim_end().ends_with(':'),
        None => false,
    }
}

fn history_path() -> io::Result<PathBuf> {
    let path = if cfg!(windows) {
        let appdata = std::env::var_os("APPDATA")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not set"))?;
        history_path_from_vars(Some(PathBuf::from(appdata)), None, None)
    } else if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        history_path_from_vars(None, Some(PathBuf::from(data_home)), None)
    } else {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
        history_path_from_vars(None, None, Some(PathBuf::from(home)))
    };
    Ok(path)
}

fn history_path_from_vars(
    appdata: Option<PathBuf>,
    xdg_data_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    if let Some(appdata) = appdata {
        return appdata.join("corvid").join(HISTORY_FILE);
    }
    if let Some(data_home) = xdg_data_home {
        return data_home.join("corvid").join(HISTORY_FILE);
    }
    home.expect("home must be present")
        .join(".local")
        .join("share")
        .join("corvid")
        .join(HISTORY_FILE)
}

fn ensure_parent_dir(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::Repl;
    use super::{ensure_parent_dir, history_path_from_vars};
    use std::io::Cursor;

    #[test]
    fn persists_values_across_turns() {
        let input = Cursor::new(
            "\
type Point:\n\
    x: Int\n\
    y: Int\n\
\n\
p = Point(1, 2)\n\
p.x\n",
        );
        let mut output = Vec::new();
        Repl::run(input, &mut output).expect("repl run succeeds");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("2"), "missing expression result in: {text}");
    }

    #[test]
    fn prints_result_values_with_type_aware_display() {
        let input = Cursor::new("Ok(Some(\"hi\"))\n");
        let mut output = Vec::new();
        Repl::run(input, &mut output).expect("repl run succeeds");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("Ok(Some(\"hi\"))"), "unexpected output: {text}");
    }

    #[test]
    fn history_path_prefers_xdg_on_unix() {
        if cfg!(windows) {
            return;
        }
        let path = history_path_from_vars(
            None,
            Some("C:/tmp/xdg-home".into()),
            Some("C:/tmp/home".into()),
        );
        assert!(path.ends_with("corvid/history"), "unexpected history path: {}", path.display());
    }

    #[test]
    fn ensure_parent_dir_creates_directory_tree() {
        let temp = std::env::temp_dir()
            .join(format!("corvid-repl-test-{}", std::process::id()))
            .join("nested")
            .join("history");
        if let Some(parent) = temp.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
        ensure_parent_dir(&temp).expect("create parent dir");
        assert!(temp.parent().expect("parent").exists());
        if let Some(parent) = temp.parent() {
            let _ = std::fs::remove_dir_all(parent);
        }
    }

    #[test]
    fn cost_command_renders_cost_tree() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source(
            "effect search_effect:\n    cost: $0.001\n    tokens: 12\n    latency_ms: 100\n",
            &mut output,
            false,
        )
        .expect("effect decl");
        repl.process_source(
            "effect plan_effect:\n    cost: $0.030\n    tokens: 835\n    latency_ms: 1100\n",
            &mut output,
            false,
        )
        .expect("effect decl");
        repl.process_source(
            "tool search(query: String) -> String uses search_effect",
            &mut output,
            false,
        )
        .expect("tool decl");
        repl.process_source(
            "prompt generate_plan(results: String) -> String uses plan_effect:\n    \"Plan.\"\n",
            &mut output,
            false,
        )
        .expect("prompt decl");
        repl.process_source(
            "@budget($1.00, tokens: 10000, latency: 5s)\nagent planner(query: String) -> String:\n    results = search(query)\n    plan = generate_plan(results)\n    return plan\n",
            &mut output,
            false,
        )
        .expect("agent decl");
        repl.process_source(":cost planner", &mut output, false)
            .expect("cost command");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("planner"), "unexpected output: {text}");
        assert!(text.contains("search"), "unexpected output: {text}");
        assert!(text.contains("generate_plan"), "unexpected output: {text}");
        assert!(text.contains("tokens"), "unexpected output: {text}");
    }

    #[test]
    fn why_explains_deterministic_local_runs() {
        let input = Cursor::new("1 + 1\n:why\n");
        let mut output = Vec::new();
        Repl::run(input, &mut output).expect("repl run succeeds");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(
            text.contains("deterministic local computation"),
            "unexpected output: {text}"
        );
    }

    #[test]
    fn why_reports_agent_boundaries_from_last_run() {
        let input = Cursor::new(
            "agent inc(x: Int) -> Int:\n    return x + 1\n\ninc(41)\n:why\n",
        );
        let mut output = Vec::new();
        Repl::run(input, &mut output).expect("repl run succeeds");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("42"), "unexpected output: {text}");
        assert!(text.contains("agent `inc` was called"), "unexpected output: {text}");
        assert!(text.contains("confidence"), "unexpected output: {text}");
    }

    #[test]
    fn replay_last_replays_last_repl_boundary_trace() {
        let input = Cursor::new(
            "agent inc(x: Int) -> Int:\n    return x + 1\n\ninc(1)\n:replay last\n:run\n:q\n",
        );
        let mut output = Vec::new();
        Repl::run(input, &mut output).expect("repl run succeeds");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("2"), "unexpected output: {text}");
        assert!(text.contains("loaded replay `<last-run>`"), "unexpected output: {text}");
        assert!(text.contains("run start: inc"), "unexpected output: {text}");
        assert!(text.contains("run complete"), "unexpected output: {text}");
        assert!(text.contains("left replay mode"), "unexpected output: {text}");
    }

    #[test]
    fn a_turn_that_does_not_compile_is_counted_and_leaves_the_session_as_it_was() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source("fn one() -> Int:
    return 1
", &mut output, false).unwrap();
        repl.process_source("fn two() -> Int:
    return missing
", &mut output, false).unwrap();
        assert_eq!(repl.failed_turns.get(), 1);
        repl.process_source("one()", &mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("undefined name"), "{text}");
        assert!(text.trim_end().ends_with('1'), "{text}");
        assert!(!repl.session.text_with(None).contains("fn two"));
    }

    #[test]
    fn an_error_in_a_later_turn_is_shown_at_the_turns_own_line() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source("fn one() -> Int:\n    return 1\n", &mut output, false).unwrap();
        repl.process_source("x = one()", &mut output, false).unwrap();
        repl.process_source("if x > 0:\n    y = x + missing\n", &mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("<input>:2:13"), "{text}");
        assert!(text.contains("y = x + missing"), "{text}");
        assert!(!text.contains("repl_session"), "{text}");
        assert!(!text.contains("__repl"), "{text}");
    }

    #[test]
    fn an_error_a_redefinition_causes_elsewhere_names_that_declaration() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source("fn a() -> Int:\n    return 1\n", &mut output, false).unwrap();
        repl.process_source("fn b() -> Int:\n    return a() + 1\n", &mut output, false).unwrap();
        repl.process_source("fn a() -> String:\n    return \"one\"\n", &mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("<earlier `b`>"), "{text}");
        assert!(text.contains("a() + 1"), "{text}");
        // The redefinition did not compile, so the session keeps the old `a`.
        assert!(repl.session.text_with(None).contains("fn a() -> Int"));
    }

    #[test]
    fn a_standard_library_import_reaches_later_turns() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        for turn in [
            "import \"std:json\" use json_parse, json_get_int",
            "agent id_of(text: String) -> Result<Int, String>:
    parsed = json_parse(text)?
    return json_get_int(parsed, \"id\")
",
            "id_of(\"{\\\"id\\\": 7}\")",
        ] {
            repl.process_source(turn, &mut output, false).unwrap();
        }
        let text = String::from_utf8(output).unwrap();
        assert_eq!(repl.failed_turns.get(), 0, "{text}");
        assert!(text.contains("Ok(7)"), "{text}");
    }

    #[test]
    fn locals_carry_into_the_next_turn_with_their_written_types() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source("x = 41", &mut output, false).unwrap();
        repl.process_source("y = x + 1", &mut output, false).unwrap();
        repl.process_source("y", &mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.trim_end().ends_with("42"), "{text}");
        assert_eq!(repl.locals.iter().map(|l| l.ty_source.as_str()).collect::<Vec<_>>(), ["Int", "Int"]);
    }

    fn turns(lines: &[&str]) -> (Repl, String) {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        for line in lines {
            repl.process_source(line, &mut output, false).unwrap();
        }
        (repl, String::from_utf8(output).unwrap())
    }

    #[test]
    fn a_lambda_bound_at_the_prompt_is_called_on_a_later_turn() {
        let (repl, text) = turns(&["step = 10", "add_step = fn (x: Int) -> x + step", "add_step(32)"]);
        assert!(text.trim_end().ends_with("42"), "{text}");
        assert!(!text.contains("not kept"), "{text}");
        let kept = repl.locals.iter().find(|l| l.name == "add_step").expect("kept");
        assert_eq!(kept.ty_source, "(Int) -> Int");
    }

    #[test]
    fn a_function_built_from_a_carried_function_is_carried_too() {
        let (_, text) = turns(&[
            "double = fn (x: Int) -> x * 2",
            "twice = fn (x: Int) -> double(double(x))",
            "[1, 2].map(twice)",
        ]);
        assert!(text.trim_end().ends_with("[4, 8]"), "{text}");
    }

    /// A function that calls a declaration is carried as its source and
    /// declared again in each later turn, so that turn checks its calls.
    #[test]
    fn a_lambda_that_calls_a_declaration_is_carried_as_its_source() {
        let (repl, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "welcome = fn (name: String) -> greet(name) + \"!\"",
            "welcome(\"ada\")",
        ]);
        assert!(text.trim_end().ends_with("\"hello ada!\""), "{text}");
        assert!(!text.contains("not kept"), "{text}");
        let kept = repl.locals.iter().find(|l| l.name == "welcome").expect("kept");
        assert_eq!(kept.source.as_ref().map(|s| s.lambda.as_str()), Some("fn (name: String) -> greet(name) + \"!\""));
    }

    /// A carried function sees the values it captured when it was made,
    /// as one passed along as a value would.
    #[test]
    fn a_carried_function_keeps_the_values_it_captured() {
        let (_, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "mark = \"!\"",
            "welcome = fn (name: String) -> greet(name) + mark",
            "mark = \"?\"",
            "welcome(\"ada\")",
        ]);
        assert!(text.trim_end().ends_with("\"hello ada!\""), "{text}");
    }

    /// A function that calls a function carried as its source is carried
    /// too, with a snapshot of the one it calls under a hidden name.
    #[test]
    fn a_function_that_calls_a_carried_function_is_carried() {
        let greet = "agent greet(name: String) -> String:
    return \"hello \" + name
";
        let (repl, text) = turns(&[
            greet,
            "welcome = fn (name: String) -> greet(name) + \"!\"",
            "twice = fn (name: String) -> welcome(welcome(name))",
            "twice(\"ada\")",
        ]);
        assert!(text.trim_end().ends_with("\"hello hello ada!!\""), "{text}");
        assert!(!text.contains("not kept"), "{text}");
        let twice = repl.locals.iter().find(|l| l.name == "twice").and_then(|l| l.source.as_ref()).expect("carried as its source");
        assert_eq!(twice.uses.len(), 1);
        assert!(twice.lambda.contains(&twice.uses[0].name) && !twice.lambda.contains("-> welcome("), "{}", twice.lambda);
    }

    /// A function keeps the carried function it called when it was made,
    /// with that function's own captured values, even after the name is
    /// bound to another function, as a closure passed along would.
    #[test]
    fn a_carried_function_keeps_the_function_it_used() {
        let (_, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "mark = \"!\"",
            "welcome = fn (name: String) -> greet(name) + mark",
            "twice = fn (name: String) -> welcome(welcome(name))",
            "welcome = fn (name: String) -> greet(name) + \"?\"",
            "mark = \"#\"",
            "twice(\"ada\")",
            "welcome(\"ada\")",
        ]);
        assert!(text.contains("\"hello hello ada!!\""), "{text}");
        assert!(text.trim_end().ends_with("\"hello ada?\""), "{text}");
    }

    /// The function a carried function uses is checked in each later turn
    /// too: a tool it reaches that has become `dangerous` refuses the turn.
    #[test]
    fn a_used_carried_function_is_still_checked() {
        let (_, text) = turns(&[
            "tool refund(id: String) -> String",
            "pay = fn (id: String) -> refund(id)",
            "pay_twice = fn (id: String) -> pay(pay(id))",
            "tool refund(id: String) -> String dangerous",
            "pay_twice(\"r1\")",
        ]);
        assert!(text.contains("E0101"), "{text}");
        assert!(text.contains("<carried `pay`, as `pay_twice` uses it>") && !text.contains("__repl_"), "{text}");
    }

    /// Binding the name again replaces the carried function.
    #[test]
    fn binding_the_name_again_replaces_a_carried_function() {
        let (repl, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "welcome = fn (name: String) -> greet(name)",
            "welcome = fn (name: String) -> name + \"?\"",
            "welcome(\"ada\")",
        ]);
        assert!(text.trim_end().ends_with("\"ada?\""), "{text}");
        assert!(repl.locals.iter().find(|l| l.name == "welcome").is_some_and(|l| l.source.is_none()));
    }

    /// The carried function is checked against the session as it is now:
    /// a declaration it calls that changed is an error shown in the
    /// carried function's own text.
    #[test]
    fn a_carried_function_is_checked_against_the_declarations_it_calls_now() {
        let (_, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "welcome = fn (name: String) -> greet(name)",
            "agent greet(count: Int) -> String:
    return count.to_string()
",
            "welcome(\"ada\")",
        ]);
        assert!(text.contains("<carried `welcome`>"), "{text}");
    }

    /// A later turn checks the carried function's calls itself: a tool it
    /// calls that has since become `dangerous` needs an approval the
    /// function cannot hold, and the turn is refused in the function's text
    /// instead of running the call unchecked.
    #[test]
    fn a_carried_function_cannot_reach_a_tool_that_now_needs_approval() {
        let (_, text) = turns(&[
            "tool refund(id: String) -> String",
            "pay = fn (id: String) -> refund(id)",
            "tool refund(id: String) -> String dangerous",
            "pay(\"r1\")",
        ]);
        assert!(text.contains("E0101") && text.contains("<carried `pay`>"), "{text}");
    }

    /// A function reached any other way than a lambda at the prompt, that
    /// calls a declaration, is still not kept, and says why.
    #[test]
    fn a_function_that_calls_a_declaration_and_is_not_a_lambda_binding_is_not_kept() {
        let (repl, text) = turns(&[
            "agent greet(name: String) -> String:
    return \"hello \" + name
",
            "both = [fn (name: String) -> greet(name)]",
        ]);
        assert!(text.contains("`both` is not kept for later turns: it calls `greet`, and only a function bound to a lambda at the prompt is carried when it does"), "{text}");
        assert!(repl.locals.iter().all(|l| l.name != "both"));
    }

    #[test]
    fn a_lambda_capturing_a_function_that_calls_a_declaration_is_not_carried() {
        let (repl, text) = turns(&[
            "fn shout(s: String) -> String:\n    return s + \"!\"\n",
            "with_echo = fn (f: (String) -> String) -> fn (s: String) -> f(s) + s",
            "both = with_echo(fn (s: String) -> shout(s))",
        ]);
        assert!(text.contains("`both` is not kept for later turns: it calls `shout`"), "{text}");
        assert!(repl.locals.iter().all(|l| l.name != "both"));
        assert!(repl.locals.iter().any(|l| l.name == "with_echo"), "a function that calls only its parameter is kept: {text}");
    }

    #[test]
    fn a_lambda_with_unannotated_parameters_asks_for_annotations() {
        let (_, text) = turns(&["double = fn (x) -> x * 2"]);
        assert!(text.contains("`double` is not kept for later turns: annotate the lambda's parameters"), "{text}");
    }

    #[test]
    fn scratch_summarizes_ai_session_surface() {
        let mut repl = Repl::new().expect("repl init");
        let mut output = Vec::new();
        repl.process_source(
            "effect search_effect:\n    cost: $0.001\n    tokens: 12\n    latency_ms: 100\n",
            &mut output,
            false,
        )
        .expect("effect decl");
        repl.process_source(
            "tool search(query: String) -> String uses search_effect",
            &mut output,
            false,
        )
        .expect("tool decl");
        repl.process_source(
            "agent lookup(query: String) -> String:\n    return search(query)\n",
            &mut output,
            false,
        )
        .expect("agent decl");
        repl.process_source(":scratch lookup", &mut output, false)
            .expect("scratch command");
        let text = String::from_utf8(output).expect("valid utf8");
        assert!(text.contains("AI scratchpad"), "unexpected output: {text}");
        assert!(text.contains("tools: search"), "unexpected output: {text}");
        assert!(text.contains("agent: lookup"), "unexpected output: {text}");
        assert!(text.contains("effects:"), "unexpected output: {text}");
        assert!(text.contains("cost:"), "unexpected output: {text}");
    }
}

