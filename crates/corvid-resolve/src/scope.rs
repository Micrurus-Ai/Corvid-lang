//! Symbol table, scope stack, and binding types.

use corvid_ast::Span;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Stable ID of a top-level declaration within a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DefId(pub u32);

/// Stable ID of a local binding (parameter or `x = ...`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LocalId(pub u32);

/// A reference produced by the resolver for each identifier use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binding {
    /// Refers to a top-level declaration.
    Decl(DefId),
    /// Refers to a local binding (parameter or assignment result).
    Local(LocalId),
    /// Refers to a built-in (type name or language-level sentinel).
    BuiltIn(BuiltIn),
}

/// Names that are always in scope without a user declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuiltIn {
    // Primitive types.
    Int,
    Float,
    /// B06 — `Decimal`, the exact base-10 number type. A type name only:
    /// values come from number literals the checker types as `Decimal`,
    /// `parse_decimal` and the `to_decimal` conversions.
    Decimal,
    /// B06 — `Duration`, an exact length of elapsed time.
    Duration,
    /// B06 — `Instant`, an exact point on the UTC timeline.
    Instant,
    /// B06 — `TimeZone`, an IANA zone; a string literal in a `TimeZone`
    /// slot is one, checked at compile time.
    TimeZone,
    /// B06 — `ZonedTime`, an instant seen in a zone.
    ZonedTime,
    /// B06 — `Currency`, an ISO 4217 currency; a string literal in a
    /// `Currency` slot is one, checked at compile time.
    Currency,
    /// B06 — `Locale`, a BCP 47 locale with CLDR data, checked the same way.
    Locale,
    /// `Bytes`, an immutable byte string with constant-time equality.
    Bytes,
    /// `Tensor`, the receiver of its constructors (B51):
    /// `Tensor.float32(values, [1, 8])`.
    Tensor,
    /// `Secret`, sensitive text that never reaches a trace, a prompt or a log.
    Secret,
    String,
    Bool,
    Nothing,
    List,
    /// `Map<K, V>` (slice 45g).
    Map,
    Stream,
    Result,
    Option,
    Weak,
    Partial,
    ResumeToken,
    /// Call: `Ok(value: T) -> Result<T, E>`.
    Ok,
    /// Call: `Err(error: E) -> Result<T, E>`.
    Err,
    /// Call: `Some(value: T) -> Option<T>`.
    Some,
    None,
    Grounded,
    /// Call: `Weak::new(value: T) -> Weak<T>`.
    WeakNew,
    /// `range(start, end) -> List<Int>` (slice 45f).
    Range,
    /// `form_for(target, initial, label)`: a form for a declared route or an
    /// action.
    FormFor,
    /// `button_for(action, value, label)`: one button that calls an action
    /// with a prepared input (B10-2b-5).
    ButtonFor,
    /// `address_for(target, values)`: the address of a declared `GET`
    /// route with its query filled in.
    AddressFor,
    BrowserFields,
    BrowserFieldKey,
    BrowserRowKey,
    LiveArguments,
    LiveField,
    /// Call: `Weak::upgrade(reference: Weak<T>) -> Option<T>`.
    WeakUpgrade,
    /// Call: `merge(streams: List<Stream<T>>) -> Stream<T>`.
    StreamMerge,
    /// Call: `resume(streaming_prompt, token: ResumeToken<T>) -> Stream<T>`.
    Resume,
    /// Call: `resume_token(stream: Stream<T>) -> ResumeToken<T>`.
    StreamResumeToken,
    /// Call: `ask(question: String, T) -> T`.
    Ask,
    /// Call: `choose(options: List<T>) -> T`.
    Choose,
    /// Phase 33S3a — `DbHandle` is an opaque, refcounted primitive
    /// type produced ONLY by the executing `db_open` stdlib tool
    /// (see `std/db.cor`). Registered as a builtin so user code can
    /// name it in agent signatures (`agent f() -> DbHandle: ...`)
    /// without resolving as `UndefinedName`. The typechecker maps
    /// the name to `Type::DbHandle`; the VM-value layer maps the
    /// dispatched return to `Value::DbHandle(Arc<DbHandleInner>)`.
    /// Together these make the opacity of the SQLite-connection
    /// handle a load-bearing language property.
    DbHandle,
    /// Phase 33R5b-a — `JsonValue` is an opaque, refcounted parsed
    /// JSON payload produced by `std/json.cor`'s `json_parse` and
    /// threaded through the typed accessor tools. Wraps
    /// `Arc<serde_json::Value>` at the VM layer; the typed
    /// accessors return `Result<T, String>` so field-type
    /// mismatches surface as recoverable errors. Unlike DbHandle,
    /// JsonValue has no opacity gate at `json_to_value` because
    /// the payload IS the JSON shape — there is no underlying
    /// registry the value indexes into.
    JsonValue,
    /// Phase 33R5b-a — `JsonBuilder` is an opaque, mutable JSON
    /// object builder. Wraps
    /// `Arc<Mutex<serde_json::Map<String, serde_json::Value>>>`
    /// at the VM layer; `json_object_set_*` mutates the inner
    /// map and returns the same builder for fluent chaining;
    /// `json_object_finish` snapshots and serialises without
    /// invalidating the builder (so set+finish cycles can
    /// continue).
    JsonBuilder,
    /// Slice 51f — `Upload<Format>`, an HTTP-boundary file-upload
    /// type. The `Format` argument is a free-form tag (`Pdf`, `Image`,
    /// ...), not a type to resolve; the resolver skips resolving it and
    /// the application contract maps well-known tags to default MIME.
    Upload,
    /// Slice 51f — `Page<Item>`, the cursor-pagination envelope. Its
    /// `Item` argument is an ordinary type and resolves normally.
    /// Call: `Page(items: List<T>, next_cursor: Option<String>) -> Page<T>`.
    Page,
    /// B05 — `Response<Body>`, what a connector operation returns when the
    /// program needs the status or a header as well as the body. Only a
    /// connector call produces one; programs read it with `status()`,
    /// `body()` and `header(name)`.
    Response,
    /// B09 — `Conflict<Row>`, why a table write did not happen.
    Conflict,
    /// `Embedding<model>` (embeddings E1): a vector a declared model
    /// produced. Its argument names the model, which resolves normally.
    Embedding,
    /// `Ranked<T>` (embeddings E2): one result of a search or a reranker,
    /// its item and score. Nameable so a signature can return the
    /// results; only a search or a reranker constructs one.
    Ranked,
    /// `Uncertain<T>` (confidence on values): a value that carries how
    /// sure a model was of it. Nameable so a `fn` or an `agent` can keep
    /// a confidence across a call; only a prompt's answer makes one.
    Uncertain,
    /// Call: `Changed(current: Row) -> Conflict<Row>`.
    Changed,
    /// The unit case `Deleted` of `Conflict<Row>`.
    Deleted,
    /// Call: `Taken(holder: Row) -> Conflict<Row>`.
    Taken,
    /// B03 — `RegexMatch`, the compiler-known record `find_regex` and
    /// `find_all_regex` return. Nameable so helper agents can take a
    /// match as a parameter; only the regex methods construct one.
    RegexMatch,
    /// `Segment`, the compiler-known record a speech model's
    /// `transcribe` streams (Native model inference N4d). Nameable so a
    /// helper agent can take one; only `transcribe` constructs one.
    Segment,
    /// `TextChunk`, the compiler-known record `text.chunks(size)` returns
    /// (embeddings E4b). Nameable so a helper agent can take one; only
    /// `chunks` constructs one.
    TextChunk,
    /// `Refused`, the compiler-known record `Type.field.check(value)`
    /// returns when the field's rule refuses the value
    /// (`docs/proposals/ask-a-rule-before-storing.md`). Nameable so an
    /// action can return `Result<T, Refused>`; only `check` constructs one.
    Refused,
    /// B01 — `JsonError`, the compiler-known record `T.from_json`
    /// returns on failure. Nameable so a helper agent can take the error
    /// and a signature can return `Result<T, JsonError>`; only
    /// `from_json` constructs one.
    JsonError,
    /// B10 — `Caller`, the signed-in caller. Nameable so an action can
    /// take its caller as a parameter and an agent can pass one along;
    /// only a verified session produces one.
    Caller,
    /// `Failure`, the compiler-known record `try ... else failure -> ...`
    /// binds: the kind, the call and the scrubbed message of the outage
    /// the fallback answers. Nameable so a helper agent can take one;
    /// only a caught outage constructs one.
    Failure,
    /// `FailureKind`, the compiler-known enum of [`corvid_ast::FailureKind`]
    /// a `Failure` carries. Nameable as a type; its cases are patterns.
    FailureKind,
    /// One case of `FailureKind` (`Tool`, `Model`, `Database`, `Timeout`,
    /// `Unusable`) in a `match` pattern. Only a pattern names a case: a
    /// program never builds a failure, so no expression needs one, and a
    /// program's own variant or local of the same name keeps its meaning.
    FailureCase(corvid_ast::FailureKind),
}

/// Kind of top-level declaration, for error messages and later passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeclKind {
    Import,
    /// One variant of a sum type (slice 45h). The variant is a
    /// file-scope constructor; `variant_owners` in `Resolved` maps
    /// it back to its owning type and index.
    Variant,
    ImportedUse,
    Type,
    Store,
    Tool,
    Prompt,
    Agent,
    /// `fn` pure function (slice 45r).
    Fn,
    Eval,
    Test,
    Fixture,
    Mock,
    Effect,
    /// `model Name:` catalog entry (Phase 20h typed model substrate).
    Model,
    /// `server Name:` backend route surface.
    Server,
    /// `identity Name:` authenticated-user surface (slice 51g).
    Identity,
    /// `database name:` where tables live (B09). A `table` is a `Type`.
    Database,
}

impl DeclKind {
    /// The word a message uses for this kind of declaration ("`get_order`
    /// is a tool, not a prompt"). The one copy: diagnostics and package
    /// pages both read it.
    pub fn label(self) -> &'static str {
        match self {
            DeclKind::Import => "import",
            DeclKind::Variant => "sum-type variant",
            DeclKind::ImportedUse => "imported use",
            DeclKind::Type => "type",
            DeclKind::Store => "store",
            DeclKind::Tool => "tool",
            DeclKind::Prompt => "prompt",
            DeclKind::Agent => "agent",
            DeclKind::Fn => "fn",
            DeclKind::Eval => "eval",
            DeclKind::Test => "test",
            DeclKind::Fixture => "fixture",
            DeclKind::Mock => "mock",
            DeclKind::Effect => "effect",
            DeclKind::Model => "model",
            DeclKind::Server => "server",
            DeclKind::Identity => "identity",
            DeclKind::Database => "database",
        }
    }
}

/// An entry in the file-level symbol table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclEntry {
    pub id: DefId,
    pub name: String,
    pub kind: DeclKind,
    pub span: Span,
}

/// File-level symbol table. Populated in resolver pass 1.
#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    entries: Vec<DeclEntry>,
    by_name: HashMap<String, DefId>,
    builtins: HashMap<String, BuiltIn>,
}

impl SymbolTable {
    pub fn new() -> Self {
        let mut t = SymbolTable::default();
        t.register_builtins();
        t
    }

    fn register_builtins(&mut self) {
        self.builtins.insert("Int".into(), BuiltIn::Int);
        self.builtins.insert("Float".into(), BuiltIn::Float);
        self.builtins.insert("Decimal".into(), BuiltIn::Decimal);
        self.builtins.insert("Duration".into(), BuiltIn::Duration);
        self.builtins.insert("Instant".into(), BuiltIn::Instant);
        self.builtins.insert("TimeZone".into(), BuiltIn::TimeZone);
        self.builtins.insert("ZonedTime".into(), BuiltIn::ZonedTime);
        self.builtins.insert("Currency".into(), BuiltIn::Currency);
        self.builtins.insert("Locale".into(), BuiltIn::Locale);
        self.builtins.insert("Bytes".into(), BuiltIn::Bytes);
        self.builtins.insert("Tensor".into(), BuiltIn::Tensor);
        self.builtins.insert("Secret".into(), BuiltIn::Secret);
        self.builtins.insert("String".into(), BuiltIn::String);
        self.builtins.insert("Bool".into(), BuiltIn::Bool);
        self.builtins.insert("Nothing".into(), BuiltIn::Nothing);
        self.builtins.insert("List".into(), BuiltIn::List);
        self.builtins.insert("Map".into(), BuiltIn::Map);
        self.builtins.insert("Stream".into(), BuiltIn::Stream);
        self.builtins.insert("Result".into(), BuiltIn::Result);
        self.builtins.insert("Option".into(), BuiltIn::Option);
        self.builtins.insert("Weak".into(), BuiltIn::Weak);
        self.builtins.insert("Partial".into(), BuiltIn::Partial);
        self.builtins
            .insert("ResumeToken".into(), BuiltIn::ResumeToken);
        self.builtins.insert("Grounded".into(), BuiltIn::Grounded);
        self.builtins.insert("Ok".into(), BuiltIn::Ok);
        self.builtins.insert("Err".into(), BuiltIn::Err);
        self.builtins.insert("Some".into(), BuiltIn::Some);
        self.builtins.insert("None".into(), BuiltIn::None);
        self.builtins.insert("Weak::new".into(), BuiltIn::WeakNew);
        self.builtins.insert("range".into(), BuiltIn::Range);
        self.builtins.insert("__live_arguments".into(), BuiltIn::LiveArguments);
        self.builtins.insert("__live_field".into(), BuiltIn::LiveField);
        self.builtins.insert("__browser_row_key".into(), BuiltIn::BrowserRowKey);
        self.builtins.insert("__browser_field_key".into(), BuiltIn::BrowserFieldKey);
        self.builtins.insert("__browser_fields".into(), BuiltIn::BrowserFields);
        self.builtins.insert("form_for".into(), BuiltIn::FormFor);
        self.builtins.insert("button_for".into(), BuiltIn::ButtonFor);
        self.builtins.insert("address_for".into(), BuiltIn::AddressFor);
        self.builtins
            .insert("Weak::upgrade".into(), BuiltIn::WeakUpgrade);
        self.builtins.insert("merge".into(), BuiltIn::StreamMerge);
        self.builtins.insert("resume".into(), BuiltIn::Resume);
        self.builtins
            .insert("resume_token".into(), BuiltIn::StreamResumeToken);
        self.builtins.insert("ask".into(), BuiltIn::Ask);
        self.builtins.insert("choose".into(), BuiltIn::Choose);
        // Phase 33S3a — see the `BuiltIn::DbHandle` docstring.
        self.builtins.insert("DbHandle".into(), BuiltIn::DbHandle);
        // Phase 33R5b-a — see the `BuiltIn::JsonValue` /
        // `BuiltIn::JsonBuilder` docstrings.
        self.builtins.insert("JsonValue".into(), BuiltIn::JsonValue);
        self.builtins
            .insert("JsonBuilder".into(), BuiltIn::JsonBuilder);
        // Slice 51f — HTTP-boundary upload / pagination heads.
        self.builtins.insert("Upload".into(), BuiltIn::Upload);
        self.builtins.insert("Page".into(), BuiltIn::Page);
        self.builtins.insert("Response".into(), BuiltIn::Response);
        // B09 — a table write's conflict and its cases.
        self.builtins.insert("Conflict".into(), BuiltIn::Conflict);
        self.builtins.insert("Embedding".into(), BuiltIn::Embedding);
        self.builtins.insert("Ranked".into(), BuiltIn::Ranked);
        self.builtins.insert("Uncertain".into(), BuiltIn::Uncertain);
        self.builtins.insert("Changed".into(), BuiltIn::Changed);
        self.builtins.insert("Deleted".into(), BuiltIn::Deleted);
        self.builtins.insert("Taken".into(), BuiltIn::Taken);
        // B03 — see the `BuiltIn::RegexMatch` docstring.
        self.builtins.insert("RegexMatch".into(), BuiltIn::RegexMatch);
        self.builtins.insert("Segment".into(), BuiltIn::Segment);
        self.builtins.insert("TextChunk".into(), BuiltIn::TextChunk);
        self.builtins.insert("Refused".into(), BuiltIn::Refused);
        // B01 — see the `BuiltIn::JsonError` docstring.
        self.builtins.insert("JsonError".into(), BuiltIn::JsonError);
        self.builtins.insert("Caller".into(), BuiltIn::Caller);
        self.builtins.insert("Failure".into(), BuiltIn::Failure);
        self.builtins.insert("FailureKind".into(), BuiltIn::FailureKind);
    }

    /// Insert a top-level declaration.
    ///
    /// Returns `Ok(DefId)` on success. On duplicate, returns `Err(first_span)`
    /// — the caller records the duplicate error and proceeds.
    pub fn declare(&mut self, name: &str, kind: DeclKind, span: Span) -> Result<DefId, Span> {
        if let Some(existing_id) = self.by_name.get(name) {
            let existing = &self.entries[existing_id.0 as usize];
            return Err(existing.span);
        }
        let id = DefId(self.entries.len() as u32);
        self.entries.push(DeclEntry {
            id,
            name: name.to_string(),
            kind,
            span,
        });
        self.by_name.insert(name.to_string(), id);
        Ok(id)
    }

    /// Insert or replace a top-level declaration. If a declaration with
    /// the same name already exists, it is replaced: the old entry is
    /// updated in place and the same `DefId` is reused. Returns the
    /// `DefId` and whether a replacement occurred (with the old entry).
    pub fn declare_or_replace(
        &mut self,
        name: &str,
        kind: DeclKind,
        span: Span,
    ) -> (DefId, Option<DeclEntry>) {
        if let Some(&existing_id) = self.by_name.get(name) {
            let old = self.entries[existing_id.0 as usize].clone();
            self.entries[existing_id.0 as usize] = DeclEntry {
                id: existing_id,
                name: name.to_string(),
                kind,
                span,
            };
            (existing_id, Some(old))
        } else {
            let id = DefId(self.entries.len() as u32);
            self.entries.push(DeclEntry {
                id,
                name: name.to_string(),
                kind,
                span,
            });
            self.by_name.insert(name.to_string(), id);
            (id, None)
        }
    }

    /// Allocate a fresh `DefId` for a declaration that lives in a
    /// scoped table (NOT the file-level by-name namespace). Used for
    /// Methods inside `extend T:` blocks — they share names
    /// across types (`Point.distance`, `Line.distance`) so they can't
    /// go in the global by-name table, but they still need stable
    /// identity for downstream IR + diagnostics. Caller is responsible
    /// for storing the (scope, name) → DefId mapping in their own
    /// side table.
    pub fn allocate_def(&mut self, name: &str, kind: DeclKind, span: Span) -> DefId {
        let id = DefId(self.entries.len() as u32);
        self.entries.push(DeclEntry {
            id,
            name: name.to_string(),
            kind,
            span,
        });
        id
    }

    pub fn lookup(&self, name: &str) -> Option<Binding> {
        if let Some(&id) = self.by_name.get(name) {
            return Some(Binding::Decl(id));
        }
        if let Some(&b) = self.builtins.get(name) {
            return Some(Binding::BuiltIn(b));
        }
        None
    }

    /// Look up the `DefId` for a top-level declaration by name.
    pub fn lookup_def(&self, name: &str) -> Option<DefId> {
        self.by_name.get(name).copied()
    }

    pub fn entries(&self) -> &[DeclEntry] {
        &self.entries
    }

    pub fn get(&self, id: DefId) -> &DeclEntry {
        &self.entries[id.0 as usize]
    }
}

/// Lexical scope of local bindings (parameters and `x = ...`).
#[derive(Debug, Clone, Default)]
pub struct LocalScope {
    locals: HashMap<String, LocalId>,
}

impl LocalScope {
    pub fn insert(&mut self, name: &str, id: LocalId) {
        // Shadowing allowed: later insertions overwrite earlier ones.
        self.locals.insert(name.to_string(), id);
    }

    pub fn lookup(&self, name: &str) -> Option<LocalId> {
        self.locals.get(name).copied()
    }
}
