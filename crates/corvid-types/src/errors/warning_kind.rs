//! Type warning kind definitions and user-facing diagnostics.

use corvid_ast::Span;

#[derive(Debug, Clone, PartialEq)]
pub enum TypeWarningKind {
    /// The cost explorer could not prove a static upper bound.
    UnboundedCostAnalysis { agent: String, message: String },
    /// An agent declared `Stream<T>` but never actually yielded.
    StreamReturnWithoutYield { agent: String },
    /// Two arms of a `parallel:` block read one stream, which gives each
    /// item once: timing decides which arm gets it. A warning, not an
    /// error, because arms that share the work of one stream may be meant.
    StreamReadByTwoArms { first: String, second: String },
    /// A replay arm duplicates an earlier arm's pattern; the later
    /// arm can never match.
    ReplayUnreachableArm {
        pattern: String,
        first_arm_span: Span,
    },
    /// `effects: unsafe` on a Python import is explicit but should be reviewed.
    UnsafePythonImport { module: String, message: String },
    /// A `schedule` declaration fires only under the governed-cron
    /// scheduler runner (`corvid schedule run`), never during a plain
    /// `corvid run` — which executes `main` once. Without this note,
    /// a reviewer writing `schedule "0 9 * * *" zone
    /// "America/New_York" -> ...` and testing via `corvid run` would
    /// expect the cron to fire and have no signal about which command
    /// starts it (the original gap surfaced in self-trial round 4
    /// against a job-coordinator project, before the runner shipped).
    ScheduleNotExecutable { agent: String, cron: String },
    /// An unannotated binding whose initializer cannot determine
    /// its full type: `x = []` (element type Unknown)
    /// or `x = None` (payload type Unknown). Downstream checking
    /// weakens to Unknown-accepts-everything; an annotation
    /// restores full checking.
    InferenceNeedsAnnotation {
        binding: String,
        construct: String,
        hint: String,
    },
    /// An `identity` block explicitly weakened a session safe-default
    /// via `insecure_opt_out: true`. Allowed, but never
    /// silent: the weakened posture surfaces in review and audit.
    IdentityInsecureSession { identity: String, reasons: String },
    /// A type the file declares or imports has the name of a built-in
    /// type, so in this file the name means the program's type and the
    /// built-in is hidden. Allowed, so a built-in added later never breaks
    /// a program, but said, because a value a built-in returns (such as
    /// `from_json`'s `JsonError`) is still the built-in type.
    BuiltinTypeHidden { name: String },
    /// A call to a declaration marked `@retired("…")`. It still works; the warning names the reason, so the program
    /// learns where to change and to what.
    RetiredCall { name: String, reason: String },
    /// A function declared with `fn`, the spelling before `calc`.
    /// It compiles for the warning
    /// period `docs/stability.md` gives: two releases and six months.
    FnKeywordDeprecated { name: String },
    /// A parameter the function's body never reads. A name that starts
    /// with `_` says it is unused on purpose and is not warned about.
    UnusedParameter { function: String, parameter: String },
    /// A function imported from one of the project's own Python files,
    /// whose name is nowhere in that file, so every call to it fails when
    /// it runs. A warning, not an error, because Python can make a name
    /// while it runs, which the compiler does not see.
    PythonFunctionNotInFile { function: String, file: String, nearest: Option<String> },
    /// A tool, or a function imported from Python, whose answer can hold a
    /// `Secret` and does not have to, such as `Option<Secret>`. An answer
    /// without one works. An answer with one fails the call, because it
    /// arrives as JSON, which has no secret. A warning for the period
    /// `docs/stability.md` gives, then an error.
    SecretMayBeAnswered { function: String, at: String },
    /// A lambda written `fn (x) -> ...`, the spelling before `x -> ...`.
    /// It compiles for the same period.
    LambdaKeywordDeprecated,
    /// A server whose routes answer `html` and that does not say what
    /// language its pages are written in, so a page with no `lang` of its
    /// own leaves a screen reader to guess the voice. A warning, not an
    /// error, for the period `docs/stability.md` gives.
    PagesSayNoLanguage { server: String },
    /// A server that does not say how long a request may run. Until it
    /// does, `corvid serve` sets no limit and a built server keeps
    /// `CORVID_HANDLER_TIMEOUT_MS`, as before. A warning for the period
    /// `docs/stability.md` gives, then an error: a time limit is a
    /// consequential policy, so it is declared, never assumed.
    ServerSetsNoTimeLimit { server: String },
    /// A body that says it returns a value returns one on some paths and can
    /// reach its end on another, where a call of it is handed nothing. A
    /// warning for the period `docs/stability.md` gives, then an error: a
    /// program whose other path is never taken is correct, and compiled.
    BodyMayNotAnswer { answer: String },
    /// An action whose input holds a file. No server hands an action a
    /// file yet, so a form, a client or an assistant cannot send one. A
    /// warning, not an error, because the program itself can still call
    /// the action, from a route that took the file, and a file that may be
    /// left out can be.
    ActionTakesAFile { action: String, input: String, at: String },
    /// A `Decimal` reaches `format_currency` with nothing to say it has no
    /// more digits after the point than the currency shows: no
    /// `at_most_places` on the field or parameter it came from, and no
    /// rounding on the way. Formatting never rounds, so such an amount
    /// stops the program when it has too many. A warning, not an error,
    /// because a program that stores only what it rounded is correct where
    /// the compiler cannot see it.
    AmountNotBoundedForCurrency { amount: Option<String>, currency: String, digits: Option<u8>, allowed: Option<u8> },
    /// `Float` arithmetic that stops the run every time it is reached:
    /// written entirely as constants with no finite answer (`1.0 / 0.0`,
    /// `1e308 * 10.0`), or divided by a written zero. A warning, not an
    /// error, because these stops are new in 0.2.7 and a program that
    /// compiled keeps compiling for the period `docs/stability.md` gives.
    FloatArithmeticAlwaysStops { reason: String },
    /// An entry point behind `@approval` that can reach more than one
    /// approval step (an `approve`, or a call the runtime asks a person
    /// about: an untrusted MCP server, a confidence-gated tool) and does not say whether one person may approve every
    /// step (`reviewers:`). A warning for the period `docs/stability.md`
    /// gives, then an error: who may decide is an access decision, so it
    /// is declared, never assumed.
    ReviewerRuleMissing { subject: String, steps: Vec<String> },
    /// An entry point with no `@approval` that can reach a call to an MCP
    /// server `corvid.toml` does not trust. The runtime asks a person to
    /// approve each such call, and with no approval policy nobody can, so
    /// every call is refused when it runs. A warning for the period
    /// `docs/stability.md` gives, since such a program compiled before,
    /// then an error. `servers` are the untrusted servers the call can
    /// reach: the one it names, or, when it names its server only when it
    /// runs (`named_at_run_time`), every server corvid.toml does not trust.
    UntrustedMcpCallWithoutApproval { subject: String, servers: Vec<String>, named_at_run_time: bool, tool: Option<String> },
    /// An effect declared `reversible: false` that does not say who may
    /// perform it (`trust:`). Until it does, it runs with nobody asked, as
    /// before. A warning for the period `docs/stability.md` gives, then an
    /// error: who may do what cannot be undone is an access decision, so it
    /// is declared, never assumed.
    IrreversibleEffectWithoutTrust { effect: String },
    /// A text outside a prompt with a name of its body in braces, such as
    /// `"hi {name}"`. The braces are written out as they are: only a
    /// prompt's text holds values. A warning, not an error, because such a
    /// text may be meant.
    NameInBracesIsText { written: String, read: String, joined: Option<String> },
}

impl TypeWarningKind {
    /// This warning's code: `W` and the range of its area.
    /// Declared, never inferred from the message; codes are unique across
    /// every diagnostic kind ([diagnostic codes](../../../docs/proposals/diagnostic-codes.md)).
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnboundedCostAnalysis { .. } => "W0251",
            Self::StreamReturnWithoutYield { .. } => "W0901",
            Self::StreamReadByTwoArms { .. } => "W0903",
            Self::ReplayUnreachableArm { .. } => "W0101",
            Self::UnsafePythonImport { .. } => "W0201",
            Self::ScheduleNotExecutable { .. } => "W0902",
            Self::InferenceNeedsAnnotation { .. } => "W0202",
            Self::IdentityInsecureSession { .. } => "W0701",
            Self::BuiltinTypeHidden { .. } => "W0301",
            Self::RetiredCall { .. } => "W0210",
            Self::FnKeywordDeprecated { .. } => "W0211",
            Self::UnusedParameter { .. } => "W0214",
            Self::LambdaKeywordDeprecated => "W0212",
            Self::PagesSayNoLanguage { .. } => "W0702",
            Self::ServerSetsNoTimeLimit { .. } => "W0704",
            Self::BodyMayNotAnswer { .. } => "W0217",
            Self::ActionTakesAFile { .. } => "W0705",
            Self::AmountNotBoundedForCurrency { .. } => "W0501",
            Self::FloatArithmeticAlwaysStops { .. } => "W0215",
            Self::PythonFunctionNotInFile { .. } => "W0216",
            Self::SecretMayBeAnswered { .. } => "W0218",
            Self::ReviewerRuleMissing { .. } => "W0102",
            Self::UntrustedMcpCallWithoutApproval { .. } => "W0103",
            Self::IrreversibleEffectWithoutTrust { .. } => "W0104",
            Self::NameInBracesIsText { .. } => "W0219",
        }
    }
}

/// The codes of the warnings for something that will stop compiling in a
/// later release: old syntax the language has replaced, or a decision the
/// source must now declare (`reviewers:`). `corvid upgrade
/// check` lists exactly these, so a project with none of them is ready
/// for the next release (`docs/stability.md`: anything that will stop
/// compiling is a warning first). A new deprecation adds its code here.
pub const STOPS_COMPILING: &[&str] = &["W0211", "W0212", "W0102", "W0103", "W0104", "W0704", "W0217", "W0218"];

impl TypeWarningKind {
    /// Whether this warns of something that will stop compiling.
    pub fn stops_compiling(&self) -> bool {
        STOPS_COMPILING.contains(&self.code())
    }

    pub fn message(&self) -> String {
        match self {
            Self::UnboundedCostAnalysis { agent, message } => {
                format!("cost analysis warning in agent `{agent}`: {message}")
            }
            Self::StreamReturnWithoutYield { agent } => {
                format!("agent `{agent}` declares `Stream<T>` return but never yields a value or returns a stream")
            }
            Self::StreamReadByTwoArms { first, second } => format!(
                "the arms `{first}` and `{second}` read one stream at the same time: each item goes to one of them, and timing decides which, so the answer may differ from run to run"
            ),
            Self::ReplayUnreachableArm {
                pattern,
                first_arm_span,
            } => {
                format!(
                    "replay arm `{pattern}` is unreachable: an earlier arm at [{}..{}] already matches the same recorded events",
                    first_arm_span.start, first_arm_span.end
                )
            }
            Self::UnsafePythonImport { module, message } => {
                format!("python import `{module}` declares `effects: unsafe`: {message}")
            }
            Self::InferenceNeedsAnnotation {
                binding,
                construct,
                hint,
            } => {
                format!(
                    "`{binding}` is bound to {construct}, so its full type is unknown and later checks weaken — annotate it (`{hint}`) to keep full type checking"
                )
            }
            Self::ScheduleNotExecutable { agent, cron } => {
                format!(
                    "`schedule \"{cron}\" -> {agent}(...)` fires only under the \
                     scheduler runner (`corvid schedule run --source <this file>`) — a plain \
                     `corvid run` executes `main` once and does not start the cron"
                )
            }
            Self::IdentityInsecureSession { identity, reasons } => {
                format!(
                    "`identity {identity}` weakens a session safe-default ({reasons}) via `insecure_opt_out: true` — allowed, but ship this only for local development"
                )
            }
            Self::BuiltinTypeHidden { name } => {
                format!("`{name}` in this file is the type the program declares, which hides the built-in `{name}`")
            }
            Self::RetiredCall { name, reason } => format!("`{name}` is retired: {reason}"),
            Self::FnKeywordDeprecated { name } => format!("`fn` is now `calc`: write `calc {name}`"),
            Self::UnusedParameter { function, parameter } => format!("`{function}` never uses its parameter `{parameter}`"),
            Self::LambdaKeywordDeprecated => "a lambda is written without `fn` now: `x -> ...` or `(a, b) -> ...`".to_string(),
            Self::ReviewerRuleMissing { subject, steps } => {
                let named = if steps.is_empty() {
                    "more than one approval".to_string()
                } else {
                    format!("more than one approval ({})", steps.join(", "))
                };
                format!("{subject} can ask for {named}, and does not say whether one person may approve every step")
            }
            Self::UntrustedMcpCallWithoutApproval { subject, servers, named_at_run_time, tool } => {
                let tool = match tool {
                    Some(tool) => format!("the tool `{tool}`"),
                    None => "a tool".to_string(),
                };
                if *named_at_run_time {
                    let names = servers.iter().map(|server| format!("`{server}`")).collect::<Vec<_>>().join(", ");
                    format!(
                        "{subject} calls {tool} on an MCP server named when it runs, which may be one corvid.toml does not trust ({names}), so such a call needs a person's approval; {subject} has no `@approval(...)`, so nobody can give it and such a call is refused every time"
                    )
                } else {
                    let server = servers.join(", ");
                    format!(
                        "{subject} calls {tool} on MCP server `{server}`, which corvid.toml does not trust, so each call needs a person's approval; {subject} has no `@approval(...)`, so nobody can give it and the call is refused every time"
                    )
                }
            }
            Self::IrreversibleEffectWithoutTrust { effect } => format!(
                "the effect `{effect}` cannot be undone (`reversible: false`) and does not say who may perform it, so any tool or agent that uses it runs it with nobody asked"
            ),
            Self::NameInBracesIsText { written, .. } => format!(
                "`{{{written}}}` is written out as it is here, braces and all: only a prompt's text holds values in braces"
            ),
            Self::ServerSetsNoTimeLimit { server } => format!(
                "server `{server}` sets no time limit for a request"
            ),
            Self::BodyMayNotAnswer { answer } => format!(
                "a path through this body ends here without returning the `{answer}` it says it returns, and a call that takes it stops the program"
            ),
            Self::PagesSayNoLanguage { server } => format!(
                "the pages of server `{server}` do not say their language: add `page language: \"en\"` (or the language they are written in) to the server"
            ),
            Self::AmountNotBoundedForCurrency { amount, currency, digits, allowed } => {
                let amount = amount.as_ref().map_or_else(|| "this amount".to_string(), |amount| format!("`{amount}`"));
                let shows = match digits {
                    Some(digits) => format!("{currency} shows ({})", crate::checker::digits_in_words(*digits)),
                    None => format!("`{currency}` shows"),
                };
                // The source bounds it, at more than the currency shows, or
                // nothing does.
                let has = match allowed {
                    Some(allowed) => format!("{amount} can have up to {} after the point", crate::checker::digits_in_words(*allowed)),
                    None => format!("nothing bounds how many digits after the point {amount} has"),
                };
                format!("{has}, and `format_currency` stops the program when an amount has more than {shows}")
            }
            Self::ActionTakesAFile { action, input, at } => format!(
                "`{action}` cannot be sent a file from outside the program: its input `{input}` takes one{at}, and an action does not take a file on either server yet"
            ),
            Self::PythonFunctionNotInFile { function, file, .. } => {
                format!("`{file}` has nothing named `{function}`, so a call to it fails when it runs")
            }
            Self::SecretMayBeAnswered { function, at } => {
                format!("`{function}` can answer with a `Secret`{at}, and a call that does fails: its answer arrives as JSON, which has no secret")
            }
            Self::FloatArithmeticAlwaysStops { reason } => {
                format!("this arithmetic stops the run every time it is reached: {reason}")
            }
        }
    }

    pub fn hint(&self) -> Option<String> {
        match self {
            Self::UnboundedCostAnalysis { .. } => Some(
                "use a statically bounded loop or inspect `:cost <agent>` for the partial tree".into(),
            ),
            Self::StreamReturnWithoutYield { .. } => Some(
                "yield an element, return a stream, or change the declared return type".into(),
            ),
            Self::StreamReadByTwoArms { .. } => Some(
                "to give each arm every item, read the stream into a list with `for` before the block, and give both the list. Arms meant to share the items need no change".into(),
            ),
            Self::ReplayUnreachableArm { .. } => Some(
                "remove the duplicate arm or make its pattern distinct (different prompt / tool / label)".into(),
            ),
            Self::UnsafePythonImport { .. } => Some(
                "replace `unsafe` with narrower effects such as `network`, `filesystem`, `subprocess`, `environment`, or `native_extension` when possible".into(),
            ),
            Self::InferenceNeedsAnnotation { hint, .. } => {
                Some(format!("write `{hint}` with the real inner type"))
            }
            Self::ScheduleNotExecutable { .. } => Some(
                "start the governed-cron runner with `corvid schedule run --source <file>` — scheduled agents inherit tracing, retries, dead-letters, and replay from the durable-jobs queue".into(),
            ),
            Self::IdentityInsecureSession { .. } => Some(
                "remove `insecure_opt_out` (and the weakened options) before production — restore `secure`, `http_only`, a non-`none` SameSite, and session rotation".into(),
            ),
            Self::BuiltinTypeHidden { name } => Some(format!(
                "a value a built-in gives you is still the built-in `{name}`, so it will not match a `{name}` annotation here; rename your type to use both"
            )),
            Self::RetiredCall { name, .. } => Some(format!(
                "`{name}` still works; change the call as the reason says before it is removed"
            )),
            Self::LambdaKeywordDeprecated => Some(
                "`fn (x) -> ...` still compiles for now and will stop compiling in a later release; `corvid upgrade apply` rewrites it".into(),
            ),
            Self::FnKeywordDeprecated { .. } => Some(
                "`fn` still compiles for now and will stop compiling in a later release; `corvid upgrade apply` rewrites it. A calc is a function that only computes".into(),
            ),
            Self::UnusedParameter { parameter, .. } => Some(format!(
                "remove it, or name it `_{parameter}` to say it is unused on purpose"
            )),
            Self::ReviewerRuleMissing { .. } => Some(
                "add `reviewers: different` (each step by a different person) or `reviewers: may_repeat` (one person may approve them all) to its `@approval`. Without it the program still compiles for now, as `may_repeat`; it will stop compiling in a later release. Where the steps are `approve` statements, `corvid fmt` adds `reviewers: may_repeat`".into(),
            ),
            Self::UntrustedMcpCallWithoutApproval { servers, named_at_run_time, .. } => {
                let tables = servers.iter().map(|server| format!("`[mcp.servers.{server}]`")).collect::<Vec<_>>().join(", ");
                let trust = if *named_at_run_time {
                    format!("if every server it may name may be called with no person deciding, write `trust = \"autonomous\"` under each of {tables} in corvid.toml")
                } else {
                    format!("if the server may be called with no person deciding, write `trust = \"autonomous\"` under {tables} in corvid.toml")
                };
                Some(format!(
                    "add `@approval(role: \"...\", risk: \"...\", data: \"...\", expires_ms: N, max_cost_usd: $N, irreversible: true|false)` before it, so a reviewer can approve the call; or, {trust}. This compiles for now and will stop compiling in a later release"
                ))
            }
            Self::IrreversibleEffectWithoutTrust { effect } => Some(format!(
                "add one line to `effect {effect}`: `trust: human_required` (a person approves each call, with `approve`), `trust: supervisor_required` (a supervisor approves), or `trust: autonomous` (it runs with nobody asked). This compiles for now and stops compiling in a release on or after 2027-06-25"
            )),
            Self::NameInBracesIsText { read, joined, .. } => Some(match joined {
                Some(joined) => format!("to put the value there, write `{joined}`"),
                None => format!(
                    "to put the value there, end the text before it and join the two with `+`, as in `\"...\" + {read}`; a value that is not a `String` is joined as `{read}.to_string()`"
                ),
            }),
            Self::ServerSetsNoTimeLimit { .. } => Some(
                "write `timeout: 30s` in the server, or `timeout: none` for no limit; a route or an action may write its own `timeout:` as its first line. `corvid upgrade` writes `timeout: 30s` for you. This compiles for now and stops compiling in a release on or after 2027-06-30".into(),
            ),
            Self::BodyMayNotAnswer { answer } => Some(format!(
                "end the body with `return` and a `{answer}`, so every path answers. This compiles for now and stops compiling in a release on or after 2027-06-30"
            )),
            Self::PagesSayNoLanguage { .. } => Some(
                "a screen reader reads a page in the voice its language names; the server writes the language on each page that does not already say its own".into(),
            ),
            Self::AmountNotBoundedForCurrency { amount, currency, digits, .. } => {
                let amount = amount.clone().unwrap_or_else(|| "(...)".to_string());
                Some(match digits {
                    Some(digits) => format!(
                        "round it where it is shown, such as `{amount}.round_half_even({digits})`, or put `at_most_places({digits})` on the field or parameter it comes from"
                    ),
                    None => format!(
                        "round it to the currency's own places, such as `{amount}.round_half_even({currency}.minor_digits())`, or put `at_most_places(n)` on the field or parameter it comes from"
                    ),
                })
            }
            Self::ActionTakesAFile { .. } => Some(
                "take the file in a route, with `body Upload<Format>` under `@upload(max_mb: N)`; the route may call this action with it".into(),
            ),
            Self::PythonFunctionNotInFile { nearest, .. } => Some(match nearest {
                Some(nearest) => format!("did you mean `{nearest}`? The name after `fn` is the Python function's own"),
                None => "write the function in that file, or correct the name after `fn`, which is the Python function's own".to_string(),
            }),
            Self::SecretMayBeAnswered { .. } => Some(format!(
                "{}. This compiles for now and stops compiling in a release on or after 2027-06-30",
                crate::secret_answers::WRITE_INSTEAD
            )),
            Self::FloatArithmeticAlwaysStops { .. } => Some(
                "check the divisor or the size first and say what the answer is then, such as `None` for \"no value yet\"".into(),
            ),
        }
    }
}
