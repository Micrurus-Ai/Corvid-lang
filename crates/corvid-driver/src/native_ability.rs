//! Decides whether an IR file can run through the native AOT tier.
//!
//! The native path currently supports prompt calls and conditionally
//! supports tool calls when the caller supplies a companion tools
//! staticlib via `--with-tools-lib`. The scan produces a structured
//! reason so the CLI can explain why a program falls back to the
//! interpreter.
//!
//! Rationale for a pre-flight IR scan (vs. "try compile, catch
//! NotSupported"): (a) names the native-ability rule explicitly so it's
//! testable and documentable; (b) yields a driver-level error message
//! rather than a codegen-internal one; (c) cheap - O(IR nodes) walk
//! with early exit.

use corvid_codegen_cl::NativeTypeQuestion;
use corvid_ir::{IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrImportSource, IrStmt};
use corvid_types::Type;

/// Why a program can't run via the native tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotNativeReason {
    /// A table's `get` that native code does not run yet, with the rule's
    /// own words (`corvid_ir::table_not_native`).
    TableNotNative {
        why: String,
    },
    /// A dynamic fan-out (B46), which runs on the interpreter until native
    /// fan-out is built (FO-4).
    FanOut,
    /// A use of a grounded number or boolean that native code does not
    /// compile yet (grounded methods GM-4): the code generator's own list
    /// (`corvid_codegen_cl::unsupported_grounded_number_uses`) names it.
    GroundedNumber {
        found: String,
    },
    /// A grounded `Option` used somewhere native code does not compile
    /// yet (native grounded option GO-1): the code generator's own list
    /// (`corvid_codegen_cl::unsupported_grounded_option_uses`) names it.
    GroundedOption {
        found: String,
    },
    /// A `Page(items, next_cursor)` response, which `corvid serve` serves.
    PageResponse,
    /// A Python function whose declared effects need approval. The
    /// interpreter keeps which call was approved in its own environment,
    /// so a built program has nothing to check it against yet
    /// (`docs/proposals/python-in-a-built-program.md`, slice 5).
    PythonApprovalNotNative {
        module: String,
        function: String,
    },
    /// A local model file (B51), which runs on the interpreter for now.
    /// A prompt clause native code does not honour yet, by name.
    PromptClauseNotNative { prompt: String, clause: String },
    /// A model import native code cannot call yet (NL-2b), and why.
    ModelNotNative { file: String, reason: String },
    ModelImport {
        file: String,
    },
    /// User-declared tool called from compiled code. This is supported
    /// via typed-ABI direct calls, but only when the caller
    /// supplies a tools staticlib (`--with-tools-lib`). Without one,
    /// the scan reports this reason and the dispatcher falls back.
    ToolCall {
        name: String,
    },
    /// `--mode mock` on a program with connectors: a mock payload is a
    /// Corvid expression the interpreter evaluates.
    ConnectorMockMode,
    /// This machine cannot build native code at all; the reason is the
    /// code generator's own (Windows on Arm today).
    HostNotSupported { reason: String },
    /// The entry agent takes or returns a type the native command line
    /// cannot carry; the reason is the code generator's own.
    EntryBoundary { reason: String },
    /// A connector operation that native code cannot call yet; the
    /// reason names what (native dispatch N1 covers JSON-shaped calls).
    ConnectorNotNative {
        operation: String,
        reason: &'static str,
    },
    /// A tool of a standard module that runs on the interpreter only
    /// (`db_query_rows` from std:db), by its name and the module that
    /// declares it (`crate::standard_tools`).
    StandardToolNotNative {
        name: String,
        module: &'static str,
    },
    /// A tool the runtime implements whose declared types have no
    /// native JSON form.
    RuntimeToolNotNative {
        name: String,
    },
    /// Wider tagged unions and retry bodies outside the supported
    /// native `Result` / `Option` subset still route to the
    /// interpreter. Nullable-pointer `Option<T>` with a
    /// refcounted payload, wide scalar `Option<Int|Bool|Float>`, and
    /// the compositional native `Result<T, E>` subset are the
    /// supported native forms today.
    TaggedUnionRetryNotNative,
    /// A `try` native code cannot catch exactly yet (recoverable
    /// failures TE-3), with the reason from the shared outage plan.
    TryElseNotNative { reason: String },
    /// The entry agent takes a `Caller`. A caller comes only from a
    /// verified sign-in, and a built program's command line cannot carry
    /// one. (An action deeper in the program checks its caller on entry,
    /// natively as in the interpreter.)
    CallerNotNative { agent: String },
    /// A `verified` route's handler (verified webhooks, B16). `corvid
    /// serve` checks the provider's signature before the handler runs;
    /// a native library hands its handlers to a host that does not, so
    /// it refuses rather than let a handler run unchecked.
    VerifiedRouteNotNative { path: String },
    StreamLoweringNotImplemented,
    TestFixtureNotNative {
        name: String,
    },
    /// `replay <trace>: when ... else ...` expressions need the
    /// trace-dispatch runtime primitive (Phase 21 slice
    /// 21-inv-E-runtime) plus its native-tier lowering follow-up.
    /// Until both land, any program containing a replay expression
    /// routes to the interpreter tier.
    ReplayPrimitiveNotNative,
    HumanBoundaryNotNative,
    /// Place assignment (`x.field = v`, `xs[i] = v`, compound `op=`)
    /// is interpreter-only in slice 45b; native lowering is filed
    /// with the 47c backend-parity work.
    PlaceAssignmentNotNative,
    UnsupportedEquality,
    CallbackNotNative,
    /// A function used or called as a value whose type native code does
    /// not pass: `ty` is the type as the program reads it.
    FunctionValueNotNative { ty: String },
    /// A lambda whose parameter or result types the program does not say:
    /// one bound to a name with no type written.
    LambdaTypeNotWritten,
    /// A function-calling prompt native code does not run yet, and why
    /// (`corvid_codegen_cl::prompt_functions_support`).
    PromptFunctionNotNative { why: String },
    /// A local given a value of another type where which binding a later
    /// read sees depends on the path the run took, with the code
    /// generator's own words (`corvid_codegen_cl::retyped_locals`).
    RetypedLocal {
        message: String,
    },
    /// A map native code does not hold; `why` names its type and the part
    /// not held (`corvid_codegen_cl::native_map_refusal`).
    UnsupportedMap { why: String },
    /// A `match` native code does not run; `why` names the arm and what
    /// in it is not run.
    UnsupportedMatch { why: String },
    /// A builtin method native code does not run yet; `method` names it
    /// with its receiver type.
    BuiltinMethodNotNative { method: String },
    /// `Type.field.check(value)` asked of a field of a record that native
    /// code cannot write as JSON, which is how the runtime reads the
    /// field's rule (`docs/proposals/ask-a-rule-before-storing.md`).
    /// `slot` names the field as the source does (`Person.name`).
    RuleCheckNotNative { slot: String },
    /// `Uncertain<T>` declared where it is written as JSON: a record
    /// field, a route's body or response, or an action's input or result
    /// (confidence on values CV-6). A
    /// compiled value has no confidence to write until CV-4, and writing
    /// 1.0 would be a wrong answer. `place` names the declaration.
    UncertainInJson { place: String },
    /// A tool of the program's own whose argument or answer type has no
    /// native JSON form.
    ToolTypeNotNative {
        name: String,
    },
    /// A prompt whose argument or reply type has no native JSON form
    /// (a function, a stream, a map with non-text keys, `JsonValue`).
    PromptTypeNotNative {
        name: String,
        type_name: String,
    },
}

impl std::fmt::Display for NotNativeReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PythonApprovalNotNative { module, function } => write!(
                f,
                "`{function}` from the Python module `{module}` needs approval before it runs; a Python call that needs approval runs on the interpreter for now, and native support is planned"
            ),
            Self::ModelImport { file } => write!(
                f,
                "program uses the model `{file}` - tokenizers, speech, embedding, reranking and language models run on the interpreter; native calls of them are planned"
            ),
            Self::PromptClauseNotNative { prompt, clause } => {
                write!(f, "prompt `{prompt}` declares {clause}, which runs on the interpreter for now")
            }
            Self::ModelNotNative { file, reason } => write!(f, "program imports the model `{file}`, which {reason}"),
            Self::EntryBoundary { reason } => write!(f, "{reason}"),
            Self::HostNotSupported { reason } => write!(f, "{reason}"),
            Self::ConnectorMockMode => write!(
                f,
                "connectors run in `mock` mode, whose payloads are Corvid expressions the interpreter evaluates"
            ),
            Self::StandardToolNotNative { name, module } => {
                // What a built program can do instead, where there is a
                // native way to the same end.
                let instead = match *module {
                    "db" => "in a built program, a declared `table` reads and writes SQLite and PostgreSQL natively",
                    _ => "a built program cannot call it yet",
                };
                write!(
                    f,
                    "program calls `{name}` from std:{module}, which runs on the interpreter only - `corvid run` and `corvid serve` run it; {instead}"
                )
            }
            Self::RuntimeToolNotNative { name } => write!(
                f,
                "program calls `{name}`, a tool the runtime implements, with a type that has no native JSON form - it runs on the interpreter"
            ),
            Self::ConnectorNotNative { operation, reason } => write!(
                f,
                "program calls connector operation `{operation}`, which {reason} - it runs on the interpreter until native dispatch covers it"
            ),
            Self::ToolCall { name } => write!(
                f,
                "program calls tool `{name}` - pass `--with-tools-lib <path>` pointing at your compiled `#[tool]` staticlib, or let auto-dispatch fall back to the interpreter"
            ),
            Self::CallerNotNative { agent } => write!(
                f,
                "`{agent}`, where a built program starts, takes a `Caller`, and a command line cannot carry one: a caller comes only from a signed-in request. Serve the program, or reach the action from a route"
            ),
            Self::VerifiedRouteNotNative { path } => write!(
                f,
                "route `{path}` is `verified`: `corvid serve` checks the provider's signature before its handler runs, and a native library's host does not yet, so its handler is not compiled unchecked (verified webhooks, native serving on the roadmap)"
            ),
            Self::TryElseNotNative { reason } => write!(
                f,
                "a `try` in this program runs on the interpreter: {reason}"
            ),
            Self::TaggedUnionRetryNotNative => write!(
                f,
                "program uses a tagged-union or retry shape outside the current native subset - native AOT supports nullable-pointer `Option<T>`, wide scalar `Option<Int|Bool|Float>`, compositional native `Result<T, E>`, postfix `?`, and `try ... retry` over native `Result<T, E>` and `Option<T>` bodies; wider shapes still run in the interpreter"
            ),
            Self::TableNotNative { why } => write!(
                f,
                "{why}; using it runs on the interpreter (`corvid run --target interp`)"
            ),
            Self::FanOut => write!(
                f,
                "program uses `parallel for` inside a lambda or a `parallel:` arm - a fan-out there runs on the interpreter for now"
            ),
            Self::GroundedNumber { found } => write!(
                f,
                "program uses {found} - native code does not carry a grounded number's sources there yet, so it runs on the interpreter"
            ),
            Self::GroundedOption { found } => write!(
                f,
                "program uses {found} - native code does not carry a grounded `Option`'s sources there yet, so it runs on the interpreter"
            ),
            Self::PageResponse => write!(
                f,
                "program builds a `Page(items, next_cursor)` response - pages run on the interpreter, as `corvid serve` serves them"
            ),
            Self::StreamLoweringNotImplemented => {
                write!(f, "program uses a `Stream<T>` in a way native code does not run yet - native code runs a `for` loop over a stream of text or typed items that a prompt answers or an agent yields, held in a local or handed back by an agent; a stream a route serves, a stream in a list or a record, and resuming a stream (`resume_token`, `resume`) run on the interpreter for now")
            }

            Self::TestFixtureNotNative { name } => write!(
                f,
                "program calls test fixture `{name}` - fixtures are interpreter-only test declarations and are not part of the native production tier"
            ),
            Self::ReplayPrimitiveNotNative => {
                write!(f, "program uses `replay <trace>: when ... else ...` - `replay` is not compiled to native code yet; the interpreter runs it")
            }
            Self::HumanBoundaryNotNative => {
                write!(f, "program uses `ask` or `choose` - asking a person for input runs on the interpreter only")
            }
            Self::UncertainInJson { place } => write!(
                f,
                "{place} declares `Uncertain<T>`, whose JSON form carries a confidence that native code does not keep yet"
            ),
            Self::BuiltinMethodNotNative { method } => {
                write!(f, "program calls {method}, which native code does not run yet")
            }
            Self::RuleCheckNotNative { slot } => write!(
                f,
                "program asks a rule with `{slot}.check(...)`, and the record that declares it holds a value native code cannot write as JSON yet; it runs on the interpreter (`corvid run --target interp`) and with `corvid serve`"
            ),
            Self::UnsupportedMap { why } => f.write_str(why),
            Self::ToolTypeNotNative { name } => write!(
                f,
                "tool `{name}` sends or reads a type with no native JSON form; the auto-dispatcher runs the interpreter tier"
            ),
            Self::UnsupportedMatch { why } => write!(f, "program has {why}; it runs on the interpreter (`corvid run --target interp`)"),
            Self::UnsupportedEquality => write!(f, "comparison of these value types requires the interpreter"),
            Self::PromptFunctionNotNative { why } => write!(f, "{why}; the auto-dispatcher runs the interpreter tier"),
            Self::PromptTypeNotNative { name, type_name } => write!(
                f,
                "prompt `{name}` sends or reads a `{type_name}`, which has no native JSON form; the auto-dispatcher runs the interpreter tier"
            ),
            Self::CallbackNotNative => write!(f, "this callback signature or body requires the interpreter"),
            Self::FunctionValueNotNative { ty } => write!(
                f,
                "program uses a function of type `{ty}` as a value, which native code does not run yet; it runs on the interpreter (`corvid run --target interp`)"
            ),
            Self::LambdaTypeNotWritten => write!(
                f,
                "program binds a lambda to a name without writing its type, which native code does not run yet; write the type (`loud: (String) -> String = text -> text + \"!\"`) or run on the interpreter (`corvid run --target interp`)"
            ),
            Self::RetypedLocal { message } => write!(f, "{message}"),
            Self::PlaceAssignmentNotNative => {
                write!(f, "program uses place assignment (`x.field = v` / `xs[i] = v` / compound `op=`) - runs on the interpreter only; the auto-dispatcher runs the interpreter tier")
            }
        }
    }
}

/// A name for a builtin method whose receiver type does not find it in
/// the method table (a method reached through a wrapper): its kind, in
/// the lower case methods are written in. The refusal said "a builtin
/// method" for these, which named nothing.
fn method_name_of_kind(kind: corvid_types::BuiltinMethodKind) -> String {
    let debug = format!("{kind:?}");
    let kind_name = debug.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("");
    let mut name = String::new();
    for (index, letter) in kind_name.chars().enumerate() {
        if letter.is_ascii_uppercase() && index > 0 {
            name.push('_');
        }
        name.push(letter.to_ascii_lowercase());
    }
    name
}

/// The driver asks the code generator's own native type checks, as they
/// apply to a whole program before lowering (see `NativeTypeQuestion`), so
/// the two can never disagree about which types run natively.
fn is_native_value_type(ty: &Type) -> bool {
    corvid_codegen_cl::is_native_value_type_for(ty, NativeTypeQuestion::Program)
}

fn is_native_option_type(ty: &Type) -> bool {
    corvid_codegen_cl::is_native_option_type_for(ty, NativeTypeQuestion::Program)
}

fn is_native_option_expr_type(ty: &Type) -> bool {
    matches!(ty, Type::Option(inner) if matches!(**inner, Type::Unknown))
        || is_native_option_type(ty)
}

fn is_native_result_type(ty: &Type) -> bool {
    matches!(ty, Type::Result(ok, err) if is_native_value_type(ok) && is_native_value_type(err))
}

/// Whether two types are one value in native code. A conflict's cases
/// are not part of its layout: every `Conflict<Row>` is one sum type over
/// its row (`conflict_record`), so `?` on an `insert`, which can only be
/// `Taken`, propagates into a function that answers any `Conflict<Row>`,
/// as lowering builds it and the checker allows it.
fn same_native_layout(left: &Type, right: &Type) -> bool {
    let any_case = |ty: &Type| {
        let mut ty = ty.clone();
        ty.replace_within(&mut |part| {
            if let Type::Conflict(_, cases) = part {
                *cases = corvid_types::ConflictCases::ALL;
            }
            false
        });
        ty
    };
    any_case(left) == any_case(right)
}

/// Whether native code can call a tool of the program's own: every
/// parameter and the answer have a native JSON form, a grounded answer
/// as its plain type (the call grounds it afterwards).
fn user_tool_is_native(tool_id: corvid_resolve::DefId, context: ScanContext<'_>) -> bool {
    context.tools.iter().find(|t| t.id == tool_id).is_some_and(|tool| {
        let mut plain = tool.clone();
        if let Type::Grounded(inner) = &tool.return_ty {
            plain.return_ty = (**inner).clone();
        }
        corvid_codegen_cl::native_declared_call_types(&plain, context.types)
    })
}

/// Walk the IR and return `Ok(())` if every construct is native-able,
/// else the first reason found (early exit - one reason is enough to
/// route the caller to the interpreter tier).
pub fn native_ability(ir: &IrFile) -> Result<(), NotNativeReason> {
    native_ability_with_tools(ir, false)
}

/// A reason native code cannot run a program, with where in the program
/// it was found: the agent, and the expression's place in its source.
/// A refusal used to name the kind of thing only, so the author of a
/// large program had to search for it.
#[derive(Debug, Clone)]
pub struct NativeRefusal {
    pub reason: NotNativeReason,
    /// The agent the author wrote that holds it, by id, when the reason
    /// is in an agent. An arm the compiler lifted into an agent of its own
    /// is held by the agent it was taken from. By id, since two files may
    /// each declare an agent of one name.
    pub agent: Option<corvid_resolve::DefId>,
    /// The type, tool or prompt declaration that holds it, when the
    /// reason is in a declaration, or the path of the route that does. A
    /// route is declared in the program's own file, as no module declares
    /// one, and a path is never a declaration's name.
    pub declaration: Option<String>,
    /// The innermost expression the scan refused.
    pub span: Option<corvid_ast::Span>,
}

/// Where a refusal is written: the imported module's file when it is in
/// one (`None` for the program's own file), that file's source, and the
/// span in it.
#[derive(Debug, Clone)]
pub struct RefusalLocation {
    pub module: Option<std::path::PathBuf>,
    pub source: std::sync::Arc<String>,
    pub span: corvid_ast::Span,
}

impl NativeRefusal {
    /// The reason, followed by where it is: the agent and the line, and
    /// the file when it is an imported module, so the author of a program
    /// of several files is sent to the right one. `root` and `source` are
    /// the program's own file.
    pub fn describe(&self, ir: &IrFile, root: &std::path::Path, source: &str) -> String {
        let place = self.location(ir, source).map(|located| {
            let line = located.source.as_bytes()[..located.span.start].iter().filter(|byte| **byte == b'\n').count() + 1;
            match &located.module {
                Some(module) => {
                    // A module's path is recorded canonical, so the
                    // program's folder is too before one is made relative.
                    // A bare file name's folder is the one it was named from.
                    let dir = root.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
                    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
                    // Written with `/` on every system, as a module is keyed
                    // (`corvid_ir::module_key`), so a refusal reads alike on
                    // Windows; a module outside the folder keeps its full path.
                    let near = corvid_ir::module_key(&dir, module).unwrap_or_else(|| module.display().to_string());
                    format!("{near} line {line}")
                }
                None => format!("line {line}"),
            }
        });
        match (self.agent_name(ir), place) {
            (Some(agent), Some(place)) => format!("{} (in `{agent}`, {place})", self.reason),
            (Some(agent), None) => format!("{} (in `{agent}`)", self.reason),
            (None, Some(place)) => format!("{} ({place})", self.reason),
            (None, None) => self.reason.to_string(),
        }
    }

    /// The name of the agent that holds the refusal, as the author wrote
    /// it.
    pub fn agent_name<'a>(&self, ir: &'a IrFile) -> Option<&'a str> {
        let id = self.agent?;
        ir.agents.iter().find(|agent| agent.id == id).map(|agent| agent.name.as_str())
    }
}

/// Where the scan found its reason, filled in as the refusal returns
/// through the expressions and the agent that hold it.
#[derive(Default)]
struct RefusalPlace {
    span: std::cell::Cell<Option<corvid_ast::Span>>,
    agent: std::cell::Cell<Option<corvid_resolve::DefId>>,
    /// The type, tool or prompt declaration whose text holds the span,
    /// when no agent does.
    declaration: std::cell::RefCell<Option<String>>,
    /// Every refusal found so far, when the scan lists them all
    /// ([`native_refusals`]); `None` when it stops at the first.
    listed: std::cell::RefCell<Option<Vec<NativeRefusal>>>,
}

impl RefusalPlace {
    /// A refusal found outside an agent's statements, with where it is.
    /// A scan that stops at the first is handed it back with the place
    /// set; a scan that lists them all keeps it and goes on.
    fn refuse(&self, reason: NotNativeReason, span: Option<corvid_ast::Span>, agent: Option<corvid_resolve::DefId>, declaration: Option<String>) -> Result<(), NotNativeReason> {
        match self.listed.borrow_mut().as_mut() {
            Some(listed) => {
                listed.push(NativeRefusal { reason, agent, declaration, span });
                Ok(())
            }
            None => {
                self.span.set(span);
                self.agent.set(agent);
                *self.declaration.borrow_mut() = declaration;
                Err(reason)
            }
        }
    }
}

impl NativeRefusal {
    /// Where the refusal is written, given `source`, the program's own
    /// file. A span is an offset into the file of the agent that holds it:
    /// an imported module's agent is in the module the IR records for it,
    /// any other agent in the program's file. The agent is held by id, so
    /// agents of one name in two files are each placed in their own. A
    /// refusal held by no agent is placed only in a program of one file,
    /// since its span could belong to any of them.
    pub fn location(&self, ir: &IrFile, source: &str) -> Option<RefusalLocation> {
        let span = self.span.filter(|span| span.start < span.end)?;
        let in_module = |module: &std::path::Path| Some((Some(module.to_path_buf()), std::fs::read_to_string(module).ok()?));
        let (module, source) = match (self.agent, &self.declaration) {
            (Some(agent), _) => match ir.agent_module(agent) {
                Some(module) => in_module(module)?,
                None => (None, source.to_string()),
            },
            // A declaration's file is recorded by name; a name declared in
            // more than one file gives no place.
            (None, Some(name)) => match ir.declaration_sources.get(name) {
                Some(Some(module)) => in_module(module)?,
                Some(None) => return None,
                None => (None, source.to_string()),
            },
            (None, None) if ir.imports.iter().all(|import| matches!(import.source, IrImportSource::Python)) => (None, source.to_string()),
            (None, None) => return None,
        };
        (span.end <= source.len()).then(|| RefusalLocation { module, source: std::sync::Arc::new(source), span })
    }
}

/// [`native_ability_with_tools`], with where the reason was found.
pub(crate) fn native_refusal(ir: &IrFile, has_tools_lib: bool) -> Result<(), NativeRefusal> {
    native_refusal_judged(ir, has_tools_lib, false)
}

/// [`native_refusal`] for a built server's route runner:
/// a route handler's `actor` is the caller the runner verified, so
/// it is not refused. Any other `Caller` still is.
pub(crate) fn native_refusal_for_route_runner(ir: &IrFile, has_tools_lib: bool) -> Result<(), NativeRefusal> {
    native_refusal_judged(ir, has_tools_lib, true)
}

/// Everything the check finds that native code cannot run in `ir`, in the
/// order the check meets it: [`native_refusal`]'s answer first, then what
/// it would have found had that one been removed. One scan gives both, so
/// the list and the check `corvid run` and `corvid build` make cannot
/// disagree. Each statement of an agent gives at most one refusal, its
/// first; a use of a grounded number, a grounded `Option` or a local
/// bound again with another type gives the first in the program, as code
/// generation's own lists answer with one.
pub(crate) fn native_refusals(ir: &IrFile, has_tools_lib: bool) -> Vec<NativeRefusal> {
    let place = RefusalPlace { listed: std::cell::RefCell::new(Some(Vec::new())), ..RefusalPlace::default() };
    let stopped = scan_program(ir, has_tools_lib, &place, false);
    let mut listed = place.listed.take().unwrap_or_default();
    // A listing scan keeps each refusal and goes on; one that still came
    // back is kept too, so nothing found is left out.
    if let Err(reason) = stopped {
        listed.push(NativeRefusal { reason, agent: place.agent.take(), declaration: place.declaration.take(), span: place.span.take() });
    }
    listed
}

/// What `corvid check --native` lists for the program at `root`: each
/// refusal of [`native_refusals`] in the words `corvid run` and
/// `corvid build` give it, with its agent and line, then what the entry
/// agent's command line cannot carry. A sentence is listed once.
pub fn native_refusals_in_words(ir: &IrFile, root: &std::path::Path, source: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let entry = corvid_codegen_cl::native_entry_refusal(ir).map(|reason| NotNativeReason::EntryBoundary { reason }.to_string());
    for said in native_refusals(ir, false).iter().map(|refusal| refusal.describe(ir, root, source)).chain(entry) {
        if !words.contains(&said) {
            words.push(said);
        }
    }
    words
}

fn native_refusal_judged(ir: &IrFile, has_tools_lib: bool, route_runner: bool) -> Result<(), NativeRefusal> {
    let place = RefusalPlace::default();
    scan_program(ir, has_tools_lib, &place, route_runner).map_err(|reason| NativeRefusal { reason, agent: place.agent.take(), declaration: place.declaration.take(), span: place.span.take() })
}

#[derive(Clone, Copy)]
struct ScanContext<'a> {
    /// Which `try` forms native code catches exactly; native lowering
    /// uses the same plan.
    outages: &'a corvid_codegen_cl::outage_plan::OutagePlan,
    types: &'a [corvid_ir::IrType],
    has_tools_lib: bool,
    connectors: &'a [corvid_ir::IrConnector],
    tools: &'a [corvid_ir::IrTool],
    /// The tools as checked, for what a rewrite changes the type of: an
    /// `Upload` parameter is a record in `tools`.
    checked_tools: &'a [corvid_ir::IrTool],
    prompts: &'a [corvid_ir::IrPrompt],
    place: &'a RefusalPlace,
    /// The agent the author wrote whose body is being scanned
    /// ([`NativeRefusal::agent`]).
    agent: Option<corvid_resolve::DefId>,
    /// Which record the rewrites made for which type as written, so a
    /// refusal says `Response<String>` and not `Response`.
    written: &'a corvid_codegen_cl::WrittenTypes,
}

impl ScanContext<'_> {
    /// What a statement or a condition was found to be. A scan that lists
    /// every refusal keeps this one, with the agent and the innermost
    /// expression refused, and goes on to the next statement; a scan that
    /// stops at the first is handed it back.
    fn found(&self, scanned: Result<(), NotNativeReason>) -> Result<(), NotNativeReason> {
        let Err(reason) = scanned else { return Ok(()) };
        match self.place.listed.borrow_mut().as_mut() {
            Some(listed) => {
                listed.push(NativeRefusal { reason, agent: self.agent, declaration: None, span: self.place.span.take() });
                Ok(())
            }
            None => Err(reason),
        }
    }

    /// `ty` named as the author wrote it.
    fn type_name(&self, ty: &Type) -> String {
        self.written.name_among(self.types, ty)
    }
}

/// Why native code cannot call connector operation `tool_id` yet, or
/// `Ok` when it can: through `corvid_runtime_call` (native dispatch N1),
/// for an operation whose arguments and answer have a native JSON form.
/// `None` when `tool_id` is not a connector operation.
fn connector_native_problem(tool_id: corvid_resolve::DefId, context: ScanContext<'_>) -> Option<Result<(), &'static str>> {
    let (connector, op) = context
        .connectors
        .iter()
        .find_map(|c| c.operations.iter().find(|op| op.tool_id == tool_id).map(|op| (c, op)))?;
    let tool = context.tools.iter().find(|t| t.id == tool_id)?;
    let problem = if connector.circuit_breaker.is_some() {
        Some("belongs to a connector with a `circuit_breaker`, whose count spans one interpreter run")
    } else if op.protocol.is_some() {
        Some("runs a provider protocol, whose durable lifecycle the interpreter drives")
    } else if op.streams.is_some() {
        Some("streams its response")
    } else if context
        .checked_tools
        .iter()
        .find(|checked| checked.id == tool_id)
        .is_some_and(|checked| checked.params.iter().any(|p| matches!(p.ty, Type::Bytes | Type::Upload(_))))
        || op.body.as_ref().is_some_and(|b| b.encoding == corvid_ast::BodyEncoding::Multipart)
    {
        Some("sends a file or multipart body")
    } else if !corvid_codegen_cl::native_declared_call_types(tool, context.types) {
        Some("sends or reads a type with no native JSON form")
    } else {
        None
    };
    Some(match problem {
        Some(reason) => Err(reason),
        None => Ok(()),
    })
}

/// `None` when the tool is not one the runtime implements; otherwise
/// whether its declared types have a native JSON form.
fn runtime_tool_is_native(tool_id: corvid_resolve::DefId, context: ScanContext<'_>) -> Option<bool> {
    let tool = context.tools.iter().find(|t| t.id == tool_id)?;
    if !corvid_runtime::runtime::is_native_runtime_tool(&tool.name) {
        return None;
    }
    Some(corvid_codegen_cl::native_runtime_call_types(tool, context.types))
}

/// The refusal of a call to `name` when it is a standard module's tool
/// that native code does not run: one the standard library declares
/// (`crate::standard_tools`) and the runtime does not implement for native
/// code. `None` for any other name.
fn interpreter_only_standard_tool(name: &str) -> Option<NotNativeReason> {
    if corvid_runtime::runtime::is_native_runtime_tool(name) {
        return None;
    }
    let module = crate::standard_tools::standard_module_of_tool(name)?;
    Some(NotNativeReason::StandardToolNotNative { name: name.to_string(), module })
}

/// [`native_ability`], for a program built with a compiled tools library
/// (`corvid build --with-tools-lib`) when `has_tools_lib` is true: a call
/// to a `#[tool]` the library may hold is then not a refusal.
pub fn native_ability_with_tools(ir: &IrFile, has_tools_lib: bool) -> Result<(), NotNativeReason> {
    scan_program(ir, has_tools_lib, &RefusalPlace::default(), false)
}

fn scan_program(ir: &IrFile, has_tools_lib: bool, place: &RefusalPlace, route_runner: bool) -> Result<(), NotNativeReason> {
    // In a built server's route runner, a `Caller` is either a route
    // handler's `actor`, verified against the session store before the
    // handler runs, or an action's, held against the
    // action's `requires` on entry, so none is refused there. Any
    // other build still refuses one: its host could pass any caller.
    // The program native lowering compiles: failing `match` arms lifted
    // into agents of their own, so the outage plan judges the same IR.
    // Destructuring statements as the plain bindings native code lowers
    // them to (`destructure_lets`).
    // The language's own types as the records and sum types lowering
    // reads, so the check and lowering judge one program
    // (`docs/proposals/the-native-check-judges-the-rewritten-program.md`).
    // What a rewrite changes the type of is read from `checked`.
    let checked = ir;
    let mut rewritten = ir.clone();
    let written = corvid_codegen_cl::rewrite_types(&mut rewritten);
    let ir = &rewritten;
    let routes_lifted = corvid_codegen_cl::route_lift::lift_prompt_routes(ir);
    let ir = routes_lifted.as_ref().unwrap_or(ir);
    let lifted = corvid_codegen_cl::outage_lift::lift_failing_arms_with_authors(ir);
    let ir = lifted.as_ref().map_or(ir, |(lifted, _)| lifted);
    // The agent the author wrote that holds what an agent of `ir` holds:
    // itself, or for an arm the compiler lifted, the agent it was taken
    // from. An agent the compiler made from no agent (a prompt's route)
    // has none.
    let author = |agent: corvid_resolve::DefId| {
        let agent = lifted.as_ref().and_then(|(_, authors)| authors.get(&agent).copied()).unwrap_or(agent);
        checked.agents.iter().any(|written| written.id == agent).then_some(agent)
    };
    let outages = corvid_codegen_cl::outage_plan::OutagePlan::for_file(ir);
    let context = ScanContext { outages: &outages, types: &ir.types, has_tools_lib, connectors: &ir.connectors, tools: &ir.tools, checked_tools: &checked.tools, prompts: &ir.prompts, place, agent: None, written: &written };
    // A built program calls Python through the runtime as the interpreter
    // does (`corvid_runtime::python_calls`), except a call whose effects
    // need approval: which call was approved lives in the interpreter's
    // environment until it moves into the runtime.
    if let Some((tool, python)) = ir.tools.iter().filter(|tool| tool.python_approval_required).find_map(|tool| Some((tool, tool.python.as_ref()?))) {
        place.refuse(NotNativeReason::PythonApprovalNotNative { module: python.module.clone(), function: python.member.clone() }, Some(tool.span), None, None)?;
    }
    // A call to a standard tool native code does not run is refused by its
    // module before anything else in an agent is judged, so the refusal
    // names `db_query_rows` from std:db, never the `match` on the
    // `Result<List<JsonValue>, String>` it answers.
    let mut standard = None;
    for agent in &ir.agents {
        corvid_ir::for_each_agent_expr(agent, &mut |expr| {
            if standard.is_some() {
                return;
            }
            if let IrExprKind::Call { kind: IrCallKind::Tool { def_id, .. }, callee_name, .. } = &expr.kind {
                if connector_native_problem(*def_id, context).is_none() {
                    if let Some(reason) = interpreter_only_standard_tool(callee_name) {
                        standard = Some((reason, agent.id, expr.span));
                    }
                }
            }
        });
    }
    if let Some((reason, agent, span)) = standard {
        place.refuse(reason, Some(span), author(agent), None)?;
    }
    let uncertain = |ty: &corvid_types::Type| ty.mentions(&|part| matches!(part, corvid_types::Type::Uncertain(_)));
    // Each is placed where it is written: a type in its own file, a route
    // or an action in the program's, since modules declare neither.
    let in_type = ir
        .types
        .iter()
        .find(|decl| decl.fields.iter().chain(decl.variants.iter().flat_map(|variant| variant.fields.iter())).any(|field| uncertain(&field.ty)))
        .map(|decl| (format!("the type `{}`", decl.name), decl.span, None, Some(decl.name.clone())));
    let in_route = || {
        ir.servers
            .iter()
            .flat_map(|server| server.routes.iter())
            .find(|route| uncertain(&route.response_ty) || route.body_ty.as_ref().is_some_and(&uncertain))
            .map(|route| (format!("the route `{}`", route.path), route.span, None, Some(route.path.clone())))
    };
    let in_action = || {
        ir.actions.iter().find_map(|action| {
            let agent = ir.agents.iter().find(|agent| agent.id == action.agent && (uncertain(&agent.return_ty) || agent.params.iter().any(|param| uncertain(&param.ty))))?;
            Some((format!("the action `{}`", action.name), agent.span, author(agent.id), None))
        })
    };
    if let Some((words, span, agent, declaration)) = in_type.or_else(in_route).or_else(in_action) {
        place.refuse(NotNativeReason::UncertainInJson { place: words }, Some(span), agent, declaration)?;
    }
    // A grounded number is a heap value natively, and the code generator
    // lists the uses of one it compiles (grounded methods GM-4a). Its list
    // is asked, so the scan and the lowering cannot disagree.
    // Each answer says where the use is written, so the refusal names
    // the agent and the line.
    // An answer gives a span and no file, and each module's spans count
    // from its own start, so in a program of several files the agent whose
    // span holds it may be in another file: none is named there, never a
    // wrong one.
    // Each answer names the declaration or agent it is written in, so the
    // refusal is placed in that one's file, in a program of any size.
    let found_at = |found: &corvid_codegen_cl::GroundedUse, reason: NotNativeReason| match &found.written_in {
        corvid_codegen_cl::WrittenIn::Agent(agent) => place.refuse(reason, Some(found.span), author(*agent), None),
        corvid_codegen_cl::WrittenIn::Declaration(name) => place.refuse(reason, Some(found.span), None, Some(name.clone())),
    };
    // A local bound again with a value of another type is renamed by the
    // code generator; where it cannot be, its own check says so here, so
    // the scan and the lowering cannot disagree.
    // Each scan gives every use it refuses, so a check lists them all; a
    // build stops at the first.
    for refused in corvid_codegen_cl::retyped_locals::refusals(ir) {
        place.refuse(NotNativeReason::RetypedLocal { message: refused.message() }, Some(refused.span), refused.agent.and_then(author), None)?;
    }
    for found in corvid_codegen_cl::unsupported_grounded_number_uses(ir) {
        found_at(&found, NotNativeReason::GroundedNumber { found: found.found.clone() })?;
    }
    for found in corvid_codegen_cl::unsupported_grounded_option_uses(ir) {
        found_at(&found, NotNativeReason::GroundedOption { found: found.found.clone() })?;
    }
    for import in &ir.imports {
        match import.source {
            // Its calls were judged above, as runtime calls.
            IrImportSource::Python => {}
            // Native local models: the kinds native code calls, imported by
            // the program's own file (NL-2b) or by a module under the
            // program's directory (NL-6), and run on the built-in engine;
            // every other model import is refused by name and runs on the
            // interpreter.
            IrImportSource::Model => {
                if let Some(reason) = model_import_not_native(import, ir.root_dir.as_deref()) {
                    place.refuse(NotNativeReason::ModelNotNative { file: import.module.clone(), reason }, None, None, None)?;
                }
            }
            IrImportSource::Corvid
            | IrImportSource::RemoteCorvid
            | IrImportSource::PackageCorvid => {}
        }
    }
    // A verified route's handler still in the program would be handed to
    // a host with no signature check. A built server's route runner checks
    // the provider's signature before the handler runs, as `corvid serve`
    // does (`corvid_runtime::webhook_route`), so only another build is
    // refused.
    for route in ir.servers.iter().flat_map(|server| &server.routes).filter(|_| !route_runner) {
        if route.verified.is_some() && ir.agents.iter().any(|agent| agent.name == route.handler_agent) {
            place.refuse(NotNativeReason::VerifiedRouteNotNative { path: route.path.clone() }, None, None, None)?;
        }
    }
    // A `Caller` comes only from a verified sign-in. An action that takes
    // one checks it on entry in native code as in the interpreter, and a
    // built program's only way in is its entry agent's command line, which
    // cannot carry one, as `corvid run` says too. A route runner's entry
    // is the request its server verified.
    if !route_runner {
        // Read from the program as checked: the rewrite gives a `Caller` a
        // record of its own, which no longer reads as one.
        if let Some(entry) = corvid_codegen_cl::entry_agent(checked) {
            if entry.params.iter().any(|p| corvid_types::action_input::is_caller(&p.ty)) {
                place.refuse(NotNativeReason::CallerNotNative { agent: entry.name.clone() }, Some(entry.span), Some(entry.id), None)?;
            }
        }
    }
    for agent in &ir.agents {
        if let Some(ty) = agent.params.iter().map(|p| &p.ty).chain(std::iter::once(&agent.return_ty))
            .find(|ty| matches!(ty, Type::Map(_, _)) && !corvid_codegen_cl::native_string_map(ty)) {
            // The map is in the agent's signature: say which agent, and
            // point at it.
            place.refuse(
                NotNativeReason::UnsupportedMap { why: corvid_codegen_cl::native_map_refusal(ty, &|ty| written.name_among(&ir.types, ty)) },
                Some(agent.span),
                author(agent.id),
                None,
            )?;
        }
        // An agent may hand a prompt's stream to its caller (native streamed
        // prompts NS-6a); one that yields, or a stream of another kind, is
        // still refused.
        if matches!(agent.return_ty, Type::Stream(_)) && !corvid_codegen_cl::native_stream_type(&agent.return_ty) {
            place.refuse(NotNativeReason::StreamLoweringNotImplemented, None, None, None)?;
        }
        if let Err(reason) = scan_block(&agent.body, &agent.return_ty, ScanContext { agent: author(agent.id), ..context }) {
            place.agent.set(author(agent.id));
            return Err(reason);
        }
    }
    Ok(())
}

fn scan_block(block: &IrBlock, current_return_ty: &Type, context: ScanContext<'_>) -> Result<(), NotNativeReason> {
    for stmt in &block.stmts {
        context.found(scan_stmt(stmt, current_return_ty, context))?;
    }
    Ok(())
}

fn scan_stmt(stmt: &IrStmt, current_return_ty: &Type, context: ScanContext<'_>) -> Result<(), NotNativeReason> {
    if let Some((_, keys, value, _)) = corvid_codegen_cl::native_indexed_assignment(stmt) {
        for key in keys { scan_expr(key, current_return_ty, context)?; }
        return scan_expr(value, current_return_ty, context);
    }
    match stmt {
        IrStmt::Let { value, .. } => scan_expr(value, current_return_ty, context),
        IrStmt::Assign { value, .. }
            if corvid_codegen_cl::native_record_assignment(stmt)
                || corvid_codegen_cl::native_local_compound(stmt)
                || corvid_codegen_cl::native_scalar_compound(stmt)
                || corvid_codegen_cl::native_field_compound(stmt) =>
        {
            scan_expr(value, current_return_ty, context)
        }
        IrStmt::Assign { .. } => Err(NotNativeReason::PlaceAssignmentNotNative),
        // A streaming agent yields an item of the stream it makes (NS-6b),
        // when native code holds that kind of stream.
        IrStmt::Yield { value, .. } if corvid_codegen_cl::native_stream_type(current_return_ty) => scan_expr(value, current_return_ty, context),
        IrStmt::Yield { .. } => Err(NotNativeReason::StreamLoweringNotImplemented),
        IrStmt::Return { value: Some(v), .. } => scan_expr(v, current_return_ty, context),
        IrStmt::Return { value: None, .. } => Ok(()),
        IrStmt::If {
            cond,
            then_block,
            else_block,
            ..
        } => {
            context.found(scan_expr(cond, current_return_ty, context))?;
            scan_block(then_block, current_return_ty, context)?;
            if let Some(b) = else_block {
                scan_block(b, current_return_ty, context)?;
            }
            Ok(())
        }
        IrStmt::For { iter, body, .. } => {
            context.found(scan_expr(iter, current_return_ty, context))?;
            scan_block(body, current_return_ty, context)
        }
        // Rewritten into plain bindings before the scan
        // (`destructure_lets`); the value is judged as a binding's is.
        IrStmt::Destructure { value, .. } => scan_expr(value, current_return_ty, context),
        // Parallel blocks are interpreter-only in 46e.
        // A `parallel:` block runs natively when its arms' calls do (native
        // parallel arms NP-3c): each arm is lifted into an agent of its own.
        IrStmt::Parallel { arms, .. } => arms.iter().try_for_each(|arm| scan_expr(&arm.call, current_return_ty, context)),
        // `while` (45k) lowers natively like `for` — walk cond + body.
        // An `atomic:` block runs natively in one transaction, begun,
        // committed and rolled back through the runtime's own functions.
        IrStmt::Atomic { body, .. } => scan_block(body, current_return_ty, context),
        IrStmt::While { cond, body, .. } => {
            context.found(scan_expr(cond, current_return_ty, context))?;
            scan_block(body, current_return_ty, context)
        }
        IrStmt::Approve { args, .. } => {
            // Native `approve` calls the runtime's approval gate
            // (`corvid_approve_sync`), as the interpreter does. Walk the
            // arg expressions so any tool/prompt call buried in an
            // approve arg is reported.
            for a in args {
                scan_expr(a, current_return_ty, context)?;
            }
            Ok(())
        }
        IrStmt::Expr { expr, .. } => scan_expr(expr, current_return_ty, context),
        IrStmt::Break { .. } | IrStmt::Continue { .. } | IrStmt::Pass { .. } => Ok(()),
        // Ownership ops contain no user expressions; they don't change
        // whether this agent can run natively.
        IrStmt::Dup { .. } | IrStmt::Drop { .. } => Ok(()),
    }
}


/// The first prompt of an `adversarial:` prompt's pipeline native code
/// cannot run, with why: a clause it refuses, or being an `adversarial:`
/// prompt itself. `None` when the prompt is not one or all three run.
fn adversarial_stage_refusal(def_id: corvid_resolve::DefId, context: ScanContext<'_>) -> Option<(String, String)> {
    let spec = context.prompts.iter().find(|prompt| prompt.id == def_id)?.adversarial.as_ref()?;
    [spec.proposer_def_id, spec.challenger_def_id, spec.adjudicator_def_id].into_iter().find_map(|stage| {
        let prompt = context.prompts.iter().find(|prompt| prompt.id == stage)?;
        let clause = if prompt.adversarial.is_some() {
            "an `adversarial` pipeline inside another's".to_owned()
        } else {
            corvid_codegen_cl::prompt_support::native_prompt_refusal(prompt, context.types)?.to_owned()
        };
        Some((prompt.name.clone(), clause))
    })
}

/// Scan one expression, remembering the innermost one refused: the
/// first to fail on the way back out is where the reason is.
/// The refusal of a map native code does not hold, naming it as the
/// program does.
fn map_refused(ty: &Type, context: ScanContext<'_>) -> NotNativeReason {
    NotNativeReason::UnsupportedMap { why: corvid_codegen_cl::native_map_refusal(ty, &|ty| context.type_name(ty)) }
}

fn scan_expr(expr: &IrExpr, current_return_ty: &Type, context: ScanContext<'_>) -> Result<(), NotNativeReason> {
    let scanned = scan_expr_parts(expr, current_return_ty, context);
    if scanned.is_err() && context.place.span.get().is_none() {
        context.place.span.set(Some(expr.span));
    }
    scanned
}

fn scan_expr_parts(expr: &IrExpr, current_return_ty: &Type, context: ScanContext<'_>) -> Result<(), NotNativeReason> {
    // An untrusted value is its plain type at run time, and native code
    // lowers an operator or a method on one as on the plain type (tainted
    // methods TM-2). The scan judges the same plain form.
    if let Some(plain) = corvid_codegen_cl::untainted_operation(expr) {
        return scan_expr(&plain, current_return_ty, context);
    }
    if let Some((receiver, key)) = corvid_codegen_cl::native_string_map_lookup(expr) {
        scan_expr(receiver, current_return_ty, context)?;
        return scan_expr(key, current_return_ty, context);
    }
    if matches!(expr.ty, Type::Map(_, _)) && !corvid_codegen_cl::native_string_map(&expr.ty) {
        return Err(map_refused(&expr.ty, context));
    }
    // Native code runs a stream of text or typed items that a prompt call opens and a
    // `for` loop reads, directly or through a local (native streamed
    // prompts NS-2), and the stream a merge or an ordering makes. Every
    // other way of making a stream stays here.
    if matches!(expr.ty, Type::Stream(_))
        && !(corvid_codegen_cl::native_stream_type(&expr.ty)
            && matches!(
                &expr.kind,
                IrExprKind::Local { .. }
                    | IrExprKind::Call { kind: IrCallKind::Prompt { .. } | IrCallKind::Agent { .. }, .. }
                    | IrExprKind::StreamMerge { .. }
                    | IrExprKind::StreamOrderedBy { .. }
            ))
    {
        return Err(NotNativeReason::StreamLoweringNotImplemented);
    }
    match &expr.kind {
        // Map is interpreter-only in 45g; a MapLiteral anywhere routes
        // the program to the interpreter tier.
        IrExprKind::MapLiteral { keys, values } if corvid_codegen_cl::native_string_map(&expr.ty) => {
            keys.iter().chain(values).try_for_each(|item| scan_expr(item, current_return_ty, context))
        }
        IrExprKind::MapLiteral { .. } => Err(map_refused(&expr.ty, context)),
        // `supports_match` is the one list of subjects and patterns; an
        // `Option` or a `Result` must also be one native code lays out.
        IrExprKind::Match { scrutinee, arms }
            if corvid_codegen_cl::result_match::supports_match(&scrutinee.ty, arms)
                && (!matches!(scrutinee.ty, Type::Option(_)) || is_native_option_type(&scrutinee.ty))
                && (!matches!(scrutinee.ty, Type::Result(_, _)) || is_native_result_type(&scrutinee.ty)) =>
        {
            scan_expr(scrutinee, current_return_ty, context)?;
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    scan_expr(guard, current_return_ty, context)?;
                }
                scan_expr(&arm.body, current_return_ty, context)?;
            }
            Ok(())
        }
        IrExprKind::Match { scrutinee, arms } => {
            let subject = context.type_name(&scrutinee.ty);
            Err(NotNativeReason::UnsupportedMatch { why: corvid_codegen_cl::result_match::match_refusal(&scrutinee.ty, &subject, arms) })
        }
        // A lambda is native when its type is one native code passes and
        // its body is one the code generator lowers: both are the code
        // generator's own tests, asked after lifting as lowering asks them.
        IrExprKind::Lambda { .. }
            if matches!(&expr.ty, Type::Function { params, ret, .. }
                if matches!(**ret, Type::Unknown) || params.iter().any(|param| matches!(param, Type::Unknown))) =>
        {
            Err(NotNativeReason::LambdaTypeNotWritten)
        }
        IrExprKind::Lambda { .. } if !corvid_codegen_cl::native_function_type(&expr.ty, NativeTypeQuestion::Program) => {
            Err(NotNativeReason::FunctionValueNotNative { ty: context.type_name(&expr.ty) })
        }
        IrExprKind::Lambda { body, .. } if corvid_codegen_cl::native_lambda_locals(body).is_some() => Ok(()),
        IrExprKind::Lambda { .. } => Err(NotNativeReason::CallbackNotNative),
        // Native code runs a fan-out whose body lifting reached (native
        // parallel arms NP-4); the code generator's own test is asked, so
        // the scan and the lowering cannot disagree.
        IrExprKind::ParallelFor { iterable, limit, body, .. } => {
            if corvid_codegen_cl::outage_lift::lifted_call(body).is_none() {
                return Err(NotNativeReason::FanOut);
            }
            scan_expr(iterable, current_return_ty, context)?;
            scan_expr(limit, current_return_ty, context)?;
            scan_expr(body, current_return_ty, context)
        }
        // A record built with named fields, with or without `..base`. A
        // grounded base arrives unwrapped, so the spread is the record.
        IrExprKind::StructLiteral { fields, spread, .. } => {
            for (_, value) in fields {
                scan_expr(value, current_return_ty, context)?;
            }
            match spread {
                Some(spread) => scan_expr(spread, current_return_ty, context),
                None => Ok(()),
            }
        }
        // `Page<Item>` responses are interpreter-only in 52c-2.
        IrExprKind::PageNew { .. } => Err(NotNativeReason::PageResponse),
        // Native code reads and writes one row through the runtime, on a
        // table whose every column it can store (the one rule both ask).
        IrExprKind::TableOp { table, args, .. } => {
            if let Some(why) = corvid_ir::table_not_native(table, context.types) {
                return Err(NotNativeReason::TableNotNative { why });
            }
            for arg in args {
                scan_expr(arg, current_return_ty, context)?;
            }
            Ok(())
        }
        // A query's rows, read through the runtime with its condition as
        // plain data; every table it reads, the inner query's too, under
        // the same rule.
        IrExprKind::TableQuery { table, filter, nearest, take, .. } => {
            // A grouped stage answers a map in the database's order: its
            // entries cross as `[key, value]` pairs, read in order whatever
            // the key's type (`decode_query_answer`). A key native maps do
            // not hold is refused by the map check below. A `nearest` stage
            // is ranked by the runtime (`Runtime::answer_nearest`).
            let mut tables = vec![table];
            if let Some(filter) = filter {
                filter.for_each_subquery(&mut |inner| tables.push(&inner.table));
            }
            for table in tables {
                if let Some(why) = corvid_ir::table_not_native(table, context.types) {
                    return Err(NotNativeReason::TableNotNative { why });
                }
            }
            for operand in corvid_ir::table_query_operands(filter, nearest, take) {
                scan_expr(operand, current_return_ty, context)?;
            }
            Ok(())
        }
        IrExprKind::BuiltinMethod {
            kind: corvid_types::BuiltinMethodKind::ListFirst | corvid_types::BuiltinMethodKind::ListLast,
            receiver,
            ..
        } if is_native_option_type(&expr.ty) => scan_expr(receiver, current_return_ty, context),
        IrExprKind::BuiltinMethod {
            kind: corvid_types::BuiltinMethodKind::ListLength, receiver, ..
        } => scan_expr(receiver, current_return_ty, context),
        // An `Upload`'s accessors: field reads of its record, and `text()`
        // read by the runtime (`upload_record` in codegen).
        IrExprKind::BuiltinMethod {
            kind:
                corvid_types::BuiltinMethodKind::UploadFilename
                | corvid_types::BuiltinMethodKind::UploadContentType
                | corvid_types::BuiltinMethodKind::UploadSize
                | corvid_types::BuiltinMethodKind::UploadBytes
                | corvid_types::BuiltinMethodKind::UploadText,
            receiver,
            ..
        } => scan_expr(receiver, current_return_ty, context),
        // Native dispatch N4 — a `Response`'s accessors.
        IrExprKind::BuiltinMethod {
            kind:
                corvid_types::BuiltinMethodKind::ResponseStatus
                | corvid_types::BuiltinMethodKind::ResponseBody
                | corvid_types::BuiltinMethodKind::ResponseHeader,
            receiver,
            args,
        } => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod { kind, receiver, args }
            if corvid_codegen_cl::native_string_map(&receiver.ty) && matches!(kind,
                corvid_types::BuiltinMethodKind::MapKeys | corvid_types::BuiltinMethodKind::MapValues |
                corvid_types::BuiltinMethodKind::MapLength | corvid_types::BuiltinMethodKind::MapContainsKey) => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod { kind, receiver, args }
            if args.len() == 1
                && (corvid_codegen_cl::native_unwrap_or(*kind, &receiver.ty, NativeTypeQuestion::Program)
                    || (*kind == corvid_types::BuiltinMethodKind::OptionOkOr
                        && corvid_codegen_cl::native_ok_or(&receiver.ty, &expr.ty, NativeTypeQuestion::Program))) => {
            scan_expr(receiver, current_return_ty, context)?;
            scan_expr(&args[0], current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind, receiver, .. }
            if corvid_codegen_cl::native_option_question(*kind, &receiver.ty, NativeTypeQuestion::Program) => {
            scan_expr(receiver, current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListContains, receiver, args }
            if args.len() == 1 && corvid_codegen_cl::lowering::supports_list_contains(&receiver.ty, &args[0].ty, context.types) => {
            scan_expr(receiver, current_return_ty, context)?;
            scan_expr(&args[0], current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListSlice, receiver, args }
            if args.len() == 2 && corvid_codegen_cl::native_list_slice(&receiver.ty) => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::MapRemove, receiver, args }
            if corvid_codegen_cl::native_map_remove(expr).is_some() => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListSort, receiver, args }
            if args.is_empty() && corvid_codegen_cl::native_list_sort(&receiver.ty).is_some() => scan_expr(receiver, current_return_ty, context),
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListReverse, receiver, args }
            if args.is_empty() && corvid_codegen_cl::native_list_slice(&receiver.ty) => scan_expr(receiver, current_return_ty, context),
        // The end of the loop native code writes for `filter`; no program
        // names it.
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListTruncate, receiver, args }
            if args.len() == 1 && corvid_codegen_cl::native_list_slice(&receiver.ty) => {
            scan_expr(receiver, current_return_ty, context)?;
            scan_expr(&args[0], current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::ListAppend, receiver, args }
            if args.len() == 1 && corvid_codegen_cl::native_list_append(&receiver.ty, &args[0].ty) => {
            scan_expr(receiver, current_return_ty, context)?;
            scan_expr(&args[0], current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind, receiver, args }
            if corvid_codegen_cl::native_numeric_conversion(*kind)
                || corvid_codegen_cl::native_number_method(*kind)
                || corvid_codegen_cl::native_string_list_join(*kind, &receiver.ty)
                || corvid_codegen_cl::native_scalar_to_string(*kind)
                || corvid_codegen_cl::native_string_method(*kind)
                || corvid_codegen_cl::native_text_method(*kind)
                || corvid_codegen_cl::is_native_decimal_method(*kind)
                || corvid_codegen_cl::is_native_time_method(*kind)
                || corvid_codegen_cl::is_native_currency_method(*kind)
                || corvid_codegen_cl::is_native_bytes_method(*kind)
                || corvid_codegen_cl::tensor_methods::is_native_tensor_method(*kind)
                || matches!(kind, corvid_types::BuiltinMethodKind::StringParseInt | corvid_types::BuiltinMethodKind::StringParseFloat | corvid_types::BuiltinMethodKind::ResultIsOk | corvid_types::BuiltinMethodKind::ResultIsErr) => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod {
            kind: corvid_types::BuiltinMethodKind::JsonDecode | corvid_types::BuiltinMethodKind::JsonDecodeStrict,
            receiver,
            ..
        } if matches!(&expr.ty, Type::Result(target, _) if corvid_codegen_cl::native_public_json_type(target, context.types)) => {
            scan_expr(receiver, current_return_ty, context)
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::JsonEncode, receiver, .. }
            if corvid_codegen_cl::native_to_json_type(&receiver.ty, context.types) =>
        {
            scan_expr(receiver, current_return_ty, context)
        }
        // A form, drawn by the runtime from each value's public JSON.
        IrExprKind::BuiltinMethod { kind, receiver, args } if corvid_codegen_cl::native_form_call(*kind, receiver, args, context.types) => {
            scan_expr(receiver, current_return_ty, context)?;
            args.iter().try_for_each(|arg| scan_expr(arg, current_return_ty, context))
        }
        IrExprKind::BuiltinMethod { kind: corvid_types::BuiltinMethodKind::RangeIntList, receiver, args } if args.len() == 1 => {
            scan_expr(receiver, current_return_ty, context)?;
            scan_expr(&args[0], current_return_ty, context)
        }
        // Asking a field's rule: the runtime reads the rule from the plan
        // of the record that declares the field, so that record must have
        // a native JSON form. A refusal names the field as the source
        // writes it.
        IrExprKind::BuiltinMethod { kind: kind @ corvid_types::BuiltinMethodKind::RuleCheck, receiver, args } => {
            let Some((owner, _)) = corvid_ir::rule_check_field(*kind, args) else {
                return Err(NotNativeReason::RuleCheckNotNative { slot: "a field".to_string() });
            };
            if !corvid_codegen_cl::native_json_encodable_type(&Type::Struct(owner), context.types) {
                return Err(NotNativeReason::RuleCheckNotNative {
                    slot: corvid_ir::rule_check_slot(context.types, *kind, args).unwrap_or_else(|| "a field".to_string()),
                });
            }
            scan_expr(receiver, current_return_ty, context)
        }
        // A builtin written as a function is named as it is written.
        IrExprKind::BuiltinMethod { kind, .. } if corvid_types::builtin_methods::builtin_function_name(*kind).is_some() => {
            Err(NotNativeReason::BuiltinMethodNotNative {
                method: format!("`{}`", corvid_types::builtin_methods::builtin_function_name(*kind).expect("checked by the guard")),
            })
        }
        IrExprKind::BuiltinMethod { kind, receiver, .. } => Err(NotNativeReason::BuiltinMethodNotNative {
            method: format!(
                "`{}` on `{}`",
                corvid_types::builtin_methods::builtin_method_name(&receiver.ty, *kind).map_or_else(|| method_name_of_kind(*kind), str::to_string),
                context.type_name(&receiver.ty)
            ),
        }),
        // A named function used as a value is asked the question the code
        // generator asks before it makes one, so a type native code does
        // not pass is refused here, where it is used.
        IrExprKind::Decl { .. }
            if matches!(expr.ty, Type::Function { .. })
                && !corvid_codegen_cl::native_function_type(&expr.ty, NativeTypeQuestion::Program) =>
        {
            Err(NotNativeReason::FunctionValueNotNative { ty: context.type_name(&expr.ty) })
        }
        IrExprKind::Literal(_) | IrExprKind::Local { .. } | IrExprKind::Decl { .. } => Ok(()),
        IrExprKind::Call {
            kind,
            callee_name,
            args,
        } => {
            match kind {
                // A model's `Outputs` is its record by now (`model_outputs_record`),
                // the one model answer that is a record.
                IrCallKind::Model { .. } if matches!(expr.ty, Type::Tensor { .. } | Type::Struct(_)) => {}
                // NL-3a: a tokenizer the program's own file imports.
                IrCallKind::Tokenizer { .. } => {}
                // NL-3b: `embed` on a hosted model the program declares or a
                // local one its own file imports (other imports are refused
                // where they are imported).
                IrCallKind::Embed { .. } => {}
                // NL-3c: hosted speech and images on a declared model.
                IrCallKind::Speak { .. } | IrCallKind::Draw { .. } => {}
                IrCallKind::Model { name, .. }
                | IrCallKind::Transcribe { name, .. } | IrCallKind::Rerank { name, .. }
                | IrCallKind::TranscribeHosted { model: name } => {
                    return Err(NotNativeReason::ModelImport { file: name.clone() });
                }
                IrCallKind::EnumConstructor { .. } => {}
                IrCallKind::ClosureLocal { signature, .. } if corvid_codegen_cl::native_function_type(signature, NativeTypeQuestion::Program) => {}
                IrCallKind::ClosureLocal { signature, .. } => {
                    return Err(NotNativeReason::FunctionValueNotNative { ty: context.type_name(signature) })
                }
                IrCallKind::ClosureValue { signature } if corvid_codegen_cl::native_function_type(signature, NativeTypeQuestion::Program) => {}
                IrCallKind::ClosureValue { signature } => {
                    return Err(NotNativeReason::FunctionValueNotNative { ty: context.type_name(signature) })
                }
                // A connector operation is a runtime-owned call; it needs
                // no tools library, only a native JSON shape.
                IrCallKind::Tool { def_id, .. } if connector_native_problem(*def_id, context).is_some() => {
                    if let Some(Err(reason)) = connector_native_problem(*def_id, context) {
                        return Err(NotNativeReason::ConnectorNotNative { operation: callee_name.clone(), reason });
                    }
                    for a in args {
                        scan_expr(a, current_return_ty, context)?;
                    }
                    return Ok(());
                }
                // A tool the runtime implements is a runtime-owned call
                // too (N2): no tools library, and its text-scalar types
                // (an `Instant`) cross as public JSON.
                IrCallKind::Tool { def_id, .. } if runtime_tool_is_native(*def_id, context).is_some() => {
                    if runtime_tool_is_native(*def_id, context) == Some(false) {
                        return Err(NotNativeReason::RuntimeToolNotNative { name: callee_name.clone() });
                    }
                    for a in args {
                        scan_expr(a, current_return_ty, context)?;
                    }
                    return Ok(());
                }
                // A standard module's tool is the runtime's own, not a
                // tools library's; one native code does not run is refused
                // by its module. The scan's first pass finds these before
                // any `match` on what they answer is judged.
                IrCallKind::Tool { .. } if interpreter_only_standard_tool(callee_name).is_some() => {
                    return Err(interpreter_only_standard_tool(callee_name).expect("checked above"));
                }
                IrCallKind::Tool { .. } if !context.has_tools_lib => {
                    return Err(NotNativeReason::ToolCall {
                        name: callee_name.clone(),
                    })
                }
                // A tool of the program's own is a runtime-owned call too
                // (native scalar boundaries B2b): its arguments and answer
                // cross in the public JSON form, secrets redacted and
                // revealed and text-held scalars checked, so it needs only
                // a native JSON form for each.
                IrCallKind::Tool { def_id, .. } if !user_tool_is_native(*def_id, context) => {
                    return Err(NotNativeReason::ToolTypeNotNative { name: callee_name.clone() })
                }
                // A prompt the model may call functions through runs the
                // runtime's one conversation on both engines; native code
                // asks codegen's own rule which calls it builds.
                IrCallKind::Prompt { def_id, .. }
                    if prompt_function_refusal(*def_id, context).is_some() =>
                {
                    let why = prompt_function_refusal(*def_id, context).expect("checked above");
                    return Err(NotNativeReason::PromptFunctionNotNative { why });
                }
                // A prompt clause native code does not honour sends the
                // program to the interpreter, by name, never degraded.
                // An `adversarial:` prompt runs natively when the three
                // prompts of its pipeline do.
                IrCallKind::Prompt { def_id, .. } if adversarial_stage_refusal(*def_id, context).is_some() => {
                    let (prompt, clause) = adversarial_stage_refusal(*def_id, context).expect("checked above");
                    return Err(NotNativeReason::PromptClauseNotNative { prompt, clause });
                }
                IrCallKind::Prompt { def_id, .. }
                    if context
                        .prompts
                        .iter()
                        .find(|prompt| prompt.id == *def_id)
                        .and_then(|prompt| corvid_codegen_cl::prompt_support::native_prompt_refusal(prompt, context.types))
                        .is_some() =>
                {
                    let prompt = context.prompts.iter().find(|prompt| prompt.id == *def_id).expect("checked above");
                    return Err(NotNativeReason::PromptClauseNotNative {
                        prompt: prompt.name.clone(),
                        clause: corvid_codegen_cl::prompt_support::native_prompt_refusal(prompt, context.types).expect("checked above").to_string(),
                    });
                }
                IrCallKind::Prompt { .. } => {
                    // Prompt calls compile and run natively: arguments and
                    // replies cross in the public JSON form through the
                    // embedded plan (B1b), so any type with a native JSON
                    // form may cross. The runtime ships the LLM adapters.
                    // The reply is decoded; an argument is only encoded, so
                    // it may hold a grounded value, shown with its sources.
                    let shown = |ty: &Type| match ty {
                        Type::Grounded(inner) => (**inner).clone(),
                        other => other.clone(),
                    };
                    // A stream of text is read piece by piece, as text.
                    let reply = corvid_codegen_cl::native_stream_item(&expr.ty).cloned().unwrap_or_else(|| shown(&expr.ty));
                    let refused = (!corvid_codegen_cl::native_prompt_reply_type(&reply, context.types)).then_some(reply).or_else(|| {
                        // A function is given to the model as a definition,
                        // not as data; the rule above decided it.
                        args.iter()
                            .filter(|arg| !matches!(arg.ty, Type::Function { .. }))
                            .map(|arg| shown(&arg.ty))
                            .find(|ty| !corvid_codegen_cl::native_prompt_argument_type(ty, context.types))
                    });
                    if let Some(ty) = refused {
                        return Err(NotNativeReason::PromptTypeNotNative {
                            name: callee_name.clone(),
                            type_name: ty.display_name(),
                        });
                    }
                }
                IrCallKind::Tool { .. }
                | IrCallKind::Agent { .. }
                | IrCallKind::Fixture { .. }
                | IrCallKind::StructConstructor { .. }
                | IrCallKind::Unknown => {}
            }
            if matches!(kind, IrCallKind::Fixture { .. }) {
                return Err(NotNativeReason::TestFixtureNotNative {
                    name: callee_name.clone(),
                });
            }
            for a in args {
                scan_expr(a, current_return_ty, context)?;
            }
            Ok(())
        }
        IrExprKind::FieldAccess { target, .. } => scan_expr(target, current_return_ty, context),
        IrExprKind::UnwrapGrounded { value } => scan_expr(value, current_return_ty, context),
        IrExprKind::Index { target, index } => {
            // A read out of a grounded map answers a grounded `Option`
            // with the map's sources (native grounded option GO-3); the
            // code generator says which such reads it runs.
            if matches!(&target.ty, Type::Grounded(inner) if matches!(inner.as_ref(), Type::Map(_, _)))
                && corvid_codegen_cl::grounded_map_read(expr).is_none()
            {
                return Err(NotNativeReason::UnsupportedMap {
                    why: format!(
                        "a built program reads a grounded map only when it is a map it holds with `String` keys, read by a `String` key; this reads a `{}` by a `{}`",
                        context.type_name(&target.ty),
                        context.type_name(&index.ty)
                    ),
                });
            }
            scan_expr(target, current_return_ty, context)?;
            scan_expr(index, current_return_ty, context)
        }
        IrExprKind::BinOp { op, left, right } | IrExprKind::WrappingBinOp { op, left, right } => {
            if corvid_codegen_cl::lowering::uses_structural_equality(*op, &left.ty)
                && !corvid_codegen_cl::lowering::supports_structural_comparison(*op, left, right, context.types) {
                return Err(NotNativeReason::UnsupportedEquality);
            }
            scan_expr(left, current_return_ty, context)?;
            scan_expr(right, current_return_ty, context)
        }
        IrExprKind::UnOp { operand, .. } | IrExprKind::WrappingUnOp { operand, .. } => {
            scan_expr(operand, current_return_ty, context)
        }
        IrExprKind::List { items } => {
            for it in items {
                scan_expr(it, current_return_ty, context)?;
            }
            Ok(())
        }
        IrExprKind::WeakNew { strong } => scan_expr(strong, current_return_ty, context),
        IrExprKind::WeakUpgrade { weak } => scan_expr(weak, current_return_ty, context),
        // Stream fan-out runs in native code
        // (`corvid-codegen-cl/src/lowering/expr/stream_fan_out.rs`).
        IrExprKind::StreamSplitBy { stream, .. } | IrExprKind::StreamOrderedBy { stream, .. } => {
            scan_expr(stream, current_return_ty, context)
        }
        IrExprKind::StreamMerge { groups, .. } => scan_expr(groups, current_return_ty, context),
        IrExprKind::StreamResumeToken { stream } => {
            scan_expr(stream, current_return_ty, context)?;
            Err(NotNativeReason::StreamLoweringNotImplemented)
        }
        IrExprKind::ResumeStream { token, .. } => {
            scan_expr(token, current_return_ty, context)?;
            Err(NotNativeReason::StreamLoweringNotImplemented)
        }
        // Tagged-union/retry nodes are accepted only for the current
        // native subset. Recurse into sub-expressions first so any
        // nested tool/prompt calls still get reported correctly.
        IrExprKind::OptionSome { inner } => {
            scan_expr(inner, current_return_ty, context)?;
            if is_native_option_expr_type(&expr.ty) {
                Ok(())
            } else {
                Err(NotNativeReason::TaggedUnionRetryNotNative)
            }
        }
        IrExprKind::ResultOk { inner } | IrExprKind::ResultErr { inner } => {
            scan_expr(inner, current_return_ty, context)?;
            if is_native_result_type(&expr.ty) {
                Ok(())
            } else {
                Err(NotNativeReason::TaggedUnionRetryNotNative)
            }
        }
        IrExprKind::OptionNone => {
            if is_native_option_expr_type(&expr.ty) {
                Ok(())
            } else {
                Err(NotNativeReason::TaggedUnionRetryNotNative)
            }
        }
        IrExprKind::TryPropagate { inner } => {
            scan_expr(inner, current_return_ty, context)?;
            match &inner.ty {
                Type::Option(_) => {
                    if is_native_option_expr_type(&inner.ty)
                        && is_native_option_expr_type(current_return_ty)
                    {
                        Ok(())
                    } else {
                        Err(NotNativeReason::TaggedUnionRetryNotNative)
                    }
                }
                Type::Result(_, _) => {
                    if is_native_result_type(&inner.ty) {
                        if let Type::Result(_, outer_err) = current_return_ty {
                            if is_native_result_type(current_return_ty) {
                                if let Type::Result(_, inner_err) = &inner.ty {
                                    if same_native_layout(outer_err, inner_err) {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                    Err(NotNativeReason::TaggedUnionRetryNotNative)
                }
                _ => Err(NotNativeReason::TaggedUnionRetryNotNative),
            }
        }
        IrExprKind::TrustBoundary { inner } => scan_expr(inner, current_return_ty, context),
        // Built only by native lowering, after this check runs.
        IrExprKind::Outage(_) => Ok(()),
        IrExprKind::TryRetry { body, fallback, .. } if context.outages.catches_natively(expr) => {
            scan_expr(body, current_return_ty, context)?;
            match fallback {
                Some(fallback) => scan_expr(fallback, current_return_ty, context),
                None => Ok(()),
            }
        }
        IrExprKind::TryRetry { body, timeout_ms, fallback, .. } if fallback.is_some() || timeout_ms.is_some() => {
            Err(NotNativeReason::TryElseNotNative {
                reason: context
                    .outages
                    .try_refusal(body)
                    .unwrap_or_else(|| "it cannot be lowered natively".to_string()),
            })
        }
        IrExprKind::TryRetry { body, .. } => {
            scan_expr(body, current_return_ty, context)?;
            if &body.ty == &expr.ty
                && (is_native_result_type(&body.ty) || is_native_option_expr_type(&body.ty))
            {
                Ok(())
            } else {
                Err(NotNativeReason::TaggedUnionRetryNotNative)
            }
        }
        IrExprKind::Replay { .. } => Err(NotNativeReason::ReplayPrimitiveNotNative),
        IrExprKind::Ask { .. } | IrExprKind::Choose { .. } => {
            Err(NotNativeReason::HumanBoundaryNotNative)
        }
    }
}

/// Why native code does not run this function-calling prompt call, if it
/// does not.
fn prompt_function_refusal(def_id: corvid_resolve::DefId, context: ScanContext<'_>) -> Option<String> {
    let prompt = context.prompts.iter().find(|prompt| prompt.id == def_id)?;
    corvid_codegen_cl::prompt_functions_support::prompt_functions_refusal(prompt, context.types)
}

#[cfg(test)]
mod tests {
    use super::{method_name_of_kind, native_ability, native_ability_with_tools, native_refusal, NotNativeReason};
    use corvid_ast::Span;
    use corvid_ir::{IrAgent, IrBlock, IrFile};
    use corvid_resolve::DefId;
    use corvid_types::Type;

    const DESK: &str = "identity staff:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed(\"desk\")
    roles:
        reviewer: \"desk.use\"

action close_ticket(id: Int, by: Caller) -> Int requires permission(\"desk.use\"):
    return id

";

    /// A program that declares an action taking a `Caller` builds as
    /// native code: the action checks its caller on entry, as in the
    /// interpreter. It was refused for the declaration alone.
    #[test]
    fn a_program_with_an_action_that_takes_a_caller_is_native() {
        let source = format!("{DESK}agent main() -> Int:\n    return 7\n");
        let ir = crate::compile_to_ir(&source).expect("a program with a caller action");
        assert_eq!(native_ability(&ir), Ok(()));
    }

    /// The entry agent cannot take a `Caller`: a built program starts
    /// from its command line, which cannot carry one.
    #[test]
    fn an_entry_agent_that_takes_a_caller_is_refused_by_name() {
        let source = format!("{DESK}agent main(by: Caller) -> Int:\n    return close_ticket(7, by)\n");
        let ir = crate::compile_to_ir(&source).expect("a main that takes a caller");
        let refusal = native_refusal(&ir, false).expect_err("a command line cannot carry a caller");
        assert_eq!(refusal.reason, NotNativeReason::CallerNotNative { agent: "main".into() });
        let described = refusal.describe(&ir, std::path::Path::new("main.cor"), &source);
        assert!(described.contains("a command line cannot carry one"), "{described}");
    }

    /// A refusal names a type the rewrites made a record of as the author
    /// wrote it (market readiness, item 418). It said `Map<Response, Int>`
    /// and `Response` keys for a `Map<Response<String>, Int>`.
    #[test]
    fn a_refusal_names_a_rewritten_type_with_its_arguments() {
        let source = "agent main() -> Int:\n    seen: Map<Response<String>, Int> = {}\n    return 1\n";
        let ir = crate::compile_to_ir(source).expect("a program holding a map keyed by a response");
        let refusal = native_refusal(&ir, false).expect_err("a response is not a native map key");
        let described = refusal.describe(&ir, std::path::Path::new("main.cor"), source);
        assert!(described.contains("a `Map<Response<String>, Int>` has `Response<String>` keys"), "{described}");
    }

    /// A refusal found in an arm the compiler lifted into an agent of its
    /// own is held by the agent the author wrote, by its id.
    #[test]
    fn a_refusal_in_a_lifted_arm_is_held_by_its_author_s_agent() {
        let source = "prompt tally(share: String) -> String:
    \"Tally {share}\"

agent main(name: Option<String>) -> Float:
    return match name:
        Some(n) -> tally(n).confidence() + 1.0
        None -> 0.0
";
        let ir = crate::compile_to_ir(source).expect("a program with a failing arm");
        let lifted = corvid_codegen_cl::outage_lift::lift_failing_arms(&ir).expect("the arm is lifted");
        assert!(lifted.agents.iter().any(|agent| agent.name.starts_with("__corvid_main_arm_")), "the arm is an agent of its own");
        let refusal = native_refusal(&ir, false).expect_err("`confidence` is not native yet");
        let main = ir.agents.iter().find(|agent| agent.name == "main").expect("main").id;
        assert_eq!(refusal.agent, Some(main), "the author's `main` holds it, not the lifted arm");
        assert!(refusal.describe(&ir, std::path::Path::new("main.cor"), source).ends_with("(in `main`, line 6)"));
    }

    /// A refusal says where it was found (market readiness, item 12):
    /// the agent and the line of the expression, and the method by name.
    /// It named "a builtin method" and no place.
    #[test]
    fn a_refusal_names_the_method_the_agent_and_the_line() {
        let source = "prompt classify(ticket: String) -> String:
    \"Classify {ticket}\"

agent main() -> Float:
    seen = {\"b\": 1, \"a\": 2}
    sure = classify(\"x\").confidence()
    return sure
";
        let ir = crate::compile_to_ir(source).expect("a program that reads a confidence");
        let refusal = native_refusal(&ir, false).expect_err("`confidence` is not native yet");
        assert_eq!(refusal.agent_name(&ir), Some("main"));
        let described = refusal.describe(&ir, std::path::Path::new("main.cor"), source);
        assert!(described.contains("`confidence` on `"), "{described}");
        assert!(described.ends_with("(in `main`, line 6)"), "{described}");
        // The reason alone is unchanged for callers that match on it.
        assert_eq!(native_ability(&ir).expect_err("not native"), refusal.reason);
    }

    /// In a program of several files, a refusal in an imported module's
    /// agent names that module and its line, and one in the program's own
    /// file still gives its line (market readiness, item 12). With an
    /// import, only the agent was named.
    #[test]
    fn a_refusal_in_a_program_of_several_files_names_the_file_and_the_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("main.cor");
        let module = dir.path().join("lib").join("helpers.cor");
        std::fs::create_dir_all(module.parent().unwrap()).unwrap();
        std::fs::write(
            &module,
            "prompt classify(ticket: String) -> String:\n    \"Classify {ticket}\"\n\npublic agent sure_of(ticket: String) -> Float:\n    return classify(ticket).confidence()\n",
        )
        .unwrap();
        let in_module = "import \"./lib/helpers\" use sure_of\n\nagent main() -> Float:\n    return sure_of(\"x\")\n";
        let ir = crate::compile_to_ir_with_config_at_path(in_module, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("`confidence` is not native yet");
        let described = refusal.describe(&ir, &root, in_module);
        assert!(described.ends_with("(in `sure_of`, lib/helpers.cor line 5)"), "{described}");
        let located = refusal.location(&ir, in_module).expect("placed in the module");
        assert_eq!(located.module, Some(std::fs::canonicalize(&module).unwrap()));
        assert!(located.source[located.span.start..].starts_with("classify(ticket).confidence()"), "{}", &located.source[located.span.start..]);

        std::fs::write(&module, "public agent seven() -> Int:\n    return 7\n").unwrap();
        let in_root = "import \"./lib/helpers\" use seven\n\nprompt classify(ticket: String) -> String:\n    \"Classify {ticket}\"\n\nagent main() -> Float:\n    n = seven()\n    return classify(\"x\").confidence()\n";
        let ir = crate::compile_to_ir_with_config_at_path(in_root, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("`confidence` is not native yet");
        let described = refusal.describe(&ir, &root, in_root);
        assert!(described.ends_with("(in `main`, line 8)"), "{described}");
        assert!(refusal.location(&ir, in_root).is_some_and(|located| located.module.is_none()));
    }

    /// A refusal of a declaration (a grounded number in a type's field)
    /// names the module the declaration is in and its line, and the agent
    /// of a refusal in a body is named in a program of several files too
    /// (market readiness, item 298). Both used to name no place with an
    /// import. A name declared in two files names none, never a wrong one.
    #[test]
    fn a_refused_declaration_in_a_program_of_several_files_names_its_file_and_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("main.cor");
        let module = dir.path().join("lib").join("shapes.cor");
        std::fs::create_dir_all(module.parent().unwrap()).unwrap();
        std::fs::write(&module, "public agent seven() -> Int:\n    return 7\n\npublic type Basket:\n    totals: Map<String, Grounded<Int>>\n").unwrap();
        let source = "import \"./lib/shapes\" use seven\n\nagent main() -> Int:\n    return seven()\n";
        let ir = crate::compile_to_ir_with_config_at_path(source, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("a grounded number in a map field is not native yet");
        let described = refusal.describe(&ir, &root, source);
        assert!(described.contains("a field of `Basket`"), "{described}");
        assert!(described.ends_with("(lib/shapes.cor line 4)"), "{described}");

        // A grounded use in the root file's body, with a module imported,
        // names its agent and line.
        std::fs::write(&module, "public agent seven() -> Int:\n    return 7\n").unwrap();
        let in_body = "import \"./lib/shapes\" use seven\n\ntool grounded_echo(s: String) -> Grounded<Int>\n\nagent main() -> Int:\n    n = seven()\n    g = grounded_echo(\"4\")\n    items = [g, g]\n    items.map(x -> x)\n    return n\n";
        let ir = crate::compile_to_ir_with_config_at_path(in_body, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("mapping grounded numbers is not native yet");
        assert!(refusal.describe(&ir, &root, in_body).ends_with("(in `main`, line 9)"), "{}", refusal.describe(&ir, &root, in_body));

        // An uncertain value in a module's type is placed there too.
        std::fs::write(&module, "public agent seven() -> Int:\n    return 7\n\npublic type Guess:\n    value: Uncertain<String>\n").unwrap();
        let ir = crate::compile_to_ir_with_config_at_path(source, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("an uncertain value in JSON is not native yet");
        assert!(refusal.describe(&ir, &root, source).ends_with("(lib/shapes.cor line 4)"), "{}", refusal.describe(&ir, &root, source));

        // The same type name in both files: which one is not known.
        std::fs::write(&module, "public agent seven() -> Int:\n    return 7\n\npublic type Basket:\n    totals: Map<String, Grounded<Int>>\n").unwrap();
        let both = "import \"./lib/shapes\" use seven\n\ntype Basket:\n    totals: Map<String, Grounded<Int>>\n\nagent main() -> Int:\n    return seven()\n";
        let ir = crate::compile_to_ir_with_config_at_path(both, &root, None).expect("a program of two files");
        let refusal = native_refusal(&ir, false).expect_err("a grounded number in a map field is not native yet");
        assert!(refusal.location(&ir, both).is_none(), "a name in two files is given no place");
    }

    /// A method the table does not find by its receiver is named by its
    /// kind, in the form methods are written in.
    #[test]
    fn a_method_is_named_from_its_kind_when_its_receiver_does_not_find_it() {
        assert_eq!(method_name_of_kind(corvid_types::BuiltinMethodKind::JsonDecodeStrict), "json_decode_strict");
        assert_eq!(method_name_of_kind(corvid_types::BuiltinMethodKind::Confidence), "confidence");
    }

    /// A reason in a declaration names where the declaration is written:
    /// an action by its agent and line (market readiness, item 298). It
    /// named no place.
    #[test]
    fn a_refusal_of_an_actions_json_names_its_line() {
        let source = "action guess(ticket: String) -> Uncertain<String> requires anyone:
    return ticket

agent main() -> Int:
    return 1
";
        let ir = crate::compile_to_ir(source).expect("an action answering an uncertain value");
        let refusal = native_refusal(&ir, false).expect_err("not native yet");
        assert_eq!(refusal.describe(&ir, std::path::Path::new("main.cor"), source), format!("{} (in `guess`, line 1)", refusal.reason));
    }

    /// `unwrap_or` on a plain `Option` and a plain `Result` is native.
    #[test]
    fn unwrap_or_is_native_on_a_plain_option_and_result() {
        let ir = crate::compile_to_ir(r#"
agent main() -> Int:
    rows = {"a": [1, 2]}
    return rows["a"].unwrap_or([]).length() + "7".parse_int().unwrap_or(0)
"#).expect("a valid program");
        native_ability(&ir).expect("a lookup with a fallback is native");
    }

    /// A conflict a program builds, carries in a `Result` and reads with
    /// a `match` is native. One that comes from a table write is still
    /// refused, for the table.
    #[test]
    fn a_conflict_built_and_matched_is_native() {
        let ir = crate::compile_to_ir(r#"
type Book:
    title: String

calc told(result: Result<Book, Conflict<Book>>) -> String:
    return match result:
        Ok(saved) -> saved.title
        Err(Changed(current)) -> current.title
        Err(Deleted) -> "removed"
        Err(Taken(holder)) -> holder.title

agent main() -> String:
    return told(Err(Taken(Book("Emma"))))
"#).expect("a valid program");
        native_ability(&ir).expect("a conflict built and matched is native");
    }

    /// A named function passed as a value, taking text and returning a
    /// record, and called in a `match` arm: the shape `std:ui`'s
    /// `recover_view` has. Native code runs it.
    #[test]
    fn a_named_function_passed_as_a_value_is_native() {
        let ir = crate::compile_to_ir(r#"
type View:
    html: String

calc shown(reason: String) -> View:
    return View("<p>" + reason + "</p>")

calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered

agent main() -> String:
    return recover(Err("gone"), shown).html
"#).expect("a valid program");
        native_ability(&ir).expect("a named function as a value is native");
    }

    /// A function value of a type native code does not pass is refused
    /// where it is used, by its type. Before, the check let a named
    /// function through whatever its type and the build failed later.
    #[test]
    fn a_function_value_of_a_type_native_code_does_not_pass_is_refused_by_its_type() {
        let ir = crate::compile_to_ir(r#"
agent main() -> Int:
    return run(counted)

calc run(f: (Map<Float, Int>) -> Int) -> Int:
    return f({1.5: 2})

calc counted(numbers: Map<Float, Int>) -> Int:
    return numbers.length()
"#).expect("a valid program");
        let refused = native_ability(&ir).expect_err("a map keyed by fractions is not native").to_string();
        assert_eq!(
            refused,
            "program uses a function of type `(Map<Float, Int>) -> Int` as a value, which native code does not run yet; it runs on the interpreter (`corvid run --target interp`)"
        );
    }

    /// A lambda over text and a record, holding a name from around it, is
    /// native: its body is lifted into a function of its own.
    #[test]
    fn a_lambda_over_text_and_records_is_native() {
        let ir = crate::compile_to_ir(r#"
type View:
    html: String

calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered

agent main() -> String:
    mark = "!"
    return recover(Err("gone"), reason -> View("<p>" + reason + mark + "</p>")).html
"#).expect("a valid program");
        native_ability(&ir).expect("a lambda over text and records is native");
    }

    /// A lambda of a type native code does not pass is refused by its type.
    #[test]
    fn a_lambda_of_a_type_native_code_does_not_pass_is_refused_by_its_type() {
        let ir = crate::compile_to_ir(r#"
agent main() -> Int:
    return run(numbers -> numbers.length())

calc run(f: (Map<Float, Int>) -> Int) -> Int:
    return f({1.5: 2})
"#).expect("a valid program");
        let refused = native_ability(&ir).expect_err("a map keyed by fractions is not native").to_string();
        assert_eq!(
            refused,
            "program uses a function of type `(Map<Float, Int>) -> Int` as a value, which native code does not run yet; it runs on the interpreter (`corvid run --target interp`)"
        );
    }

    /// A lambda bound to a name with no type written, whose parameter's
    /// type the checker cannot fix from its calls (here a call's argument
    /// is a sum), has no types native code can read; the refusal says
    /// what to write. Before, it named the type as
    /// `(<unknown>) -> <unknown>`.
    #[test]
    fn a_lambda_bound_without_a_type_is_refused_saying_what_to_write() {
        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    mark = "!"
    loud = text -> text + mark
    return loud(mark + "a")
"#).expect("a valid program");
        let refused = native_ability(&ir).expect_err("the lambda's types are not written").to_string();
        assert_eq!(
            refused,
            "program binds a lambda to a name without writing its type, which native code does not run yet; write the type (`loud: (String) -> String = text -> text + \"!\"`) or run on the interpreter (`corvid run --target interp`)"
        );
    }

    /// A local bound again with a value of another type in its own block
    /// is native: the second binding is a local of its own.
    #[test]
    fn a_local_bound_again_with_another_type_is_native() {
        let ir = crate::compile_to_ir(r#"
agent main() -> Bool:
    word = 1
    word = "a" + "b"
    return word == "ab"
"#).expect("a valid program");
        native_ability(&ir).expect("a rebinding in the local's own block is native");
    }

    /// A `None` filled in inside a branch and read after it is one local,
    /// as it always was: the two bindings are one type to the checker.
    #[test]
    fn a_none_filled_in_inside_a_branch_is_native() {
        let ir = crate::compile_to_ir(r#"
agent main(flag: Bool) -> Int:
    found = None
    if flag:
        found = Some(41)
    return found.unwrap_or(0)
"#).expect("a valid program");
        native_ability(&ir).expect("filling in a `None` is not another type");
    }

    /// The checker's error for `source`: its code and sentence.
    fn checker_refusal(source: &str) -> (&'static str, String) {
        let refused = crate::compile_to_ir(source).expect_err("the checker refuses it");
        let first = refused.first().expect("one error");
        (first.code, first.message.clone())
    }

    /// A local bound before a branch and given another type inside it is
    /// refused by the checker, before native code is asked: which binding
    /// the read after the branch sees depends on the path.
    #[test]
    fn a_local_retyped_in_a_branch_and_read_after_it_is_refused_by_the_checker() {
        assert_eq!(
            checker_refusal(
                r#"
agent main(flag: Bool) -> String:
    word = 1
    if flag:
        word = "a" + "b"
    return word
"#
            ),
            ("E0271", "`word` holds `Int`, and inside this `if` it would hold `String`".to_string())
        );
    }

    /// A local bound before a loop and given another type inside it is
    /// refused by the checker: the loop's next pass would read the other
    /// type.
    #[test]
    fn a_local_retyped_inside_a_loop_is_refused_by_the_checker() {
        assert_eq!(
            checker_refusal(
                r#"
agent main() -> Int:
    total = 0
    word = 1
    for n in [1, 2]:
        total = total + n
        word = "x"
    return total
"#
            ),
            ("E0271", "`word` holds `Int`, and inside this `for` loop it would hold `String`".to_string())
        );
    }

    /// A local first bound inside a branch, given another type there and
    /// read after the branch, checks: on every path it holds a `String`.
    /// Native code runs it: the binding that ends the branch keeps the
    /// name's own local, so the read after the branch names it.
    #[test]
    fn a_local_first_bound_and_retyped_in_a_branch_then_read_after_it_is_native() {
        let ir = crate::compile_to_ir(r#"
agent main(flag: Bool) -> Int:
    if flag:
        word = 1
        word = "ab"
    else:
        word = "c"
    return word.length()
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// A lambda bound to a name with no type written is native when the
    /// checker fixes its parameter's type from its calls: each argument is
    /// a literal or a name already bound.
    #[test]
    fn a_lambda_given_to_a_prompt_in_a_return_is_native() {
        // The call stands under the `UnwrapGrounded` a returned prompt
        // answer is read through; the lambda is still lifted.
        let ir = crate::compile_to_ir(r#"
prompt adder(question: String, add: (Int, Int) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    return adder("What is 3 and 3?", (a, b) -> a + b)
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// A function held in a local is given to a prompt in native code: its
    /// parameters are named by the value, as on the interpreter.
    #[test]
    fn a_function_held_in_a_local_given_to_a_prompt_is_native() {
        let ir = crate::compile_to_ir(r#"
calc twice(n: Int) -> Int:
    return n * 2

prompt helper(question: String, f: (Int) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    g = twice
    return helper("Double 2?", g)
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// A function-calling prompt native code cannot run yet is refused by
    /// name, saying why.
    #[test]
    fn a_function_calling_prompt_native_code_cannot_run_is_refused_by_name() {
        let ir = crate::compile_to_ir(r#"
calc twice(n: Int) -> Int:
    return n * 2

prompt helper(question: String, f: (Int) -> Int) -> String:
    """Answer {question} with {f}."""

agent main() -> String:
    return helper("Double 2?", twice)
"#).expect("a valid program");
        let refused = native_ability(&ir).map_err(|refused| refused.to_string()).unwrap_err();
        assert!(refused.contains("shows its function `f` in its text"), "{refused}");
    }

    #[test]
    fn a_lambda_bound_without_a_type_is_native_when_its_calls_fix_it() {
        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    mark = "!"
    word = "b"
    loud = text -> text + mark
    return loud("a") + loud(word)
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// A function read from a list and one a call returns are called
    /// where they are read, in native code.
    #[test]
    fn a_call_of_a_function_that_is_not_a_name_is_native() {
        let ir = crate::compile_to_ir(r#"
calc double(n: Int) -> Int:
    return n * 2

calc make(mark: String) -> (String) -> String:
    return text -> text + mark

agent main() -> String:
    steps = [double]
    return make("!")("a") + steps[0](2).to_string()
"#).expect("a valid program");
        native_ability(&ir).expect("a call of a function that is not a name is native");
    }

    /// `map`, `filter`, `any`, `all` and `fold` with a function, on a
    /// list of text, are native: each becomes a loop the compiler writes.
    #[test]
    fn list_methods_with_a_function_on_a_list_of_text_are_native() {
        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    mark = "!"
    names = ["ada", "bo"]
    loud = names.map(name -> name + mark)
    long = names.filter(name -> name.length() > 2)
    found = names.any(name -> name == "bo") and names.all(name -> name.length() > 1)
    return names.fold(mark, (so_far, name) -> so_far + name) + loud[0] + long[0] + found.to_string()
"#).expect("a valid program");
        native_ability(&ir).expect("list methods with a function are native on a list of text");
    }

    /// Each guard that passes a failure on copies the arms after it when
    /// it moves into its arm, so the copies double with each one. Four are
    /// run; five are refused by name, not built into thirty-one copies.
    #[test]
    fn a_match_with_too_many_guards_passing_a_failure_on_is_refused_by_name() {
        let four = crate::compile_to_ir(r#"
agent parsed(text: String) -> Result<Int, String>:
    return Ok(text.length())

agent picked(found: Option<String>) -> Result<Int, String>:
    return match found:
        Some(t) if parsed(t)? > 0 -> Ok(0)
        Some(t) if parsed(t)? > 1 -> Ok(1)
        Some(t) if parsed(t)? > 2 -> Ok(2)
        Some(t) if parsed(t)? > 3 -> Ok(3)
        _ -> Ok(-1)
"#).expect("a valid program");
        assert!(native_ability(&four).is_ok(), "{:?}", native_ability(&four).err().map(|e| e.to_string()));
        let five = crate::compile_to_ir(r#"
agent parsed(text: String) -> Result<Int, String>:
    return Ok(text.length())

agent picked(found: Option<String>) -> Result<Int, String>:
    return match found:
        Some(t) if parsed(t)? > 0 -> Ok(0)
        Some(t) if parsed(t)? > 1 -> Ok(1)
        Some(t) if parsed(t)? > 2 -> Ok(2)
        Some(t) if parsed(t)? > 3 -> Ok(3)
        Some(t) if parsed(t)? > 4 -> Ok(4)
        _ -> Ok(-1)
"#).expect("a valid program");
        let refused = native_ability(&five).expect_err("five guards pass a failure on").to_string();
        assert_eq!(
            refused,
            "program has a `match` on `Option<String>` with 5 arms whose guards pass a failure on with `?`, where native code runs at most 4; pass some of them on before the `match`; it runs on the interpreter (`corvid run --target interp`)"
        );
    }

    #[test]
    fn a_match_native_code_does_not_run_is_refused_naming_its_arm() {
        let ir = crate::compile_to_ir(r#"
agent parsed(text: String) -> Result<Int, String>:
    return Ok(text.length())

agent counted(found: Option<String>, xs: List<Int>) -> Int:
    return match found:
        Some(text) -> match xs:
            _ -> 1
        None -> 0
"#).expect("a valid program");
        let refused = native_ability(&ir).expect_err("an arm holds a `match` on a list").to_string();
        assert_eq!(
            refused,
            "program has a `match` on `Option<String>` whose `Some(...)` arm holds another `match` in its body, which native code does not run in a `match` arm yet; it runs on the interpreter (`corvid run --target interp`)"
        );
    }

    #[test]
    fn a_method_native_code_does_not_run_names_a_record_as_declared() {
        let ir = crate::compile_to_ir(r#"
type Note:
    text: String

prompt write(topic: String) -> Note:
    "Write a note about {topic}"

agent kept() -> Float:
    return write("birds").confidence()
"#).expect("a valid program");
        let refused = native_ability(&ir).expect_err("the confidence of a record").to_string();
        assert_eq!(refused, "program calls `confidence` on `Note`, which native code does not run yet");
    }

    #[test]
    fn an_mcp_call_is_native_with_or_without_a_tools_library() {
        let ir = crate::compile_to_ir(r#"
tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String>
agent main() -> String:
    found = mcp_call("search", "lookup", "{}")
    return "done"
"#).expect("valid program calling an MCP server");
        for with_tools in [false, true] {
            assert_eq!(native_ability_with_tools(&ir, with_tools), Ok(()), "with a tools library: {with_tools}");
        }
    }

    #[test]
    fn tool_library_does_not_hide_later_interpreter_requirements() {
        let ir = crate::compile_to_ir(r#"
tool fetch() -> String
agent main() -> Int:
    value = fetch()
    seen = {value: 1, "other": 2}
    if seen.length() > 5:
        return 0
    return seen.length() + mark(value)

prompt grade(text: String) -> String:
    "Grade {text}"

agent mark(text: String) -> Int:
    if grade(text).confidence() > 0.5:
        return 1
    return 0
"#).expect("valid program using a tool and reading a confidence");
        assert!(matches!(native_ability(&ir), Err(NotNativeReason::ToolCall { .. })));
        assert!(matches!(native_ability_with_tools(&ir, true), Err(NotNativeReason::BuiltinMethodNotNative { .. })));
    }

    /// A record field declared `Uncertain<T>` is written as JSON with its
    /// confidence, which a compiled value does not keep yet (CV-6a): the
    /// program runs on the interpreter, refused natively by name.
    #[test]
    fn an_uncertain_field_is_refused_natively_by_name() {
        let ir = crate::compile_to_ir(
            "type Triage:
    ticket: String
    priority: Uncertain<String>

agent main() -> Int:
    return 1
",
        )
        .expect("a program declaring an uncertain field");
        let reason = native_ability(&ir).expect_err("not native yet");
        assert!(matches!(reason, NotNativeReason::UncertainInJson { .. }), "{reason}");
        assert!(reason.to_string().contains("the type `Triage`"), "{reason}");
    }

    /// An action's result declared `Uncertain<T>` is answered with its
    /// confidence (CV-6b), so the action is refused natively by name; the
    /// same signature on an agent nothing serves still compiles as `T`.
    #[test]
    fn an_action_answering_uncertain_is_refused_natively_by_name() {
        let body = "(ticket: String) -> Uncertain<String>";
        let action = crate::compile_to_ir(&format!("action guess{body} requires anyone:\n    return ticket\n\nagent main() -> Int:\n    return 1\n"))
            .expect("an action answering an uncertain value");
        let reason = native_ability(&action).expect_err("not native yet");
        assert!(matches!(reason, NotNativeReason::UncertainInJson { .. }), "{reason}");
        assert!(reason.to_string().contains("the action `guess`"), "{reason}");

        let agent = crate::compile_to_ir(&format!("agent guess{body}:\n    return ticket\n\nagent main() -> Int:\n    return 1\n"))
            .expect("an agent returning an uncertain value");
        assert!(!matches!(native_ability(&agent), Err(NotNativeReason::UncertainInJson { .. })));

        let input = crate::compile_to_ir("action take(guess: Uncertain<String>) -> String requires anyone:\n    return guess.ignoring_confidence()\n\nagent main() -> Int:\n    return 1\n")
            .expect("an action taking an uncertain value");
        let reason = native_ability(&input).expect_err("not native yet");
        assert!(reason.to_string().contains("the action `take`"), "{reason}");
    }

    /// `value.confidence()` reads what rides on a value, which native code
    /// does not lay out yet (confidence on values CV-4), so a program that
    /// asks for it runs on the interpreter, refused natively by name.
    #[test]
    fn reading_a_confidence_is_refused_natively_by_name() {
        let ir = crate::compile_to_ir(
            "prompt classify(ticket: String) -> String:
    \"Classify {ticket}\"

agent main() -> Float:
    return classify(\"x\").confidence()
",
        )
        .expect("a program reading a confidence");
        let reason = native_ability(&ir).expect_err("not native yet");
        assert!(matches!(reason, NotNativeReason::BuiltinMethodNotNative { .. }), "{reason}");
        assert!(reason.to_string().contains("confidence"), "{reason}");
    }

    /// A prompt clause native code does not honour sends the program to the
    /// interpreter, naming the clause, instead of being dropped from the
    /// native call; an unconditional `route: _ -> model` is honoured.
    #[test]
    fn a_prompt_clause_native_code_ignores_is_refused_by_name() {
        let models = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\nmodel careful:\n    provider: openai\n    name: \"gpt-4o\"\n\n";
        let ability = |prompt_body: &str| {
            let src = format!("{models}prompt answer(question: String) -> String:\n{prompt_body}    \"Answer {{question}}\"\n\nagent main() -> String:\n    return answer(\"why\")\n");
            native_ability(&crate::compile_to_ir(&src).unwrap_or_else(|e| panic!("{e:#?}")))
        };
        assert!(ability("").is_ok(), "a plain prompt runs natively");
        assert!(ability("    route:\n        _ -> fast\n").is_ok(), "an unconditional route runs natively");
        assert!(ability("    route:\n        question.length() > 40 -> careful\n        _ -> fast\n").is_ok(), "a guarded route runs natively");
        assert!(ability("    with temperature 0.2\n    with max_tokens 50\n").is_ok(), "sampling runs natively");
        assert!(ability("    with provider_cache\n").is_ok(), "a provider cache runs natively");
        assert!(ability("    calibrated\n").is_ok(), "a calibrated prompt runs natively");
        // Role messages and a history parameter run natively.
        let roles = format!(
            "{models}prompt answer(question: String) -> String:\n    system: \"Be brief.\"\n    user: \"Answer {{question}}\"\n\nagent main() -> String:\n    return answer(\"why\")\n"
        );
        assert!(native_ability(&crate::compile_to_ir(&roles).unwrap_or_else(|e| panic!("{e:#?}"))).is_ok(), "role messages run natively");
        let conversation = format!(
            "{models}type AiMessage:\n    role: String\n    content: String\n\nprompt answer(history: List<AiMessage>, question: String) -> String:\n    system: \"Be brief.\"\n    user: \"Answer {{question}}\"\n\nagent main() -> String:\n    past: List<AiMessage> = []\n    return answer(past, \"why\")\n"
        );
        assert!(native_ability(&crate::compile_to_ir(&conversation).unwrap_or_else(|e| panic!("{e:#?}"))).is_ok(), "a history parameter runs natively");
        // An ensemble that votes on a record runs natively.
        let voted = format!(
            "{models}type Verdict:\n    ok: Bool\n\nprompt answer(question: String) -> Verdict:\n    ensemble [fast, careful] vote majority\n    \"Answer {{question}}\"\n\nagent main() -> Bool:\n    return answer(\"why\").ok\n"
        );
        assert!(native_ability(&crate::compile_to_ir(&voted).unwrap_or_else(|e| panic!("{e:#?}"))).is_ok(), "an ensemble on a record runs natively");
        // `progressive` stages with a grounded argument run natively, the
        // argument's confidence capping the stages'.
        let staged = format!(
            "{models}effect retrieval:\n    data: grounded\n\nprompt find(question: String) -> Grounded<String> uses retrieval:\n    \"Find {{question}}\"\n\nprompt answer(found: Grounded<String>) -> String:\n    progressive:\n        fast below 0.9\n        careful\n    \"Answer {{found}}\"\n\nagent main() -> String:\n    return answer(find(\"why\"))\n"
        );
        assert!(native_ability(&crate::compile_to_ir(&staged).unwrap_or_else(|e| panic!("{e:#?}"))).is_ok(), "progressive stages with a grounded argument run natively");
    }

    /// A loop over a `Stream<String>` prompt runs natively; a streamed
    /// prompt with a clause that needs its whole answer is refused naming
    /// the clause, and a stream that leaves its agent is refused as a
    /// stream (native streamed prompts NS-2).
    #[test]
    fn a_streamed_prompt_runs_natively_only_as_far_as_native_code_honours_it() {
        let ability = |prompt_body: &str| {
            let src = format!("model fast:\n    temperature: 0.2\n\nprompt explain(topic: String) -> Stream<String>:\n{prompt_body}    \"Explain {{topic}}\"\n\nagent main() -> String:\n    answer = \"\"\n    for piece in explain(\"tides\"):\n        answer = answer + piece\n    return answer\n");
            native_ability(&crate::compile_to_ir(&src).unwrap_or_else(|e| panic!("{e:#?}")))
        };
        assert!(ability("").is_ok(), "a loop over a streamed prompt runs natively");
        assert!(ability("    with max_tokens 50\n").is_ok(), "a token limit on a streamed prompt runs natively");
        assert!(ability("    with min_confidence 0.6\n").is_ok(), "a confidence floor on a streamed prompt runs natively");
        assert!(ability("    route:\n        _ -> fast\n").is_ok(), "a streamed prompt with a route is answered whole natively");
        assert!(ability("    cacheable: true\n").is_ok(), "a cacheable streamed prompt is answered whole natively");
        for (body, named) in [
            (
                "    cacheable: true\n    with min_confidence 0.6\n    with escalate_to fast\n",
                "`escalate_to` with role messages, a history, `cacheable`, a `judged` guard, `calibrated` or `with batch`",
            ),
        ] {
            match ability(body) {
                Err(NotNativeReason::PromptClauseNotNative { clause, .. }) => assert_eq!(clause, named),
                other => panic!("expected a refusal naming {named}, got {other:?}"),
            }
        }
        // A stream of typed items runs natively, unless an item needs the
        // whole answer.
        let typed = |prompt_body: &str| {
            let src = format!("type Review:\n    stars: Int\n\nprompt reviews(topic: String) -> Stream<Review>:\n{prompt_body}    \"Review {{topic}}\"\n\nagent main() -> Int:\n    total = 0\n    for review in reviews(\"films\"):\n        total = total + review.stars\n    return total\n");
            native_ability(&crate::compile_to_ir(&src).unwrap_or_else(|e| panic!("{e:#?}")))
        };
        assert!(typed("").is_ok(), "a stream of typed items runs natively");
        assert!(typed("    with repair 2\n").is_ok(), "a typed stream with a repair is answered whole natively");
        let returned = "prompt explain(topic: String) -> Stream<String>:\n    \"Explain {topic}\"\n\nagent main() -> Stream<String>:\n    return explain(\"tides\")\n";
        // An agent may hand a prompt's stream to its caller (NS-6a), but
        // the entry agent has no caller in native code: the command line
        // refuses to print a stream, by name.
        let returned = crate::compile_to_ir(returned).unwrap_or_else(|e| panic!("{e:#?}"));
        assert_eq!(native_ability(&returned), Ok(()), "a stream an agent returns runs natively");
        let refusal = corvid_codegen_cl::native_entry_refusal(&returned).expect("the entry agent cannot print a stream");
        assert!(refusal.contains("Stream"), "{refusal}");
    }

    /// Forms that once ran on the interpreter only, and were refused by name,
    /// now build: a `parallel:` block, destructuring, and a record built
    /// with named fields.
    #[test]
    fn forms_that_once_ran_on_the_interpreter_only_now_build() {
        let pair = "type Pair:\n    left: Int\n    right: Int\n\n";
        // A `parallel:` block is no longer one of them (NP-3c).
        let parallel = "agent one() -> Int:\n    return 1\n\nagent main() -> Int:\n    parallel:\n        a = one()\n        b = one()\n    return a + b\n";
        assert!(native_ability(&crate::compile_to_ir(parallel).expect("valid program")).is_ok());
        // Nor is destructuring: it is lowered as plain bindings.
        let destructured = format!("{pair}agent main() -> Int:\n    p = Pair(1, 2)\n    Pair {{ left, right }} = p\n    return left + right\n");
        assert!(native_ability(&crate::compile_to_ir(&destructured).expect("valid program")).is_ok());
        // A record built with named fields is native, with a spread of a
        // plain record or a grounded one.
        for built in [
            "agent main() -> Int:\n    p = Pair { left: 1, right: 2 }\n    return p.left\n",
            "agent main() -> Int:\n    q = Pair(1, 2)\n    p = Pair { left: 3, ..q }\n    return p.left\n",
            "agent rebuilt(g: Grounded<Pair>) -> Int:\n    p = Pair { left: 1, ..g }\n    return p.left\n",
        ] {
            let program = format!("{pair}{built}");
            assert!(native_ability(&crate::compile_to_ir(&program).expect("valid program")).is_ok(), "{built}");
        }
    }

    /// A `match` arm may hand a grounded value where a plain one is wanted,
    /// as the starter board's `plan_goal` does with the cards a model planned.
    #[test]
    fn a_match_arm_hands_on_a_grounded_value() {
        let program = "agent counted(items: List<String>) -> Int:\n    return items.length()\n\nagent pick(found: Grounded<List<String>>, wanted: Bool) -> Int:\n    return match wanted:\n        true -> counted(found)\n        false -> 0\n";
        assert_eq!(native_ability(&crate::compile_to_ir(program).expect("valid program")), Ok(()));
    }

    /// `?` on a write, whose conflict can only be some of its cases, in a
    /// function that answers any conflict over the same row.
    #[test]
    fn a_write_propagates_its_conflict_into_any_conflict_of_its_row() {
        let program = "database shop:\n    engine: sqlite\n    location: \"shop.sqlite\"\n\ntable Ledger:\n    key entry: Int\n    note: String\n\nagent logged(entry: Int) -> Result<Ledger, Conflict<Ledger>>:\n    kept = Ledger.insert(Ledger(entry, \"kept\"))?\n    return Ok(kept)\n";
        assert_eq!(native_ability(&crate::compile_to_ir(program).expect("valid program")), Ok(()));
    }

    #[test]
    fn decimal_programs_are_native_except_at_tool_and_prompt_boundaries() {
        let ir = crate::compile_to_ir(r#"
type Line:
    price: Decimal
    quantity: Int

agent main() -> String:
    line = Line(4.50, 2)
    total = line.price * line.quantity
    share = (total / 3).round_half_even(2)
    if total == 9:
        return share.to_string()
    return total.to_string()
"#).expect("valid decimal program");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));

        let ir = crate::compile_to_ir(r#"
tool quote(sku: String) -> Decimal
agent main() -> String:
    return quote("a").to_string()
"#).expect("valid program with a Decimal tool");
        // B2b: a tool of the program's own takes and returns a `Decimal`
        // natively, through the runtime call.
        assert_eq!(native_ability_with_tools(&ir, true), Ok(()));

        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    total: Decimal = 12.5
    return total.format_currency("EUR", "de-DE")
"#).expect("valid currency program");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));

        let ir = crate::compile_to_ir(r#"
agent main() -> Decimal:
    total: Decimal = 0
    total += 0.10
    return total
"#).expect("valid compound decimal assignment");
        // Compound assignment on a `Decimal` local is the rebinding it
        // means, which is native (`scalar_compound`).
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));

        // So it is on text, by name and in a record's field.
        let ir = crate::compile_to_ir("type Note:
    text: String

agent main() -> String:
    said = \"a\"
    said += \"b\"
    note = Note(said)
    note.text += \"c\"
    return note.text
")
            .expect("valid compound text assignment");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));
    }

    #[test]
    fn byte_string_programs_are_native_except_at_tool_and_prompt_boundaries() {
        for src in [
            "agent main() -> String:\n    return \"abc\".utf8().sha256().to_hex()\n",
            "agent same(a: Bytes, b: Bytes) -> Bool:\n    return a == b\n\nagent main() -> Bool:\n    return same(\"a\".utf8(), \"a\".utf8())\n",
            "type Signed:\n    body: String\n    signature: Bytes\n\nagent main() -> Bool:\n    s = Signed(\"b\", \"b\".utf8().hmac_sha256(\"k\".utf8()))\n    return s.body.utf8().verify_ed25519(s.signature, s.signature)\n",
        ] {
            let ir = crate::compile_to_ir(src).expect("valid bytes program");
            assert_eq!(native_ability(&ir), Ok(()), "{src}");
        }
        let ir = crate::compile_to_ir("tool fetch() -> List<Bytes>\nagent main() -> Int:\n    return fetch().length()\n")
            .expect("valid bytes tool program");
        assert_eq!(native_ability_with_tools(&ir, true), Ok(()));
    }

    #[test]
    fn secrets_are_native_except_at_tool_boundaries() {
        // Native dispatch N3: reading a secret through the runtime,
        // holding one in a record and comparing two compile natively.
        for src in [
            "effect secrets_read:\n    reversible: true\n\ntool secret(name: String) -> Result<Secret, String> uses secrets_read\n\nagent main() -> Bool:\n    return match secret(\"KEY\"):\n        Ok(key) -> true\n        Err(problem) -> false\n",
            "agent same(a: Secret, b: Secret) -> Bool:\n    return a == b\n\nagent main() -> Int:\n    return 1\n",
            "type Credentials:\n    user: String\n    password: Secret\n\nagent main() -> Int:\n    return 1\n",
            // A tool that is never called produces nothing.
            "tool sign(key: Secret, body: String) -> String\nagent main() -> Int:\n    return 1\n",
        ] {
            let ir = crate::compile_to_ir(src).expect("valid secret program");
            assert_eq!(native_ability_with_tools(&ir, true), Ok(()), "{src}");
        }
        // B2b: a tool of the program's own that takes or returns a secret
        // runs natively; the runtime call records `<redacted>` and reveals
        // the text only to the tool.
        for src in [
            "effect secrets_read:\n    reversible: true\n\ntool secret(name: String) -> Result<Secret, String> uses secrets_read\ntool sign(key: Secret, body: String) -> String\nagent main() -> String:\n    return match secret(\"KEY\"):\n        Ok(key) -> sign(key, \"body\")\n        Err(problem) -> problem\n",
        ] {
            let ir = crate::compile_to_ir(src).expect("valid secret program");
            assert_eq!(native_ability_with_tools(&ir, true), Ok(()), "{src}");
        }
        // Only the runtime's own tools produce a secret; one of the
        // program's own returning one stays on the interpreter.
        let ir = crate::compile_to_ir("tool key() -> Secret\nagent main() -> Int:\n    k = key()\n    return 1\n").expect("valid");
        assert_eq!(native_ability_with_tools(&ir, true), Err(NotNativeReason::ToolTypeNotNative { name: "key".into() }));
        // N3b: the cryptography a secret keys runs natively.
        for src in [
            "agent mac(key: Secret) -> Bytes:\n    return \"body\".utf8().hmac_sha256(key)\n\nagent main() -> Int:\n    return 1\n",
            "agent check(password: Secret) -> Bool:\n    return password.verify_password(\"x\")\n\nagent main() -> Int:\n    return 1\n",
        ] {
            let ir = crate::compile_to_ir(src).expect("valid secret program");
            assert_eq!(native_ability(&ir), Ok(()), "{src}");
        }
    }

    #[test]
    fn time_programs_are_native_except_at_tool_and_prompt_boundaries() {
        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    start = Instant.from_epoch_milliseconds(1774684800000)
    local = start.in_zone("Europe/Berlin")
    later = local.add_days(1) + (start - start)
    berlin: TimeZone = "Europe/Berlin"
    if later.instant() > start and local.time_zone() == berlin:
        return later.to_string() + " " + [local.hour()].to_json()
    return "x"
"#).expect("valid time program");
        assert!(native_ability(&ir).is_ok(), "{:?}", native_ability(&ir));

        // `time_now` is a std tool returning an `Instant`, so a program
        // that reads the clock stays on the interpreter, where replay
        // records and substitutes it.
        let ir = crate::compile_to_ir(r#"
tool now() -> Instant
agent main() -> String:
    return now().to_string()
"#).expect("valid program with a clock tool");
        assert_eq!(native_ability_with_tools(&ir, true), Ok(()));
    }

    /// A tool's or a model's answer, or an agent's parameter, whose type
    /// carries a calc rule builds for native code: the built binary refuses
    /// such a decoded value in the interpreter's words, so nothing sends the
    /// program back to it.
    #[test]
    fn a_calc_checked_value_from_a_tool_a_model_or_a_job_is_native() {
        let rule = "calc short(text: String) -> Bool:\n    return text.length() < 40\n\ntype Ticket:\n    title: String where short\n\n";
        for body in [
            "tool assign() -> Ticket\nagent main() -> String:\n    return assign().title\n",
            "prompt pick() -> Ticket:\n    \"Pick one\"\nagent main() -> String:\n    return pick().title\n",
            // An agent that takes the record: a helper a route calls, or a
            // job, whose argument both engines' decoders refuse alike.
            "agent file(ticket: Ticket) -> String:\n    return ticket.title\nagent main() -> String:\n    return file(Ticket(\"Login fails\"))\n",
        ] {
            let src = format!("{rule}{body}");
            let ir = crate::compile_to_ir(&src).expect("valid calc-checked answer program");
            assert_eq!(native_ability_with_tools(&ir, true), Ok(()), "{src}");
        }
    }

    /// B1b: a prompt whose arguments and reply have a native JSON form
    /// runs natively, records, lists, `Option`, sum types and text-held
    /// scalars included; one with a type that has none stays on the
    /// interpreter and says which.
    #[test]
    fn prompts_are_native_when_their_types_have_a_native_json_form() {
        let ir = crate::compile_to_ir(r#"
type Severity:
    | Low
    | High(reason: String)

type Verdict:
    summary: String
    owner: Option<String>
    severity: Severity
    refund: Decimal

prompt triage(tags: List<String>, budget: Decimal, wait: Duration) -> Verdict:
    "Triage {tags} within {budget} and {wait}"

agent main() -> String:
    return triage(["login"], 12.50, 30 seconds).summary
"#).expect("valid prompt program");
        assert_eq!(native_ability(&ir), Ok(()));

        // A `JsonValue` crosses as the JSON itself, as on the interpreter.
        let ir = crate::compile_to_ir(r#"
prompt read(n: Int) -> JsonValue:
    "Read {n}"

agent main() -> Int:
    raw = read(1)
    return 1
"#).expect("valid prompt program");
        assert_eq!(native_ability(&ir), Ok(()));

        // A JSON builder has no JSON form, on either engine.
        let ir = crate::compile_to_ir(r#"
import "std:json" use json_object_new

prompt read(body: JsonBuilder) -> String:
    "Read {body}"

agent main() -> String:
    return read(json_object_new())
"#).expect("valid prompt program");
        assert_eq!(
            native_ability(&ir),
            Err(NotNativeReason::PromptTypeNotNative { name: "read".into(), type_name: "JsonBuilder".into() })
        );
    }

    /// A streaming agent runs natively, with a `@budget` of its own too
    /// (NS-6b-3b), its body held to it as it spends.
    #[test]
    fn a_streaming_agent_runs_natively_with_or_without_a_budget() {
        let program = |annotation: &str| {
            format!("{annotation}agent counting(limit: Int) -> Stream<Int>:\n    n = 1\n    while n <= limit:\n        yield n\n        n = n + 1\n\nagent main() -> Int:\n    total = 0\n    for n in counting(3):\n        total = total + n\n    return total\n")
        };
        for annotation in ["", "@budget($1)\n"] {
            let ir = crate::compile_to_ir(&program(annotation)).unwrap_or_else(|e| panic!("{e:#?}"));
            assert_eq!(native_ability(&ir), Ok(()), "{annotation}");
        }
    }

    /// A lambda bound to a name with no type written is native when a
    /// name bound after it, before its call, fixes its parameter's type.
    #[test]
    fn a_lambda_bound_without_a_type_is_native_when_a_later_name_fixes_it() {
        let ir = crate::compile_to_ir(r#"
agent main() -> String:
    mark = "!"
    loud = text -> text + mark
    word = "b"
    return loud(word)
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// A lambda bound to a name with no type written, called with what a
    /// `calc` answers, is native: the call's declared answer fixes it.
    #[test]
    fn a_lambda_bound_without_a_type_is_native_when_a_call_answer_fixes_it() {
        let ir = crate::compile_to_ir(r#"
calc greeting() -> String:
    return "a"

agent main() -> String:
    mark = "!"
    loud = text -> text + mark
    return loud(greeting())
"#).expect("a valid program");
        assert_eq!(native_ability(&ir).map_err(|refused| refused.to_string()), Ok(()));
    }

    /// An agent returning a stream native code does not hold (here, a
    /// stream of streams) stays on the interpreter.
    #[test]
    fn a_returned_stream_of_streams_is_not_native() {
        let span = Span::new(0, 0);
        let ir = IrFile {
            root_dir: None,
            source_path: None,
            agent_modules: Default::default(),
            declaration_sources: Default::default(),
            line_starts: Default::default(),
            sources: None,
            import_fingerprint: None,
            imports: vec![],
            types: vec![],
            tools: vec![],
            prompts: vec![],
            agents: vec![IrAgent {
                id: DefId(0),
                name: "streamer".into(),
                extern_abi: None,
                params: vec![],
                return_ty: Type::Stream(Box::new(Type::Stream(Box::new(Type::String)))),
                cost_budget: None,
                wrapping_arithmetic: false,
                is_replayable: false,
                pure_fn: false,
                retry_max_attempts: None,
                retry_backoff_ms: None,
                idempotency_key_param: None,
                body: IrBlock {
                    stmts: vec![],
                    span,
                },
                span,
                source_hash: None,
                borrow_sig: Some(vec![]),
            }],
            evals: vec![],
            tests: vec![],
            fixtures: vec![],
            mocks: vec![],
            servers: vec![],
            models: Vec::new(),
            connectors: vec![],
            actions: vec![],
            traces: None,
            forms: vec![],
        };

        assert!(matches!(
            native_ability(&ir),
            Err(NotNativeReason::StreamLoweringNotImplemented)
        ));
    }
}

/// Why native code cannot call the model `import` yet, or `None` when it
/// can (native local models NL-2b, NL-2c, NL-6, NL-7): a model imported by
/// the program's own file or by a module under the program's directory,
/// where a build can place it, on whichever backend `corvid.toml` chooses.
fn model_import_not_native(import: &corvid_ir::IrImport, root_dir: Option<&std::path::Path>) -> Option<String> {
    if corvid_ir::native_model_place(root_dir, import).is_none() {
        return Some(
            "is imported by a module outside the program's directory, so a native build cannot place it beside the program; move the module under the program's directory"
                .into(),
        );
    }
    match &import.model {
        // A tensor model (NL-2), a tokenizer (NL-3a), a local embedding model
        // (NL-3b) or a GGUF model prompts route to (NL-4), on the backend the
        // `corvid.toml` beside the binary chooses, as the checker chose it
        // (NL-7).
        Some(
            corvid_models::LoadedModel::Tensors(_)
            | corvid_models::LoadedModel::Tokenizer(_)
            | corvid_models::LoadedModel::Embedder(_)
            | corvid_models::LoadedModel::Language(_),
        ) => None,
        Some(_) => Some("is a speech or reranking model; native calls of those are planned (`transcribe` waits on native streams; `rerank` on native search results)".into()),
        None => Some("was not opened when the program was checked".into()),
    }
}
