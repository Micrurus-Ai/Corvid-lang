//! Name-resolution error types.

use corvid_ast::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct ResolveError {
    pub kind: ResolveErrorKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolveErrorKind {
    /// An identifier was used but never declared in any enclosing scope.
    UndefinedName(String),

    /// `actor` is used where nobody is known to be signed in. `actor` is
    /// the signed-in person inside a route that `requires` one, and
    /// whoever is signed in, if anyone, inside a route that says
    /// `requires anyone`. A route with no `requires` line has no person
    /// to name; `in_route` says the name is in such a route. Anywhere
    /// else, an action or an agent that wants to know who called it takes
    /// a parameter of type `Caller`.
    NoSignedInPerson { in_route: bool },

    /// A capitalized name stands alone in a `match` pattern and is not a
    /// variant in scope. Such a name tests for a variant; it never binds
    /// the value, because a misspelled or unimported variant that bound
    /// it would match everything and give a wrong answer in silence.
    /// `nearest` is a variant in scope with a similar name.
    NotAVariant { name: String, nearest: Option<String> },

    /// A sum type imported with `use` brings a variant whose name this
    /// file already has. `other` says what else has the name.
    ImportedVariantClash { variant: String, type_name: String, module: String, other: String },

    /// Two top-level declarations share the same name.
    /// `first_span` points to the first declaration; `span` (on the
    /// outer `ResolveError`) points to the duplicate.
    DuplicateDecl { name: String, first_span: Span },

    /// `extend T:` block targets a type that doesn't exist
    /// (or isn't a type — e.g., the user wrote `extend foo:` where
    /// `foo` is an agent name).
    ExtendTargetNotAType(String),

    /// Two methods with the same name declared inside the
    /// same `extend T:` block (or split across multiple `extend T:`
    /// blocks for the same type).
    DuplicateMethod {
        type_name: String,
        method_name: String,
        first_span: Span,
    },

    /// A method's name collides with a field name on the
    /// same type. `.foo` would be ambiguous (field access vs zero-arg
    /// method call), so we reject at declaration time.
    MethodFieldCollision {
        type_name: String,
        method_name: String,
        field_span: Span,
    },

    /// An `extend T:` method uses a name every type already has
    /// (`to_json`, `from_json`, `from_json_strict`). The built-in
    /// would win at every call site, so the declaration is refused
    /// rather than silently ignored.
    BuiltinMethodName {
        type_name: String,
        method_name: String,
    },

    /// `replay <trace>: when llm("<name>") -> ...` — `<name>`
    /// doesn't match any `prompt` declaration in scope. Either the
    /// prompt doesn't exist, is declared under a different name,
    /// or exists under a different declaration kind (tool, agent).
    UnknownReplayPrompt { name: String },

    /// `replay <trace>: when tool("<name>", ...) -> ...` — `<name>`
    /// doesn't match any `tool` declaration in scope.
    UnknownReplayTool { name: String },

    /// `replay <trace>: when approve("<label>") -> ...` — `<label>`
    /// doesn't appear at any `approve Label(...)` site in the file.
    /// Labels aren't declarations (they're free-form identifiers at
    /// approval sites), so resolution is a presence check against
    /// the set of labels used elsewhere in the program.
    UnknownReplayApproval { label: String },

    /// A replay arm names the right kind of declaration (e.g. the
    /// name *does* resolve), but the kind is wrong for the event
    /// family. For example `when llm("get_order") -> ...` where
    /// `get_order` is a `tool`, not a `prompt`. The wrong-kind
    /// case is distinguished from UnknownReplayPrompt so the
    /// diagnostic can suggest the right event family.
    ReplayPatternKindMismatch {
        name: String,
        expected_kind: &'static str,
        actual_kind: &'static str,
    },
}

impl ResolveErrorKind {
    /// This name-resolution error's code: `E03xx`.
    /// Declared, never inferred from the message; codes are unique across
    /// every diagnostic kind ([diagnostic codes](../../../docs/proposals/diagnostic-codes.md)).
    pub fn code(&self) -> &'static str {
        match self {
            Self::UndefinedName { .. } => "E0301",
            Self::DuplicateDecl { .. } => "E0302",
            Self::NotAVariant { .. } => "E0328",
            Self::ImportedVariantClash { .. } => "E0329",
            Self::ExtendTargetNotAType { .. } => "E0320",
            Self::DuplicateMethod { .. } => "E0321",
            Self::MethodFieldCollision { .. } => "E0322",
            Self::BuiltinMethodName { .. } => "E0323",
            Self::UnknownReplayPrompt { .. } => "E0324",
            Self::UnknownReplayTool { .. } => "E0325",
            Self::UnknownReplayApproval { .. } => "E0326",
            Self::ReplayPatternKindMismatch { .. } => "E0327",
            Self::NoSignedInPerson { .. } => "E0342",
        }
    }
}

impl fmt::Display for ResolveErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedName(name) => write!(f, "undefined name `{name}`"),
            Self::NoSignedInPerson { in_route: true } => write!(
                f,
                "`actor` is the signed-in person, and this route says nothing about who may open it: write `requires authenticated` (or `requires permission(\"...\")`) for a page only signed-in people may open, and `actor` is whoever called it; or `requires anyone` for a page everyone may open, and `actor` is `Some(person)` when someone is signed in and `None` when nobody is"
            ),
            Self::NoSignedInPerson { in_route: false } => write!(
                f,
                "`actor` is the signed-in person, and only a route that `requires` one has it: an action or an agent that wants to know who called it takes a parameter of type `Caller`, as in `by: Caller`"
            ),
            Self::ImportedVariantClash { variant, type_name, module, other } => write!(
                f,
                "importing `{type_name}` from `{module}` brings its variant `{variant}`, and `{variant}` is also {other}. A file has one meaning for a variant's name: import only one of the two with `use`, or rename one where it is declared"
            ),
            Self::NotAVariant { name, nearest } => {
                write!(f, "`{name}` is not a variant in scope")?;
                if let Some(nearest) = nearest {
                    write!(f, "; did you mean `{nearest}`?")?;
                }
                write!(
                    f,
                    " A capitalized name in a pattern tests for a variant and never binds the value; a name that binds it starts with a lowercase letter, and `_` matches anything"
                )
            }
            Self::DuplicateDecl { name, first_span } => write!(
                f,
                "duplicate declaration `{name}` (first declared at [{}..{}])",
                first_span.start, first_span.end
            ),
            Self::ExtendTargetNotAType(name) => write!(
                f,
                "`extend {name}:` — `{name}` is not a declared type"
            ),
            Self::DuplicateMethod {
                type_name,
                method_name,
                first_span,
            } => write!(
                f,
                "duplicate method `{method_name}` on type `{type_name}` (first declared at [{}..{}])",
                first_span.start, first_span.end
            ),
            Self::MethodFieldCollision {
                type_name,
                method_name,
                field_span,
            } => write!(
                f,
                "method `{method_name}` on type `{type_name}` collides with a field of the same name (declared at [{}..{}])",
                field_span.start, field_span.end
            ),
            Self::BuiltinMethodName { type_name, method_name } => write!(
                f,
                "method `{method_name}` on type `{type_name}` would be hidden by the built-in `{method_name}` every type has; choose another name"
            ),
            Self::UnknownReplayPrompt { name } => write!(
                f,
                "replay pattern `llm(\"{name}\")` does not match any `prompt` declaration"
            ),
            Self::UnknownReplayTool { name } => write!(
                f,
                "replay pattern `tool(\"{name}\", ...)` does not match any `tool` declaration"
            ),
            Self::UnknownReplayApproval { label } => write!(
                f,
                "replay pattern `approve(\"{label}\")` does not match any approval label used in this file"
            ),
            Self::ReplayPatternKindMismatch {
                name,
                expected_kind,
                actual_kind,
            } => write!(
                f,
                "replay pattern expects `{name}` to be a {expected_kind}, but `{name}` is a {actual_kind}"
            ),
        }
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{}] {}", self.span.start, self.span.end, self.kind)
    }
}
