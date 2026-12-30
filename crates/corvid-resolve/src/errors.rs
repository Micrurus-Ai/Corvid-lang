//! Name-resolution error types.

use crate::scope::DeclKind;
use corvid_ast::Span;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct ResolveError {
    pub kind: ResolveErrorKind,
    pub span: Span,
    /// What to write instead, where the place the name was written says
    /// it: a type other languages have and Corvid names differently, or
    /// the name a route gives the value it reads.
    pub hint: Option<String>,
}

impl ResolveError {
    /// An error with nothing to add about what to write instead.
    pub fn new(kind: ResolveErrorKind, span: Span) -> Self {
        Self { kind, span, hint: None }
    }

    /// The message a person reads. `source` is the text of the file the
    /// error is in: a message that points at an earlier declaration names
    /// the line it is on.
    pub fn message(&self, source: &str) -> String {
        self.kind.worded(&|span| format!("on line {}", corvid_ast::line_column(source, span.start).0))
    }
}

/// `a database`, `an identity`: a kind of declaration with its article.
fn a_kind(kind: DeclKind) -> String {
    let label = kind.label();
    let article = if label.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
    format!("{article} {label}")
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResolveErrorKind {
    /// An identifier was used but never declared in any enclosing scope.
    /// Its help says what to write where that is known: for a type other
    /// languages have (`Date`, `Number`, `string`), what Corvid has; for
    /// a misspelt type of the program, the type; and in a route's body,
    /// for a word that means the request (`form`, `request`, `params`),
    /// the names the route gives the values it reads; and for a call
    /// `name.member(...)`, the import that would make `name` a module.
    /// A name before a capitalized member (`other.Red`) is not reported
    /// here: only a module has such a member, so it is E0304.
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

    /// A name that a `match` arm's pattern binds is read outside that arm:
    /// after the `match`, or in another arm. Such a name belongs to its
    /// arm: the pattern gives it a value only when that arm is the one
    /// that runs, and two arms may bind one name with two types (`Ok(v)`
    /// and `Err(v)`). Its guard and its result read it; nothing else does.
    /// `bound` is where the pattern binds it. The value wanted after the
    /// `match` is the `match`'s own: `result = match r:` with each arm
    /// ending in what it gives.
    PatternNameOutsideItsArm { name: String, bound: Span },

    /// A `match` arm's pattern binds a name that already has a value
    /// where the `match` is written: a name of the body, a parameter, a
    /// loop variable, a lambda's parameter or a name an enclosing arm's
    /// pattern binds. A pattern's name is new and belongs to its arm, and
    /// Corvid has no `let` to say that a name is new, so reusing one
    /// would leave `count = count + 1` unable to say which `count` it
    /// writes. `first` is where the name was bound before, and
    /// `twice_in_pattern` says that was earlier in this same pattern
    /// (`Pair(n, n)`). The pattern takes another name.
    PatternNameAlreadyBound { name: String, first: Option<Span>, twice_in_pattern: bool },

    /// A sum type imported with `use` brings a variant whose name this
    /// file already has. `other` says what else has the name.
    ImportedVariantClash { variant: String, type_name: String, module: String, other: String },

    /// Two top-level declarations share the same name.
    /// `first_span` points to the first declaration; `span` (on the
    /// outer `ResolveError`) points to the duplicate. Every declaration
    /// in a file shares one set of names, so the two may be of different
    /// kinds: `first_kind` is what the first one is and `kind` what the
    /// duplicate is.
    DuplicateDecl { name: String, first_span: Span, first_kind: DeclKind, kind: DeclKind },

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
            Self::PatternNameOutsideItsArm { .. } => "E0346",
            Self::PatternNameAlreadyBound { .. } => "E0347",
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
    /// The message where the file's text is not at hand, so an earlier
    /// declaration is "in this file" and not on a line
    /// ([`ResolveError::message`] names the line).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.worded(&|_| "in this file".to_string()))
    }
}

impl ResolveErrorKind {
    /// The message, with `place` saying where an earlier declaration is.
    fn worded(&self, place: &dyn Fn(Span) -> String) -> String {
        let mut said = String::new();
        self.write_worded(&mut said, place).expect("writing to a String cannot fail");
        said
    }

    fn write_worded(&self, f: &mut String, place: &dyn Fn(Span) -> String) -> fmt::Result {
        use fmt::Write;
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
            Self::PatternNameOutsideItsArm { name, bound } => write!(
                f,
                "`{name}` is read outside the match arm that binds it: the pattern {} gives `{name}` a value for its own arm only, so here it holds nothing",
                place(*bound)
            ),
            Self::PatternNameAlreadyBound { name, first, twice_in_pattern: true } => {
                write!(f, "this pattern binds `{name}` twice")?;
                if let Some(first) = first {
                    write!(f, ": it is already bound {} in the same pattern", place(*first))?;
                }
                write!(f, ". Each name in a pattern holds one part of the value")
            }
            Self::PatternNameAlreadyBound { name, first, twice_in_pattern: false } => {
                write!(f, "this pattern binds `{name}`, and `{name}` already has a value here")?;
                if let Some(first) = first {
                    write!(f, ", given {}", place(*first))?;
                }
                write!(f, ". A name a pattern binds is new and belongs to its match arm; it cannot take a name that is already in use")
            }
            Self::DuplicateDecl { name, first_span, first_kind, kind } if first_kind == kind => write!(
                f,
                "duplicate declaration `{name}`: there is already {} named `{name}`, declared {}; give one of the two another name",
                a_kind(*first_kind),
                place(*first_span)
            ),
            Self::DuplicateDecl { name, first_span, first_kind, kind } => write!(
                f,
                "duplicate declaration `{name}`: `{name}` is already the name of the {} declared {}; {} needs a name of its own, because every declaration in a file shares one set of names",
                first_kind.label(),
                place(*first_span),
                a_kind(*kind)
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
                "duplicate method `{method_name}` on type `{type_name}` (first declared {})",
                place(*first_span)
            ),
            Self::MethodFieldCollision {
                type_name,
                method_name,
                field_span,
            } => write!(
                f,
                "method `{method_name}` on type `{type_name}` collides with a field of the same name (declared {})",
                place(*field_span)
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
