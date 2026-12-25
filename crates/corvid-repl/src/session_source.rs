//! The REPL session kept as source text and compiled as one file.
//!
//! Each accepted declaration is kept as the text it was written in: the
//! turn the person typed, or the part of the file or trace it came from.
//! A turn compiles the whole session through the driver's file pipeline
//! at a path in the working directory, so imports resolve as they would
//! in a file there, and every span belongs to one file. An expression or
//! statement turn runs in a turn agent written into the same text, whose
//! parameters carry the locals of earlier turns.

use std::path::PathBuf;

use corvid_ast::{Ident, Span, TypeRef};
use corvid_driver::{compile_program_at_path, load_corvid_config_for, CompiledProgram, Diagnostic};
use corvid_resolve::ModuleResolution;
use corvid_types::ImportedStructType;

/// The name the session compiles under, in the working directory. It
/// names where the session's relative imports resolve from; nothing is
/// written there.
pub(crate) const SESSION_FILE_NAME: &str = "repl_session.cor";
pub(crate) const TURN_AGENT_NAME: &str = "__repl_turn__";
pub(crate) const TURN_VALUE_NAME: &str = "__repl_value";

#[derive(Debug, Clone, Default)]
pub(crate) struct SessionSource {
    entries: Vec<Entry>,
}

#[derive(Debug, Clone)]
struct Entry {
    name: Option<String>,
    import: bool,
    text: String,
}

impl SessionSource {
    /// The session with one more declaration. A declaration whose name
    /// the session already holds replaces that declaration's text, as
    /// editing the file would; the flag says whether it did. An import
    /// already in the session, word for word, is not added twice. The
    /// index names the new declaration for [`SessionSource::layout`].
    pub(crate) fn with_decl(&self, name: Option<&str>, import: bool, text: &str) -> (Self, bool, usize) {
        let text = text.trim_end().to_string();
        let existing = self.entries.iter().position(|entry| match (name, &entry.name) {
            (Some(name), Some(held)) => name == held && entry.import == import,
            (None, None) => import && entry.import && entry.text == text,
            _ => false,
        });
        let mut next = self.clone();
        let entry = Entry {
            name: name.map(str::to_string),
            import,
            text,
        };
        let index = match existing {
            Some(index) => {
                next.entries[index] = entry;
                index
            }
            None => {
                next.entries.push(entry);
                next.entries.len() - 1
            }
        };
        (next, existing.is_some(), index)
    }

    /// The session as one file: its imports first, then its other
    /// declarations in the order they were accepted, then `turn_agent`.
    /// `typed` is the declaration the person just typed, whose errors are
    /// shown against their own input.
    pub(crate) fn layout(&self, turn_agent: Option<&TurnAgent>, typed: Option<usize>) -> Layout {
        let imports = self.entries.iter().enumerate().filter(|(_, entry)| entry.import);
        let rest = self.entries.iter().enumerate().filter(|(_, entry)| !entry.import);
        let mut text = String::new();
        let mut pieces = Vec::new();
        for (index, entry) in imports.chain(rest) {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            let label = match (Some(index) == typed, &entry.name) {
                (true, _) => INPUT_LABEL.to_string(),
                (false, Some(name)) => format!("<earlier `{}`>", shown_name(name)),
                (false, None) => "<earlier declaration>".to_string(),
            };
            pieces.push(Piece {
                start: text.len(),
                label,
                written: entry.text.clone(),
                lines: None,
                renames: Vec::new(),
            });
            text.push_str(&entry.text);
        }
        if let Some(agent) = turn_agent {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            pieces.push(Piece {
                start: text.len(),
                label: INPUT_LABEL.to_string(),
                written: agent.input.clone(),
                lines: Some(agent.lines.clone()),
                renames: Vec::new(),
            });
            for (label, written, line, renames) in &agent.carried {
                pieces.push(Piece {
                    start: text.len(),
                    label: label.clone(),
                    written: written.clone(),
                    lines: Some(vec![line.clone()]),
                    renames: renames.clone(),
                });
            }
            text.push_str(&agent.text);
        }
        text.push('\n');
        Layout { text, pieces, preamble_statements: 0 }
    }

    /// [`SessionSource::layout`]'s text alone.
    #[cfg(test)]
    pub(crate) fn text_with(&self, turn_agent: Option<&TurnAgent>) -> String {
        self.layout(turn_agent, None).text
    }
}

/// A session key as a person wrote the name: `effect search` is `search`.
pub(crate) fn shown_name(key: &str) -> &str {
    key.strip_prefix("effect ")
        .or_else(|| key.strip_prefix("model "))
        .unwrap_or(key)
}

/// What an error in the person's own input is shown under.
pub(crate) const INPUT_LABEL: &str = "<input>";

/// The session's file, and where each part of it was written.
pub(crate) struct Layout {
    pub(crate) text: String,
    pieces: Vec<Piece>,
    /// How many of the turn agent's statements re-declare carried
    /// functions ahead of the person's input.
    preamble_statements: usize,
}

struct Piece {
    /// Where the piece starts in the session's file.
    start: usize,
    /// What it is shown under: `<input>`, or the earlier declaration.
    label: String,
    /// The text as it was written, which its errors are shown against.
    written: String,
    /// For the turn agent, which of its lines came from the input; a
    /// declaration is in the file exactly as written.
    lines: Option<Vec<LineMap>>,
    /// For a carried function's line: each name the REPL renamed in it, as
    /// its start, the length written and the length typed.
    renames: Vec<(usize, usize, usize)>,
}

/// One line of the turn agent that came from the person's input.
#[derive(Debug, Clone)]
struct LineMap {
    /// Where the line starts in the turn agent's text.
    agent_start: usize,
    /// The words the REPL wrote before the input on this line.
    prefix: usize,
    /// Where the line starts in the input.
    input_start: usize,
    len: usize,
}

impl Layout {
    /// This layout, noting that its turn agent starts with `statements`
    /// re-declaring carried functions.
    pub(crate) fn with_preamble(self, statements: usize) -> Self {
        Self { preamble_statements: statements, ..self }
    }

    /// How many of the turn agent's statements re-declare carried
    /// functions ahead of the person's input.
    pub(crate) fn preamble_statements(&self) -> usize {
        self.preamble_statements
    }

    /// Where `offset` of the session's file was written: the label, the
    /// text, and the offset in that text. `None` for a part the REPL wrote
    /// itself (the turn agent's head and its last line).
    pub(crate) fn place(&self, offset: usize) -> Option<(&str, &str, usize)> {
        // The turn agent is several pieces from one start: the input and
        // each carried function's line. The last piece that holds the
        // offset is where it was written.
        self.pieces.iter().rev().filter(|piece| piece.start <= offset).find_map(|piece| piece.locate(offset))
    }
}

impl Piece {
    /// Where `offset` falls in this piece's written text, if it does.
    fn locate(&self, offset: usize) -> Option<(&str, &str, usize)> {
        let piece = self;
        let local = offset - piece.start;
        match &piece.lines {
            None => (local <= piece.written.len()).then_some((piece.label.as_str(), piece.written.as_str(), local)),
            Some(lines) => {
                let line = lines
                    .iter()
                    .find(|line| line.agent_start <= local && local <= line.agent_start + line.prefix + line.len)?;
                let column = typed_column(local.saturating_sub(line.agent_start + line.prefix), &piece.renames);
                Some((piece.label.as_str(), piece.written.as_str(), line.input_start + column))
            }
        }
    }
}

/// A column of a carried line as written, in the text the person typed:
/// each rename before it is undone, and a column inside one falls on the
/// typed name.
fn typed_column(column: usize, renames: &[(usize, usize, usize)]) -> usize {
    let mut shift = 0;
    for &(start, written, typed) in renames {
        if column >= start + written {
            shift += written - typed;
        } else if column > start {
            return start + (column - start).min(typed) - shift;
        }
    }
    column - shift
}

/// Where the session compiles from: a file name in the working directory.
pub(crate) fn session_path() -> PathBuf {
    std::env::current_dir().unwrap_or_default().join(SESSION_FILE_NAME)
}

/// Compile `source` as the session's file, with the `corvid.toml` a file
/// in the working directory would use.
pub(crate) fn compile(source: &str) -> Result<CompiledProgram, Vec<Diagnostic>> {
    let path = session_path();
    let config = config();
    compile_program_at_path(source, &path, config.as_ref())
}

/// The `corvid.toml` the session is compiled with.
pub(crate) fn config() -> Option<corvid_types::CorvidConfig> {
    load_corvid_config_for(&session_path())
}

/// The effects agent `name` composes, from the session compiled as a turn
/// is, with the effects of the tools it calls in imported modules, as the
/// checker holds its constraints. `None` when the session does not compile
/// or has no such agent.
pub(crate) fn agent_effects(session: &SessionSource, name: &str) -> Option<corvid_types::AgentEffectSummary> {
    let program = compile(&session.layout(None, None).text).ok()?;
    let config = config();
    let registry = corvid_types::effect_registry_for(&program.file, program.modules.as_ref(), config.as_ref());
    let imports = program.modules.as_ref().map(|modules| corvid_types::CostImports::for_root(modules, config.as_ref()));
    corvid_types::effects::analyze_effects_with_imports(&program.file, &program.resolved, &registry, imports.as_ref(), &program.checked.method_calls)
        .into_iter()
        .find(|summary| summary.agent_name == name)
}

/// The worst-case cost of agent `name`, from the session's declarations
/// compiled as a turn is, through the driver: with the checker's types, the
/// effects of its imports and the imported modules themselves, so a call
/// into an imported tool is costed in its module, as `@budget` costs it.
/// `None` when the session does not compile or has no such agent.
pub(crate) fn cost_estimate(session: &SessionSource, name: &str) -> Option<corvid_types::CostEstimate> {
    let program = compile(&session.layout(None, None).text).ok()?;
    let config = config();
    let registry = corvid_types::effect_registry_for(&program.file, program.modules.as_ref(), config.as_ref());
    let imports = program.modules.as_ref().map(|modules| corvid_types::CostImports::for_root(modules, config.as_ref()));
    corvid_types::compute_worst_case_cost_with_types(&program.file, &program.resolved, &registry, name, &program.checked.types, &program.checked.method_calls, imports.as_ref())
}

/// The agent an expression or statement turn runs in, and which of its
/// lines came from the input.
pub(crate) struct TurnAgent {
    pub(crate) text: String,
    input: String,
    lines: Vec<LineMap>,
    /// The lines that re-declare a function carried as its source, each
    /// shown, on an error, as that function's own text.
    carried: Vec<(String, String, LineMap, Vec<(usize, usize, usize)>)>,
    /// How many of the agent's statements re-declare carried functions,
    /// ahead of the person's input.
    pub(crate) preamble_statements: usize,
}

/// A function carried to later turns as its source (it calls a
/// declaration, so a later turn must check its calls itself): its name,
/// the lambda as the person typed it, and the values it captured, each as
/// its name and written type, passed in as hidden parameters.
pub(crate) struct CarriedSource<'a> {
    pub(crate) name: &'a str,
    /// What an error in it is shown under, and the text shown: the lambda
    /// as typed, which `renames` maps the declared `lambda` back to.
    pub(crate) label: String,
    pub(crate) written: &'a str,
    pub(crate) renames: &'a [(usize, usize, usize)],
    pub(crate) lambda: &'a str,
    pub(crate) captures: Vec<(&'a str, &'a str)>,
}

/// The hidden parameter a carried function's captured value arrives in.
pub(crate) fn capture_param(function: &str, capture: &str) -> String {
    format!("__repl_{function}_{capture}")
}

/// Whether a turn agent's local is one the REPL wrote itself, never the
/// person's.
pub(crate) fn is_hidden(name: &str) -> bool {
    name.starts_with("__repl_")
}

/// The agent an expression or statement turn runs in. Each earlier
/// local arrives as a parameter of its written type; an expression's
/// value is bound to [`TURN_VALUE_NAME`] so the REPL can print it.
pub(crate) fn turn_agent(params: &[(String, String)], carried: &[CarriedSource<'_>], input: &str, expression: bool) -> TurnAgent {
    let params = params
        .iter()
        .map(|(name, ty)| format!("{name}: {ty}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!("agent {TURN_AGENT_NAME}({params}) -> Nothing:\n");
    // Each function carried as its source is declared again, from the
    // values it captured, before the input runs, so this turn's checks see
    // its calls.
    let mut carried_lines = Vec::new();
    let mut preamble_statements = 0;
    for function in carried {
        let call_with = if function.captures.is_empty() {
            None
        } else {
            let maker = format!("__repl_make_{}", function.name);
            let params = function.captures.iter().map(|(name, ty)| format!("{name}: {ty}")).collect::<Vec<_>>().join(", ");
            let prefix = format!("    {maker} = fn ({params}) -> ");
            carried_lines.push(carried_line(&mut text, &prefix, function));
            preamble_statements += 1;
            let args = function.captures.iter().map(|(name, _)| capture_param(function.name, name)).collect::<Vec<_>>().join(", ");
            Some(format!("    {} = {maker}({args})\n", function.name))
        };
        match call_with {
            Some(line) => text.push_str(&line),
            None => carried_lines.push(carried_line(&mut text, &format!("    {} = ", function.name), function)),
        }
        preamble_statements += 1;
    }
    let mut lines = Vec::new();
    let mut input_start = 0;
    let mut started = false;
    for raw in input.trim_end().split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let line_start = input_start;
        input_start += raw.len();
        if !started && line.trim().is_empty() {
            continue;
        }
        let mut prefix = "    ".to_string();
        if !started && expression {
            prefix.push_str(TURN_VALUE_NAME);
            prefix.push_str(" = ");
        }
        started = true;
        lines.push(LineMap {
            agent_start: text.len(),
            prefix: prefix.len(),
            input_start: line_start,
            len: line.len(),
        });
        text.push_str(&prefix);
        text.push_str(line);
        text.push('\n');
    }
    text.push_str("    return nothing\n");
    TurnAgent {
        text,
        input: input.to_string(),
        lines,
        carried: carried_lines,
        preamble_statements,
    }
}

/// Write `prefix` and `function`'s lambda as one line of the turn agent,
/// and where an error in it is shown.
fn carried_line(text: &mut String, prefix: &str, function: &CarriedSource<'_>) -> (String, String, LineMap, Vec<(usize, usize, usize)>) {
    let line = LineMap { agent_start: text.len(), prefix: prefix.len(), input_start: 0, len: function.lambda.len() };
    text.push_str(prefix);
    text.push_str(function.lambda);
    text.push('\n');
    (function.label.clone(), function.written.to_string(), line, function.renames.to_vec())
}

/// How the session's imports name an imported struct: by the name a
/// `use` gave it, else as `alias.Name`. `None` when no import of the
/// session names it.
pub(crate) fn imported_type_ref(
    modules: Option<&ModuleResolution>,
    ty: &ImportedStructType,
) -> Option<TypeRef> {
    let modules = modules?;
    let span = Span::new(0, 0);
    let mut used: Vec<&String> = modules
        .imported_uses
        .iter()
        .filter(|(_, target)| {
            target.module_path.to_string_lossy() == ty.module_path && target.export.def_id == ty.def_id
        })
        .map(|(name, _)| name)
        .collect();
    used.sort();
    if let Some(name) = used.first() {
        return Some(TypeRef::Named {
            name: Ident::new((*name).clone(), span),
            span,
        });
    }
    let mut aliases: Vec<&String> = modules
        .modules
        .iter()
        .filter(|(_, module)| module.path.to_string_lossy() == ty.module_path)
        .map(|(alias, _)| alias)
        .collect();
    aliases.sort();
    aliases.first().map(|alias| TypeRef::Qualified {
        alias: Ident::new((*alias).clone(), span),
        name: Ident::new(ty.name.clone(), span),
        span,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A column in a carried line whose used function was renamed maps to
    /// the text the person typed: `fn (n: String) -> welcome(welcome(n))`
    /// was declared as `fn (n: String) -> __repl_uses1_welcome(__repl_uses1_welcome(n))`.
    #[test]
    fn a_carried_column_maps_back_through_each_rename() {
        let renames = [(18, 20, 7), (39, 20, 7)];
        assert_eq!(typed_column(3, &renames), 3, "before any rename");
        assert_eq!(typed_column(18, &renames), 18, "the first rename's start");
        assert_eq!(typed_column(30, &renames), 25, "inside the first rename falls on its typed name");
        assert_eq!(typed_column(39, &renames), 26, "the second rename's start");
        assert_eq!(typed_column(60, &renames), 34, "after both");
    }

    #[test]
    fn a_redefinition_replaces_the_text_where_it_stood() {
        let (session, _, _) = SessionSource::default().with_decl(Some("a"), false, "fn a() -> Int:\n    return 1");
        let (session, _, _) = session.with_decl(Some("b"), false, "fn b() -> Int:\n    return a()");
        let (session, replaced, index) = session.with_decl(Some("a"), false, "fn a() -> Int:\n    return 2");
        assert!(replaced);
        assert_eq!(index, 0);
        assert_eq!(
            session.text_with(None),
            "fn a() -> Int:\n    return 2\n\nfn b() -> Int:\n    return a()\n"
        );
    }

    #[test]
    fn imports_come_first_and_are_not_repeated() {
        let (session, _, _) = SessionSource::default().with_decl(Some("a"), false, "fn a() -> Int:\n    return 1");
        let (session, _, _) = session.with_decl(None, true, "import \"std:json\" use parse");
        let (session, replaced, _) = session.with_decl(None, true, "import \"std:json\" use parse");
        assert!(replaced);
        assert_eq!(
            session.text_with(None),
            "import \"std:json\" use parse\n\nfn a() -> Int:\n    return 1\n"
        );
    }

    #[test]
    fn an_expression_turn_binds_its_value_inside_the_turn_agent() {
        let agent = turn_agent(&[("x".into(), "Int".into())], &[], "x + 1\n", true);
        assert_eq!(
            agent.text,
            "agent __repl_turn__(x: Int) -> Nothing:\n    __repl_value = x + 1\n    return nothing\n"
        );
    }

    #[test]
    fn a_place_in_the_turn_agent_is_the_same_place_in_the_input() {
        let (session, _, _) = SessionSource::default().with_decl(Some("a"), false, "fn a() -> Int:\n    return 1");
        let input = "\nif x > 0:\n    y = x + missing\n";
        let agent = turn_agent(&[("x".into(), "Int".into())], &[], input, false);
        let layout = session.layout(Some(&agent), None);
        let at = layout.text.find("missing").unwrap();
        assert_eq!(layout.place(at), Some((INPUT_LABEL, input, input.find("missing").unwrap())));
        // The REPL's own words are no place in the input.
        assert_eq!(layout.place(layout.text.find("return nothing").unwrap()), None);
        // An earlier declaration is shown under its own name.
        assert_eq!(layout.place(layout.text.find("return 1").unwrap()).map(|p| p.0), Some("<earlier `a`>"));
    }

    #[test]
    fn an_expression_keeps_its_columns() {
        let input = "1 + missing";
        let agent = turn_agent(&[], &[], input, true);
        let layout = SessionSource::default().layout(Some(&agent), None);
        assert_eq!(layout.place(layout.text.find("missing").unwrap()).map(|p| p.2), Some(4));
    }
}
