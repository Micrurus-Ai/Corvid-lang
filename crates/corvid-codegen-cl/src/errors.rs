//! Errors the Cranelift codegen produces.
//!
//! Distinct from `corvid-vm::InterpError` — those fire at runtime inside
//! the interpreter. These fire at compile time when codegen refuses an
//! unsupported construct or when Cranelift itself raises.

use corvid_ast::Span;
use std::fmt;

#[derive(Debug, Clone)]
pub struct CodegenError {
    pub kind: CodegenErrorKind,
    pub span: Span,
}

impl CodegenError {
    pub fn not_supported(reason: impl Into<String>, span: Span) -> Self {
        Self {
            kind: CodegenErrorKind::NotSupported(reason.into()),
            span,
        }
    }

    /// The program has no agent a built program can start with. `message`
    /// is the whole sentence a person reads.
    pub fn no_entry_agent(message: impl Into<String>) -> Self {
        Self { kind: CodegenErrorKind::NoEntryAgent(message.into()), span: Span::new(0, 0) }
    }

    pub fn cranelift(message: impl Into<String>, span: Span) -> Self {
        Self {
            kind: CodegenErrorKind::Cranelift(message.into()),
            span,
        }
    }

    /// A fault in what the compiler handed code generation. `message`
    /// says what was found.
    pub fn internal(message: impl Into<String>, span: Span) -> Self {
        Self { kind: CodegenErrorKind::Internal(message.into()), span }
    }

    pub fn link(message: impl Into<String>) -> Self {
        Self {
            kind: CodegenErrorKind::Link(message.into()),
            span: Span::new(0, 0),
        }
    }

    pub fn io(message: impl Into<String>) -> Self {
        Self {
            kind: CodegenErrorKind::Io(message.into()),
            span: Span::new(0, 0),
        }
    }
}

#[derive(Debug, Clone)]
pub enum CodegenErrorKind {
    /// The IR construct is not supported by this codegen backend yet.
    NotSupported(String),

    /// The program has no agent to start with: none, or several and none
    /// named `main`. Nothing is unsupported and no place in the source is
    /// wrong, so the message is shown alone.
    NoEntryAgent(String),

    /// Cranelift itself raised during codegen (invalid IR, verifier
    /// failure, ISA miscompile). Should be rare; report and file a bug.
    Cranelift(String),

    /// Code generation found a fault in what the compiler handed it, not
    /// in the program: a bug in Corvid, refused before a wrong binary is
    /// built.
    Internal(String),

    /// System linker invocation failed.
    Link(String),

    /// Filesystem error writing the object file or the final binary.
    Io(String),
}

impl fmt::Display for CodegenErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported(msg) => write!(f, "native codegen does not yet support: {msg}"),
            Self::NoEntryAgent(msg) => write!(f, "{msg}"),
            Self::Cranelift(msg) => write!(f, "cranelift error: {msg}"),
            Self::Internal(msg) => write!(f, "internal compiler error: {msg}"),
            Self::Link(msg) => write!(f, "linker error: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
        }
    }
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if matches!(self.kind, CodegenErrorKind::NoEntryAgent(_)) {
            return write!(f, "{}", self.kind);
        }
        write!(f, "[{}..{}] {}", self.span.start, self.span.end, self.kind)
    }
}

impl std::error::Error for CodegenError {}
