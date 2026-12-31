//! Structural types the checker assigns to expressions.
//!
//! Distinct from `corvid_ast::TypeRef`, which is what the user *wrote*.
//! `Type` is what the compiler *resolved*.

use corvid_ast::{Effect, WeakEffectRow};
use corvid_resolve::DefId;

/// Stable identity for a struct imported from another `.cor` module.
/// The module path is part of the type identity so two modules can
/// both export `Receipt` without becoming accidentally assignable.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ImportedStructType {
    pub module_path: String,
    pub def_id: DefId,
    pub name: String,
}

/// The cases a `Conflict<Row>` value can be. A narrower set is
/// assignable to a wider one, so the result of `insert` (only `Taken`)
/// can be returned as a written `Conflict<Row>` (every case).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConflictCases(u8);

/// One case of a [`Type::Conflict`], in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictCase {
    /// `Changed(current)`: the row changed since it was read.
    Changed,
    /// `Deleted`: the row is gone.
    Deleted,
    /// `Taken(holder)`: another row holds its key or a unique value.
    Taken,
}

impl ConflictCase {
    /// Every case, in declaration order; a case's position is its
    /// variant index at run time.
    pub const ALL: [ConflictCase; 3] = [ConflictCase::Changed, ConflictCase::Deleted, ConflictCase::Taken];

    pub fn name(self) -> &'static str {
        match self {
            ConflictCase::Changed => "Changed",
            ConflictCase::Deleted => "Deleted",
            ConflictCase::Taken => "Taken",
        }
    }

    /// The case's payload field, if it has one.
    pub fn field(self) -> Option<&'static str> {
        match self {
            ConflictCase::Changed => Some("current"),
            ConflictCase::Deleted => None,
            ConflictCase::Taken => Some("holder"),
        }
    }

    pub fn index(self) -> u32 {
        self as u32
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|case| case.name() == name)
    }
}

impl ConflictCases {
    /// Every case: what a written `Conflict<Row>` means.
    pub const ALL: ConflictCases = ConflictCases(0b111);

    pub fn of(cases: &[ConflictCase]) -> Self {
        ConflictCases(cases.iter().fold(0, |bits, case| bits | 1 << case.index()))
    }

    pub fn contains(self, case: ConflictCase) -> bool {
        self.0 & 1 << case.index() != 0
    }

    pub fn is_within(self, other: ConflictCases) -> bool {
        self.0 & !other.0 == 0
    }

    pub fn union(self, other: ConflictCases) -> Self {
        ConflictCases(self.0 | other.0)
    }

    /// The cases in declaration order.
    pub fn cases(self) -> impl Iterator<Item = ConflictCase> {
        ConflictCase::ALL.into_iter().filter(move |case| self.contains(*case))
    }
}

/// The model an embedding came from, as `Type::Embedding` holds it.
///
/// Two embedding types are the same when their models are, by identity,
/// not by the name a file gives the model: two modules may each call their
/// model `text_small` and mean different ones, and two names for the same
/// provider model make vectors that compare. `model` is the name shown.
#[derive(Debug, Clone)]
pub struct EmbeddingOf {
    /// The model declaration's name, as the program writes it.
    pub model: String,
    /// The vector's length, the model's `embeds: N`.
    pub dimension: u32,
    /// The model's identity, `corvid_models::embedding_model_identity`.
    pub identity: String,
}

impl PartialEq for EmbeddingOf {
    fn eq(&self, other: &Self) -> bool {
        self.identity == other.identity && self.dimension == other.dimension
    }
}

impl Eq for EmbeddingOf {}

impl std::hash::Hash for EmbeddingOf {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.identity.hash(state);
        self.dimension.hash(state);
    }
}

impl PartialOrd for EmbeddingOf {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EmbeddingOf {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.identity, self.dimension).cmp(&(&other.identity, other.dimension))
    }
}

/// The outputs of one imported model, as `Type::ModelOutputs` holds them.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModelOutputs {
    /// The name the model is imported as.
    pub model: String,
    /// The model file's SHA-256, so two imports of different files under
    /// one name are different types.
    pub sha256: String,
    /// Each output's name and tensor type, in the file's order.
    pub fields: Vec<(String, Type)>,
}

impl ModelOutputs {
    /// The type's name as a program writes it, `detector.Outputs`.
    pub fn type_name(&self) -> String {
        format!("{}.{}", self.model, Self::NAME)
    }

    /// The name after the model's, in `detector.Outputs`.
    pub const NAME: &'static str = "Outputs";
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Type {
    // Primitives
    Int,
    Float,
    /// B06 — an exact base-10 number (`corvid_decimal::Decimal`). Mixing
    /// it with `Float` is a compile error; `Int` mixes in arithmetic
    /// because the conversion is exact.
    Decimal,
    /// B06 — an exact length of elapsed time (`corvid_time::Duration`).
    Duration,
    /// B06 — an exact point on the UTC timeline (`corvid_time::Instant`).
    Instant,
    /// B06 — an IANA time zone (`corvid_time::TimeZone`).
    TimeZone,
    /// B06 — an instant seen in a time zone (`corvid_time::ZonedTime`).
    ZonedTime,
    /// B06 — an ISO 4217 currency (`corvid_currency::Currency`).
    Currency,
    /// B06 — a BCP 47 locale with CLDR data (`corvid_currency::Locale`).
    Locale,
    /// An immutable byte string (`corvid_crypto::Bytes`): digests, MAC
    /// tags, keys and binary payloads. `==` is constant-time; there is no
    /// ordering.
    Bytes,
    /// Sensitive text (`corvid_crypto::Secret`): a key, a password or a
    /// token the program can use but never reveal. It has no `String`
    /// form, no JSON form and no display; `==` is constant-time.
    Secret,
    String,
    Bool,
    Nothing,

    /// A user-declared `type` (struct-like).
    Struct(DefId),

    /// A public `type` imported through `alias.Name`.
    ImportedStruct(ImportedStructType),

    /// A function value: a lambda or a `calc` (a tool, prompt or agent
    /// is not a value).
    Function {
        params: Vec<Type>,
        ret: Box<Type>,
        effect: Effect,
        /// Whether calling the value may do something outside itself: call
        /// a tool, prompt or agent, ask a person, or use the database. Only
        /// a lambda that does so has it. A function type the source writes,
        /// `(Int) -> Int`, never does, so a value that has effects cannot be
        /// passed, stored or returned through one: where the value is called
        /// the effect analysis could not see what it does, and an
        /// `@trust` or `@budget` agent could be made to run a tool it may
        /// not. A built-in method's function parameter (`map`, `filter`)
        /// admits effects, because the method calls the value right where
        /// the call is written, and the value's effects already count there.
        has_effects: bool,
    },

    /// A tensor of `element`s with a shape (B51): `Tensor<Float32, [batch,
    /// 8]>`. A named dimension is a size two uses in one call must agree
    /// on; an empty shape is a scalar.
    Tensor {
        element: corvid_models::ElementType,
        shape: Vec<corvid_models::Dim>,
    },

    /// A list of homogeneous elements.
    List(Box<Type>),

    /// A key->value map with homogeneous keys and values
    /// (slice 45g). Insertion-order iteration; structural key
    /// equality; reads return `Option<V>`.
    Map(Box<Type>, Box<Type>),

    /// Compiler-known `Stream<T>`.
    Stream(Box<Type>),

    /// Compiler-known `Result<T, E>`.
    Result(Box<Type>, Box<Type>),

    /// Compiler-known `Option<T>`.
    Option(Box<Type>),

    /// Compiler-known `Weak<T>` / `Weak<T, {effects}>`.
    Weak(Box<Type>, WeakEffectRow),

    /// Compiler-known `Tainted<T>` (slice 50i) — a value derived from
    /// UNTRUSTED content (a `data: untrusted` effect source, or the
    /// output of a prompt that consumed one). Never assignable to
    /// `T`: taint must not launder silently. Refused as an argument
    /// to approval-requiring calls; unwrapped only by the explicit
    /// `trusted(expr)` boundary. Compile-time only — at runtime a
    /// `Tainted<String>` IS a `String`.
    Tainted(Box<Type>),
    /// Compiler-known `Uncertain<T>` (confidence on values CV-2): a value
    /// that carries how sure a model was of it, a number from 0 to 1 and
    /// nothing else. A prompt declared `-> T` is called at this type.
    /// Assignable to `T`, as `Grounded<T>` is, so a program that never
    /// reads the confidence is written as before, and a plain `T` fits
    /// where an `Uncertain<T>` is held, as a value its program is sure
    /// of. A `Grounded<T>` already carries a confidence in its grounding
    /// and is never wrapped again.
    Uncertain(Box<Type>),
    /// Compiler-known `Grounded<T>` — a value whose provenance chain
    /// includes at least one `data: grounded` source. The compiler
    /// verifies this statically by tracing data flow from retrieval
    /// tools through prompts to return types.
    Grounded(Box<Type>),

    /// Compiler-known `Partial<T>` for progressive structured streams.
    /// Field access on `Partial<Struct>` returns `Option<FieldType>`.
    Partial(Box<Type>),

    /// Compiler-known `ResumeToken<T>` for resuming interrupted streams.
    ResumeToken(Box<Type>),

    /// Compiler-known `Upload<Format>` (slice 51f) — a file upload
    /// crossing the HTTP boundary, where `Format` is a tag type
    /// (`Pdf`, `Image`, `Csv`, ...) that supplies default accepted
    /// MIME. An HTTP-boundary type: the application contract and its
    /// OpenAPI projection describe it (accepted MIME / max size /
    /// retention from an `@upload(...)` field attribute), and
    /// `corvid serve` receives it as multipart. Native codegen
    /// backends refuse to lower it, the same interpreter/serve-tier
    /// stance `DbHandle` takes.
    Upload(Box<Type>),

    /// Compiler-known `Page<Item>` (slice 51f) — one cursor-paginated
    /// page of `Item`s. Structurally `{ items: List<Item>,
    /// next_cursor: Option<String>, has_more: Bool }`; a route or
    /// agent returning `Page<Item>` advertises cursor pagination in
    /// the contract and accepts a `cursor` query parameter. Another
    /// HTTP-boundary type — codegen backends refuse to lower it.
    Page(Box<Type>),

    /// Compiler-known `Response<Body>` (B05): a connector response with
    /// its status and headers. Returned only by a connector operation
    /// that declares it; read with `status()`, `body()` and
    /// `header(name)`. It has no JSON form and never crosses a route,
    /// prompt, store or table boundary.
    Response(Box<Type>),

    /// Compiler-known `Conflict<Row>` (B09): why a table write did not
    /// happen — `Changed(current)`, `Deleted` or `Taken(holder)`. The
    /// cases say which of them this value can be: a written
    /// `Conflict<Row>` can be any, and each table operation returns only
    /// the ones it produces, so a `match` is complete when it covers
    /// those. [`ConflictCases`] has the rules.
    Conflict(Box<Type>, ConflictCases),

    /// Compiler-known `Ranked<T>` (embeddings E2): one result of a search
    /// or a reranker, the `item` and how close it is (`score`). A
    /// read-only record whose fields [`Type::ranked_fields`] lists. Only a
    /// search or a reranker makes one, so a score is always measured,
    /// never claimed: there is no constructor and no reading one from
    /// JSON.
    Ranked(Box<Type>),

    /// Compiler-known `TraceId` — an opaque handle to a recorded
    /// JSONL trace, used as the subject of a `replay <expr>:`
    /// expression. String literals coerce to `TraceId` inside a
    /// replay context so `replay "run.jsonl": ...` parses
    /// naturally; richer producers (`Trace::load(...)`) can land
    /// later without breaking the surface syntax. Phase 21 slice
    /// 21-inv-E-3.
    TraceId,

    /// Compiler-known `DbHandle` — an opaque, refcounted handle to
    /// a SQLite connection, returned by `std/db.cor`'s executing
    /// `db_open` tool and threaded through `db_query` /
    /// `db_execute`. Phase 33S3a introduces the type as a
    /// load-bearing language primitive: it can ONLY be constructed
    /// by the runtime's `db_open` dispatch path (mapped at the
    /// vm-value layer to `Value::DbHandle(Arc<DbHandleInner>)`),
    /// which means user code structurally cannot fabricate a
    /// connection. The opacity guarantee is what makes
    /// "executing SQLite is typed and tamper-proof" true at the
    /// language level rather than at the documentation level.
    /// Codegen backends (CL / Py / WASM) refuse to lower this
    /// type until cdylib codegen lands in a future slice;
    /// interpreter-tier execution is fully supported.
    DbHandle,

    /// Compiler-known `JsonValue` — an opaque, refcounted parsed
    /// JSON value, returned by `std/json.cor`'s executing
    /// `json_parse` tool and threaded through the typed accessor
    /// tools (`json_get_int` / `json_get_string` / etc.). Phase
    /// 33R5b-a introduces the type as a load-bearing language
    /// primitive: the value is the parsed JSON shape (a wrapper
    /// around `Arc<serde_json::Value>`), and the typed accessors
    /// return `Result<T, String>` so field-type mismatches surface
    /// as recoverable errors rather than panics.
    ///
    /// Unlike `DbHandle`, JsonValue has NO opacity gate at the
    /// `json_to_value` boundary because the payload IS the JSON
    /// shape — there is no underlying registry the value indexes
    /// into. Constructing `Value::JsonValue` from JSON is the
    /// natural conversion path; the JSON `null` / numbers /
    /// strings / arrays / objects all map directly.
    ///
    /// Native code refuses this type; it has no native form yet.
    JsonValue,

    /// Compiler-known `JsonBuilder` — an opaque, mutable builder
    /// for assembling JSON objects field-by-field. Returned by
    /// `std/json.cor`'s `json_object_new` and consumed by
    /// `json_object_set_*` (fluent — mutates the inner
    /// `Arc<Mutex<...>>` and returns the same builder) and
    /// `json_object_finish` (snapshots the current state and
    /// serialises to a `String`; the builder remains usable for
    /// further set+finish cycles).
    ///
    /// The Arc-of-Mutex design lets multiple references to the
    /// same builder all see each other's mutations — useful when
    /// passing a builder through a chain of agent calls. The
    /// snapshot semantics of `json_object_finish` means there is
    /// no "consumed builder" lifecycle to track; calling finish
    /// twice yields two independent strings reflecting the
    /// builder's state at each call.
    ///
    /// Codegen backends refuse to lower this type for the same
    /// reason as `JsonValue` — interpreter-only in 33R5b.
    JsonBuilder,

    /// Compiler-known `JsonError` — why `T.from_json(text)` failed.
    /// A read-only record whose fields are listed by
    /// [`crate::builtin_methods::json_error_fields`]: `path` (such as
    /// `items[1].quantity`, empty at the root), `expected`, `found`
    /// and `message`. At runtime it is an ordinary record value.
    JsonError,

    /// Compiler-known `Failure` — the outage a `try ... else failure ->
    /// ...` fallback answers. A read-only record whose fields are listed
    /// by [`crate::builtin_methods::failure_fields`]: `kind`, `call` and
    /// `message`. Only a caught outage makes one: there is no constructor
    /// and no reading one from JSON.
    Failure,

    /// Compiler-known `FailureKind` — what kind of outage a `Failure` is,
    /// one case per [`corvid_ast::FailureKind`]. A program matches on it;
    /// a new kind is a compile error at every exhaustive `match`.
    FailureKind,

    /// Compiler-known `RegexMatch` — one match of a regular
    /// expression (B03). A read-only record whose fields are listed by
    /// [`crate::builtin_methods::regex_match_fields`]: `text`, `start`
    /// and `end` in characters, and `groups`. At runtime it is an
    /// ordinary record value.
    RegexMatch,

    /// Compiler-known `Segment` — one stretch of a transcript (Native
    /// model inference N4d). A read-only record whose fields are listed
    /// by [`crate::builtin_methods::segment_fields`]: `start` and `end`
    /// in the recording, and the words said as `text`, which is
    /// `Tainted`: a transcript is what someone said, not an instruction.
    /// Only `transcribe` makes one.
    Segment,

    /// Compiler-known `TextChunk` (embeddings E4b): one piece of a text
    /// `text.chunks(size)` cut, a read-only record whose fields are listed
    /// by [`crate::builtin_methods::text_chunk_fields`]: the piece's
    /// `text`, and its `start` and `end` in the original, in characters.
    /// Only `chunks` makes one.
    TextChunk,

    /// Compiler-known `Refused`: a value a field's rule refused, which
    /// `Type.field.check(value)` returns as its `Err`
    /// (`docs/proposals/ask-a-rule-before-storing.md`). A read-only record
    /// whose fields are listed by
    /// [`crate::builtin_methods::refused_fields`]: the `field`, the `rule`
    /// as written, the `message` a person reads and the value `found`.
    /// Only `check` makes one.
    Refused,

    /// What a call of a model with several outputs returns (Native model
    /// inference N6), written `detector.Outputs`: a read-only record with a
    /// field per output, named and typed as the file declares it. It
    /// belongs to its model: another model's outputs are another type.
    ModelOutputs(ModelOutputs),

    /// `Embedding<text_small>` (embeddings E1): a vector a declared model
    /// produced, typed by that model. An embedding from another model is
    /// another type, even of the same dimension, because its numbers mean
    /// something else; it has no public JSON form.
    Embedding(EmbeddingOf),

    /// Synthetic struct-like value for backend route path captures.
    RouteParams(Vec<(String, Type)>),

    /// Placeholder when the checker can't determine a precise type.
    /// Propagates without cascading errors.
    Unknown,
}

impl Type {
    /// The fields of a `Page<Item>` envelope in declaration order:
    /// the items, the cursor of the next page if there is one, and
    /// whether there is one.
    pub fn page_fields(item: &Type) -> [(&'static str, Type); 3] {
        [
            ("items", Type::List(Box::new(item.clone()))),
            ("next_cursor", Type::Option(Box::new(Type::String))),
            ("has_more", Type::Bool),
        ]
    }

    /// The fields of a `Ranked<Item>` in display order: the item, and its
    /// score. The checker, the runtime, the JSON form, the contract and
    /// every client read the shape from here.
    pub fn ranked_fields(item: &Type) -> [(&'static str, Type); 2] {
        [("item", item.clone()), ("score", Type::Float)]
    }

    /// The type a bare compiler-known name denotes in source (`Int`,
    /// `DbHandle`, `JsonValue`, ...), or `None` for a name that must be
    /// looked up among declarations. The checker, the IR lowerer and
    /// the ABI emitter all resolve names through this one table.
    /// The signed-in caller a `requires` route binds as `actor`: id,
    /// tenant, display name, and the roles and permissions it holds.
    /// The checker, the lowerer and every other layer use this one
    /// definition.
    pub fn actor() -> Type {
        Type::RouteParams(vec![
            ("id".to_string(), Type::String),
            ("tenant".to_string(), Type::String),
            ("display_name".to_string(), Type::String),
            ("roles".to_string(), Type::List(Box::new(Type::String))),
            ("permissions".to_string(), Type::List(Box::new(Type::String))),
        ])
    }

    /// The built-in type `name` names in a file, given whether the file
    /// itself declares or imports a type by that name. The core scalars
    /// (`Int`, `Float`, `String`, `Bool`, `Nothing`) always mean the
    /// built-in, and the checker refuses a declaration that reuses one.
    /// Every other built-in yields to the program's own type, so adding a
    /// built-in later (as `Caller` and `JsonError` were) never changes the
    /// meaning of a program that already had a type of that name; the
    /// checker warns where the program's type hides the built-in.
    pub fn builtin_named(name: &str, declared_in_file: bool) -> Option<Type> {
        let known = Self::compiler_known(name)?;
        (!declared_in_file || Self::is_reserved_name(name)).then_some(known)
    }

    /// Whether `name` is a core scalar a program can never declare.
    pub fn is_reserved_name(name: &str) -> bool {
        matches!(name, "Int" | "Float" | "String" | "Bool" | "Nothing")
    }

    pub fn compiler_known(name: &str) -> Option<Type> {
        Some(match name {
            "Int" => Type::Int,
            "Float" => Type::Float,
            "Decimal" => Type::Decimal,
            "Duration" => Type::Duration,
            "Instant" => Type::Instant,
            "TimeZone" => Type::TimeZone,
            "ZonedTime" => Type::ZonedTime,
            "Currency" => Type::Currency,
            "Locale" => Type::Locale,
            "Bytes" => Type::Bytes,
            "Secret" => Type::Secret,
            "String" => Type::String,
            "Bool" => Type::Bool,
            "Nothing" => Type::Nothing,
            // Opaque runtime handles: only the executing stdlib tools
            // (`db_open`, `json_parse`, `json_object_new`) produce them.
            "DbHandle" => Type::DbHandle,
            "TraceId" => Type::TraceId,
            "JsonValue" => Type::JsonValue,
            "JsonBuilder" => Type::JsonBuilder,
            "JsonError" => Type::JsonError,
            "Failure" => Type::Failure,
            "FailureKind" => Type::FailureKind,
            "RegexMatch" => Type::RegexMatch,
            "Segment" => Type::Segment,
            "TextChunk" => Type::TextChunk,
            "Refused" => Type::Refused,
            "Caller" => Type::actor(),
            _ => return None,
        })
    }

    /// Human-readable name used in diagnostic messages. A declared
    /// struct reads `struct`; [`Self::display_name_with`] names it.
    pub fn display_name(&self) -> String {
        self.display_name_with(&|_| None)
    }

    /// The type's name, with each declared struct named by `struct_name`
    /// (`struct` when it gives none). The one renderer of a resolved
    /// type: diagnostics use it without names, and the Application
    /// Contract uses it to name the type an alias stands for.
    pub fn display_name_with(&self, struct_name: &dyn Fn(DefId) -> Option<String>) -> String {
        let name = |ty: &Type| ty.display_name_with(struct_name);
        match self {
            Type::Int => "Int".into(),
            Type::Float => "Float".into(),
            Type::Decimal => "Decimal".into(),
            Type::Duration => "Duration".into(),
            Type::Instant => "Instant".into(),
            Type::TimeZone => "TimeZone".into(),
            Type::ZonedTime => "ZonedTime".into(),
            Type::Currency => "Currency".into(),
            Type::Locale => "Locale".into(),
            Type::Bytes => "Bytes".into(),
            Type::Secret => "Secret".into(),
            Type::String => "String".into(),
            Type::Bool => "Bool".into(),
            Type::Nothing => "Nothing".into(),
            Type::Struct(id) => struct_name(*id).unwrap_or_else(|| "struct".into()),
            Type::ImportedStruct(imported) => imported.name.clone(),
            // As the source writes it: `(String, Int) -> View`.
            Type::Function { params, ret, .. } => {
                format!("({}) -> {}", params.iter().map(name).collect::<Vec<_>>().join(", "), name(ret))
            }
            Type::Tensor { element, shape } => corvid_models::tensor_type_text(*element, shape),
            Type::List(inner) => format!("List<{}>", name(inner)),
            Type::Map(k, v) => format!("Map<{}, {}>", name(k), name(v)),
            Type::Stream(inner) => format!("Stream<{}>", name(inner)),
            Type::Result(ok, err) => {
                format!("Result<{}, {}>", name(ok), name(err))
            }
            Type::Option(inner) => format!("Option<{}>", name(inner)),
            Type::Weak(inner, effects) => {
                if effects.is_any() {
                    format!("Weak<{}>", name(inner))
                } else {
                    let names = effects
                        .effects()
                        .into_iter()
                        .map(|effect| match effect {
                            corvid_ast::WeakEffect::ToolCall => "tool_call",
                            corvid_ast::WeakEffect::Llm => "llm",
                            corvid_ast::WeakEffect::Approve => "approve",
                            corvid_ast::WeakEffect::Human => "human",
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("Weak<{}, {{{names}}}>", name(inner))
                }
            }
            Type::Grounded(inner) => format!("Grounded<{}>", name(inner)),
            Type::Tainted(inner) => format!("Tainted<{}>", name(inner)),
            Type::Uncertain(inner) => format!("Uncertain<{}>", name(inner)),
            Type::Partial(inner) => format!("Partial<{}>", name(inner)),
            Type::ResumeToken(inner) => format!("ResumeToken<{}>", name(inner)),
            // A format (`Csv`) is a tag only the contract reads, so the
            // checker does not know it: the type is named without one, and
            // never as `Upload<<unknown>>`.
            Type::Upload(inner) if matches!(**inner, Type::Unknown) => "Upload".into(),
            Type::Upload(inner) => format!("Upload<{}>", name(inner)),
            Type::Page(inner) => format!("Page<{}>", name(inner)),
            Type::Response(inner) => format!("Response<{}>", name(inner)),
            Type::Conflict(row, _) => format!("Conflict<{}>", name(row)),
            Type::Ranked(item) => format!("Ranked<{}>", name(item)),
            Type::TraceId => "TraceId".into(),
            Type::DbHandle => "DbHandle".into(),
            Type::JsonValue => "JsonValue".into(),
            Type::JsonBuilder => "JsonBuilder".into(),
            Type::JsonError => "JsonError".into(),
            Type::Failure => "Failure".into(),
            Type::FailureKind => "FailureKind".into(),
            Type::RegexMatch => "RegexMatch".into(),
            Type::Segment => "Segment".into(),
            Type::TextChunk => "TextChunk".into(),
            Type::Refused => "Refused".into(),
            Type::ModelOutputs(outputs) => outputs.type_name(),
            Type::Embedding(of) => format!("Embedding<{}>", of.model),
            Type::RouteParams(_) if *self == Type::actor() => "Caller".into(),
            Type::RouteParams(_) => "route path params".into(),
            Type::Unknown => "<unknown>".into(),
        }
    }

    /// Strip every `Grounded<>` wrapper, returning the inner
    /// non-grounded type. A (degenerate) `Grounded<Grounded<T>>`
    /// normalises to `T`.
    ///
    /// The single source of truth for "see through grounding." A
    /// `Grounded<T>` value is operationally a `T` carrying provenance;
    /// any site that routes on the *shape* of a type — the operator
    /// checks (`checker/ops.rs`), the wrapping-int IR-lowering test
    /// (`corvid-ir`), the native operand-routing decisions
    /// (`corvid-codegen-cl`) — must see through the wrapper so a
    /// grounded operand routes exactly as its inner type would.
    pub fn ungrounded(&self) -> &Type {
        match self {
            Type::Grounded(inner) => inner.ungrounded(),
            other => other,
        }
    }

    /// The value type an `Uncertain<T>` carries: `T`, through every such
    /// wrapper; any other type is itself (confidence on values CV-2).
    pub fn certain(&self) -> &Type {
        match self {
            Type::Uncertain(inner) => inner.certain(),
            other => other,
        }
    }

    /// The type of the value itself: this type without the wrappers that
    /// only ride on a value (`Tainted`, `Grounded`, `Uncertain`), however
    /// they are nested. What a site that routes on a value's shape reads:
    /// an operator, an index, a condition, a loop.
    pub fn bare(&self) -> &Type {
        match self {
            Type::Tainted(inner) | Type::Grounded(inner) | Type::Uncertain(inner) => inner.bare(),
            other => other,
        }
    }

    /// What a field's or parameter's built-in `where` rule measures on a
    /// slot of this type: on an `Option<T>`, the `T` it holds when it
    /// holds one, because `None` always passes (the rule describes the
    /// value, and the `Option` says it may be absent); on any other type,
    /// the type itself. One `Option` is opened, never two, so
    /// `Option<Option<String>>` is measured as an `Option` and refused.
    ///
    /// The one rule for which type a rule is said of: the lowering to the
    /// program that runs, native code's check, the shared decoder of what
    /// arrives from outside and a form's control all ask it, and each
    /// passes `None` (the interpreter's `OptionNone`, JSON's `null`,
    /// native code's empty pointer) without asking the rule. The checker
    /// reads the same rule from the written type
    /// (`Checker::refined_type_name`).
    pub fn ruled(&self) -> &Type {
        match self {
            Type::Option(inner) => inner,
            other => other,
        }
    }

    /// What a built-in rule on a slot of this type measures, which decides
    /// the words a person is told when it refuses a value
    /// (`corvid_ast::Refinement::told`): a `List`'s items, a `String`'s
    /// characters, and otherwise the number itself. Said of the value the
    /// slot holds ([`Type::ruled`]), seen through `Tainted` and
    /// `Uncertain`, which hold the same value at run time. The interpreter's
    /// stop and native code's stop both ask it.
    pub fn rule_measures(&self) -> corvid_ast::Measured {
        fn held(ty: &Type) -> &Type {
            match ty {
                Type::Tainted(inner) | Type::Uncertain(inner) => held(inner),
                other => other,
            }
        }
        match held(held(self).ruled()) {
            Type::List(_) => corvid_ast::Measured::Items,
            Type::String => corvid_ast::Measured::Characters,
            _ => corvid_ast::Measured::Number,
        }
    }

    /// Whether a value of this type carries a confidence and no sources:
    /// an `Uncertain<T>`, marked untrusted or not.
    pub fn is_uncertain(&self) -> bool {
        matches!(self.untainted(), Type::Uncertain(_))
    }

    /// This type as the result of an operation one of whose inputs was
    /// uncertain (confidence on values CV-2): one `Uncertain` wrapper,
    /// under a `Tainted` mark, never two. A grounded result keeps its
    /// confidence in its grounding. `Nothing`, a function and a stream are
    /// not values a confidence rides on, and stay as they are.
    pub fn uncertain(self) -> Type {
        match self {
            Type::Tainted(inner) => Type::Tainted(Box::new(inner.uncertain())),
            kept @ (Type::Uncertain(_)
            | Type::Grounded(_)
            | Type::Unknown
            | Type::Nothing
            | Type::Function { .. }
            | Type::Stream(_)) => kept,
            other => Type::Uncertain(Box::new(other)),
        }
    }

    /// This type with every `Uncertain<T>` inside it read as its `T`: how
    /// a value is laid out while confidence has no run-time form of its
    /// own (until CV-3).
    pub fn without_uncertain(mut self) -> Type {
        fn erase(ty: &mut Type) -> bool {
            let Type::Uncertain(inner) = ty else { return false };
            let mut inner = std::mem::replace(&mut **inner, Type::Unknown);
            inner.replace_within(&mut erase);
            *ty = inner;
            true
        }
        self.replace_within(&mut erase);
        self
    }

    /// Slice 50i — strip `Tainted<>` wrapper(s) for operator
    /// contagion, mirroring [`Self::ungrounded`].
    pub fn untainted(&self) -> &Type {
        match self {
            Type::Tainted(inner) => inner.untainted(),
            other => other,
        }
    }

    /// Whether this type is or names `Secret` among its type arguments:
    /// `Secret`, `List<Secret>`, `Result<Secret, String>`, a function
    /// taking one. A declared record holding a `Secret` field is not
    /// seen here, because its fields live in its declaration; callers
    /// that can see declarations walk the fields too.
    /// Whether a `Response` appears anywhere inside this type.
    pub fn mentions_response(&self) -> bool {
        self.mentions(&|ty| matches!(ty, Type::Response(_)))
    }

    /// Whether this type holds an `Embedding`, so a record field of it
    /// never leaves the server: the application contract leaves the field
    /// out, and the public JSON encoder leaves it out of every route,
    /// action and tool payload. One rule, read by both.
    pub fn mentions_embedding(&self) -> bool {
        self.mentions(&|ty| matches!(ty, Type::Embedding(_)))
    }

    pub fn mentions_secret(&self) -> bool {
        self.mentions(&|ty| matches!(ty, Type::Secret))
    }

    /// Whether this type, or a type inside it, is one the checker could
    /// not work out: a name nothing declares, or a type an error was
    /// already reported for. A check that judges what a type can do (be
    /// ordered, be a form field) says nothing about such a type: its
    /// answer would be a second error about a type the author never
    /// wrote, and it goes when the first is fixed.
    pub fn did_not_resolve(&self) -> bool {
        self.mentions(&|ty| matches!(ty, Type::Unknown))
    }

    /// Whether this type is, or holds, a function value that has effects
    /// (see `Type::Function::has_effects`).
    pub fn holds_function_with_effects(&self) -> bool {
        self.mentions(&|ty| matches!(ty, Type::Function { has_effects: true, .. }))
    }

    /// This type with every function value in it read as having no
    /// effects: what a value would be if only its effects kept it from
    /// fitting a type.
    pub fn without_function_effects(&self) -> Type {
        let mut ty = self.clone();
        ty.replace_within(&mut |part| {
            if let Type::Function { has_effects, .. } = part {
                *has_effects = false;
            }
            false
        });
        ty
    }

    /// This type with every function value it holds read as admitting
    /// effects: the type of a slot that may hold a function that does
    /// things, such as a parameter of an agent that declares no limits.
    /// A function's parameters keep what they were written as: a function
    /// that takes a function promises what it will call that function
    /// with, and admitting effects there would ask more of a value, not
    /// less.
    pub fn admitting_function_effects(&self) -> Type {
        let mut ty = self.clone();
        ty.replace_within(&mut |part| {
            if let Type::Function { has_effects, ret, .. } = part {
                *has_effects = true;
                **ret = ret.admitting_function_effects();
                return true;
            }
            false
        });
        ty
    }

    /// The types written directly inside this one: `Login` of
    /// `List<Login>`, both sides of a `Map`, a function's parameters and
    /// its result. Every walk through a type takes its parts from here, so
    /// a new wrapper is placed once, and has to be: the match has no
    /// catch-all, because a wrapper a walk does not enter is one that can
    /// hide a `Secret`.
    ///
    /// A declared record has none here. Its fields live in its declaration,
    /// which a walk that has the declarations enters itself.
    pub fn parts(&self) -> Vec<&Type> {
        match self {
            Type::List(inner)
            | Type::Option(inner)
            | Type::Tainted(inner)
            | Type::Uncertain(inner)
            | Type::Grounded(inner)
            | Type::Stream(inner)
            | Type::Partial(inner)
            | Type::ResumeToken(inner)
            | Type::Upload(inner)
            | Type::Page(inner)
            | Type::Response(inner)
            | Type::Conflict(inner, _)
            | Type::Ranked(inner)
            | Type::Weak(inner, _) => vec![&**inner],
            Type::Map(a, b) | Type::Result(a, b) => vec![&**a, &**b],
            Type::Function { params, ret, .. } => params.iter().chain(std::iter::once(&**ret)).collect(),
            Type::RouteParams(params) => params.iter().map(|(_, param)| param).collect(),
            Type::ModelOutputs(outputs) => outputs.fields.iter().map(|(_, field)| field).collect(),
            Type::Struct(_) | Type::ImportedStruct(_) => Vec::new(),
            Type::Int
            | Type::Float
            | Type::Decimal
            | Type::Duration
            | Type::Instant
            | Type::TimeZone
            | Type::ZonedTime
            | Type::Currency
            | Type::Locale
            | Type::Bytes
            | Type::Secret
            | Type::String
            | Type::Bool
            | Type::Nothing
            | Type::Tensor { .. }
            | Type::TraceId
            | Type::DbHandle
            | Type::JsonValue
            | Type::JsonBuilder
            | Type::JsonError
            | Type::Failure
            | Type::FailureKind
            | Type::RegexMatch
            | Type::Segment
            | Type::TextChunk
            | Type::Refused
            | Type::Embedding(_)
            | Type::Unknown => Vec::new(),
        }
    }

    /// Whether this type, or any type inside it, satisfies `found`. It
    /// does not enter a declared record's fields ([`Type::parts`]).
    pub fn mentions(&self, found: &dyn Fn(&Type) -> bool) -> bool {
        found(self) || self.parts().into_iter().any(|part| part.mentions(found))
    }

    /// Offer this type, and then each type inside it, to `replace`, the
    /// mutable twin of [`Type::mentions`]. When `replace` rewrites a type
    /// it returns true and its parts are not visited. Returns whether
    /// anything was replaced. Like `mentions`, it does not enter a
    /// declared record's fields.
    pub fn replace_within(&mut self, replace: &mut dyn FnMut(&mut Type) -> bool) -> bool {
        if replace(self) {
            return true;
        }
        match self {
            Type::List(inner)
            | Type::Option(inner)
            | Type::Tainted(inner)
            | Type::Uncertain(inner)
            | Type::Grounded(inner)
            | Type::Stream(inner)
            | Type::Partial(inner)
            | Type::ResumeToken(inner)
            | Type::Upload(inner)
            | Type::Page(inner)
            | Type::Response(inner)
            | Type::Conflict(inner, _)
            | Type::Ranked(inner)
            | Type::Weak(inner, _) => inner.replace_within(replace),
            Type::Map(a, b) | Type::Result(a, b) => {
                let a = a.replace_within(replace);
                b.replace_within(replace) | a
            }
            Type::Function { params, ret, .. } => {
                let mut found = ret.replace_within(replace);
                for param in params {
                    found |= param.replace_within(replace);
                }
                found
            }
            Type::ModelOutputs(outputs) => {
                let mut found = false;
                for (_, field) in &mut outputs.fields {
                    found |= field.replace_within(replace);
                }
                found
            }
            Type::RouteParams(params) => {
                let mut found = false;
                for (_, param) in params {
                    found |= param.replace_within(replace);
                }
                found
            }
            _ => false,
        }
    }

    /// Whether a `pub extern "c"` signature passes this type as a
    /// `const char*` of its public JSON rather than a C scalar: the one
    /// rule the checker, the code generator and the C header ask.
    pub fn crosses_c_abi_as_json(&self) -> bool {
        matches!(
            self,
            Type::Struct(_) | Type::ImportedStruct(_) | Type::List(_) | Type::Option(_) | Type::Result(_, _) | Type::Map(_, _)
        )
    }

    /// Is this type compatible with `other` in a value-assignment position?
    ///
    /// Structurally identical types match and `Unknown` matches anything
    /// (to avoid error cascades). An `Int` never widens to a `Float`
    /// silently: an integer literal in a `Float` slot is typed `Float` by
    /// the checker, and a value converts with `.to_float()`.
    pub fn is_assignable_to(&self, other: &Type) -> bool {
        match (self, other) {
            // A function value with effects is never laundered through a
            // slot of unknown type: from there it could reach a function
            // type that promises none.
            (value, Type::Unknown) if value.holds_function_with_effects() => false,
            (Type::Unknown, _) | (_, Type::Unknown) => true,
            (Type::List(a), Type::List(b)) => a.is_assignable_to(b),
            (Type::Map(ka, va), Type::Map(kb, vb)) => {
                ka.is_assignable_to(kb) && va.is_assignable_to(vb)
            }
            (Type::Stream(a), Type::Stream(b)) => a.is_assignable_to(b),
            (Type::Option(a), Type::Option(b)) => a.is_assignable_to(b),
            (Type::Result(ok_a, err_a), Type::Result(ok_b, err_b)) => {
                ok_a.is_assignable_to(ok_b) && err_a.is_assignable_to(err_b)
            }
            (Type::Weak(inner_a, effects_a), Type::Weak(inner_b, effects_b)) => {
                inner_a.is_assignable_to(inner_b) && effects_a == effects_b
            }
            (Type::Grounded(a), Type::Grounded(b)) => a.is_assignable_to(b),
            (Type::Tainted(a), Type::Tainted(b)) => a.is_assignable_to(b),
            (Type::Uncertain(a), Type::Uncertain(b)) => a.is_assignable_to(b),
            // Deliberately NO `Tainted<T>` → `T` coercion (contrast
            // Grounded's legacy rule below): taint never launders
            // silently — `trusted(expr)` is the only exit.
            (Type::Partial(a), Type::Partial(b)) => a.is_assignable_to(b),
            (Type::ResumeToken(a), Type::ResumeToken(b)) => a.is_assignable_to(b),
            (Type::Conflict(a, cases_a), Type::Conflict(b, cases_b)) => {
                a.is_assignable_to(b) && cases_a.is_within(*cases_b)
            }
            (Type::Ranked(a), Type::Ranked(b)) => a.is_assignable_to(b),
            (Type::RouteParams(a), Type::RouteParams(b)) => a == b,
            // Function types (45j): parameters are contravariant,
            // the return type covariant. The legacy binary effect is
            // ignored for assignability — lambdas are always Safe. A value
            // with effects fits only a function type that admits them.
            (
                Type::Function {
                    params: pa,
                    ret: ra,
                    has_effects: effects_a,
                    ..
                },
                Type::Function {
                    params: pb,
                    ret: rb,
                    has_effects: effects_b,
                    ..
                },
            ) => {
                (!effects_a || *effects_b)
                    && pa.len() == pb.len()
                    && pb.iter().zip(pa.iter()).all(|(b, a)| b.is_assignable_to(a))
                    && ra.is_assignable_to(rb)
            }
            // A tensor fits a tensor type of its element and rank whose
            // every size it meets: a fixed size meets the same size or a
            // named (open) one; a named size is not known, so it never
            // meets a fixed one.
            (
                Type::Tensor { element: ea, shape: sa },
                Type::Tensor { element: eb, shape: sb },
            ) => {
                ea == eb
                    && sa.len() == sb.len()
                    && sa.iter().zip(sb).all(|(a, b)| match (a, b) {
                        (_, corvid_models::Dim::Named(_)) => true,
                        (corvid_models::Dim::Fixed(a), corvid_models::Dim::Fixed(b)) => a == b,
                        (corvid_models::Dim::Named(_), corvid_models::Dim::Fixed(_)) => false,
                    })
            }
            // Legacy compatibility: Grounded<T> remains assignable to T.
            // New code should prefer `.unwrap_discarding_sources()` so the
            // provenance drop is visible in source and IR.
            (Type::Grounded(inner), other) => inner.is_assignable_to(other),
            // An uncertain value is its value wherever the value is
            // wanted (confidence on values CV-2): dropping a confidence
            // is silent in ordinary code, and refused only on the way to
            // a confidence gate (CV-5).
            (Type::Uncertain(inner), other) => inner.is_assignable_to(other),
            // A plain value fits where an uncertain one is held, as a
            // value the program is sure of: `label = classify(ticket)`
            // followed by `label = "unknown"` is one variable. An
            // untrusted value does not, since `Tainted` has no way out
            // but `trusted(...)`.
            (other, Type::Uncertain(inner)) => other.is_assignable_to(inner),
            (a, b) => a == b,
        }
    }

    /// Whether every value of this type is a value of `other` and every
    /// value of `other` one of this: the two are one type, but for parts
    /// the checker does not know (`List<Unknown>` from `[]` beside a
    /// `List<Int>`). A name bound again inside a branch or a loop must keep
    /// a type it holds the same values as, since code after the branch, or
    /// the loop's next pass, may still find the earlier value
    /// (`checker/branch_bindings.rs`).
    pub fn holds_the_same_values_as(&self, other: &Type) -> bool {
        self.is_assignable_to(other) && other.is_assignable_to(self)
    }

    /// The narrowest type both `self` and `other` are assignable to,
    /// when there is one: the wider of the two, or, for conflicts with
    /// different cases (an `insert`'s beside a `delete`'s), a conflict
    /// holding the cases of both. Match arms and branches join with it.
    pub fn join(&self, other: &Type) -> Option<Type> {
        // An uncertain value beside a plain one joins as uncertain,
        // whichever is written first: the plain one is sure, and the
        // other's confidence is not dropped by the order of two arms.
        if other.is_uncertain() && !self.is_uncertain() && self.is_assignable_to(other) && other.is_assignable_to(self) {
            return Some(other.clone());
        }
        if other.is_assignable_to(self) {
            return Some(self.clone());
        }
        if self.is_assignable_to(other) {
            return Some(other.clone());
        }
        Some(match (self, other) {
            (Type::Conflict(a, cases_a), Type::Conflict(b, cases_b)) => {
                Type::Conflict(Box::new(a.join(b)?), cases_a.union(*cases_b))
            }
            (Type::Result(ok_a, err_a), Type::Result(ok_b, err_b)) => {
                Type::Result(Box::new(ok_a.join(ok_b)?), Box::new(err_a.join(err_b)?))
            }
            (Type::Option(a), Type::Option(b)) => Type::Option(Box::new(a.join(b)?)),
            (Type::List(a), Type::List(b)) => Type::List(Box::new(a.join(b)?)),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tensor_tests {
    use super::Type;
    use corvid_models::{Dim, ElementType};

    fn tensor(element: ElementType, shape: &[Dim]) -> Type {
        Type::Tensor { element, shape: shape.to_vec() }
    }

    /// A fixed size fits the same size or a named one; a named size never
    /// fits a fixed one; element and rank must match.
    #[test]
    fn a_tensor_fits_a_type_whose_sizes_it_meets() {
        let fixed = tensor(ElementType::Float32, &[Dim::Fixed(1), Dim::Fixed(8)]);
        let batch = tensor(ElementType::Float32, &[Dim::Named("batch".into()), Dim::Fixed(8)]);
        let other_name = tensor(ElementType::Float32, &[Dim::Named("n".into()), Dim::Fixed(8)]);
        assert!(fixed.is_assignable_to(&batch));
        assert!(batch.is_assignable_to(&other_name), "an open size fits any open size");
        assert!(!batch.is_assignable_to(&fixed), "an unknown size is never promised fixed");
        assert!(!fixed.is_assignable_to(&tensor(ElementType::Float32, &[Dim::Fixed(1), Dim::Fixed(9)])));
        assert!(!fixed.is_assignable_to(&tensor(ElementType::Float64, &[Dim::Fixed(1), Dim::Fixed(8)])));
        assert!(!fixed.is_assignable_to(&tensor(ElementType::Float32, &[Dim::Fixed(8)])));
    }
}

#[cfg(test)]
mod conflict_tests {
    use super::{ConflictCase, ConflictCases, Type};

    fn conflict(cases: &[ConflictCase]) -> Type {
        Type::Conflict(Box::new(Type::String), ConflictCases::of(cases))
    }

    /// An `insert`'s conflict (only `Taken`) goes where any conflict is
    /// expected, never the other way round.
    #[test]
    fn a_narrower_conflict_is_assignable_to_a_wider_one() {
        let taken = conflict(&[ConflictCase::Taken]);
        let any = Type::Conflict(Box::new(Type::String), ConflictCases::ALL);
        assert!(taken.is_assignable_to(&any));
        assert!(!any.is_assignable_to(&taken));
        assert_eq!(taken.display_name(), "Conflict<String>");
    }

    /// An `insert`'s conflict beside a `delete`'s joins into one holding
    /// the cases of both, inside a `Result` too.
    #[test]
    fn conflicts_join_into_the_union_of_their_cases() {
        let taken = conflict(&[ConflictCase::Taken]);
        let stale = conflict(&[ConflictCase::Changed, ConflictCase::Deleted]);
        assert_eq!(taken.join(&stale), Some(Type::Conflict(Box::new(Type::String), ConflictCases::ALL)));
        let result = |err: Type| Type::Result(Box::new(Type::Int), Box::new(err));
        assert_eq!(
            result(taken.clone()).join(&result(stale)),
            Some(result(Type::Conflict(Box::new(Type::String), ConflictCases::ALL)))
        );
        assert_eq!(taken.join(&Type::Int), None);
        let cases: Vec<&str> = ConflictCases::of(&[ConflictCase::Taken, ConflictCase::Changed]).cases().map(ConflictCase::name).collect();
        assert_eq!(cases, ["Changed", "Taken"]);
    }
}

#[cfg(test)]
mod tests {
    use super::Type;

    #[test]
    fn stream_display_name_and_assignability_follow_inner_type() {
        let stream = Type::Stream(Box::new(Type::String));
        assert_eq!(stream.display_name(), "Stream<String>");
        assert!(stream.is_assignable_to(&Type::Stream(Box::new(Type::String))));
        assert!(!stream.is_assignable_to(&Type::Stream(Box::new(Type::Int))));
    }
}

#[cfg(test)]
mod uncertain_tests {
    use super::Type;

    fn uncertain(inner: Type) -> Type {
        Type::Uncertain(Box::new(inner))
    }

    /// An uncertain value is its value wherever the value is wanted, and
    /// a plain value fits where an uncertain one is held, as a sure one.
    #[test]
    fn an_uncertain_value_goes_where_its_value_is_wanted() {
        let answer = uncertain(Type::Int);
        assert_eq!(answer.display_name(), "Uncertain<Int>");
        assert!(answer.is_assignable_to(&Type::Int), "the confidence is dropped silently");
        assert!(answer.is_assignable_to(&uncertain(Type::Int)), "or kept, where the type says so");
        assert!(Type::Int.is_assignable_to(&answer), "a plain value is one the program is sure of");
        assert!(!Type::Tainted(Box::new(Type::Int)).is_assignable_to(&answer), "an untrusted value keeps its mark");
        assert!(!answer.is_assignable_to(&Type::String));
        assert!(!answer.is_assignable_to(&uncertain(Type::String)));
    }

    /// Beside a plain value an uncertain one joins as uncertain, in
    /// either order; an operation's result is wrapped once, under a
    /// `Tainted` mark, and a grounded result is left as it is.
    #[test]
    fn uncertain_joins_and_results_keep_one_wrapper() {
        let answer = uncertain(Type::String);
        assert_eq!(answer.join(&Type::String), Some(answer.clone()));
        assert_eq!(Type::String.join(&answer), Some(answer.clone()));
        assert_eq!(Type::String.uncertain(), answer);
        assert_eq!(answer.clone().uncertain(), answer);
        let tainted = Type::Tainted(Box::new(Type::String));
        assert_eq!(tainted.uncertain(), Type::Tainted(Box::new(answer.clone())));
        let grounded = Type::Grounded(Box::new(Type::String));
        assert_eq!(grounded.clone().uncertain(), grounded);
        assert_eq!(Type::Nothing.uncertain(), Type::Nothing);
        assert!(Type::Tainted(Box::new(answer.clone())).is_uncertain());
        assert_eq!(Type::Tainted(Box::new(Type::Grounded(Box::new(Type::Int)))).bare(), &Type::Int);
        let nested = Type::List(Box::new(uncertain(Type::Option(Box::new(uncertain(Type::Int))))));
        assert_eq!(nested.without_uncertain(), Type::List(Box::new(Type::Option(Box::new(Type::Int)))));
    }

    /// It is found by a search through a type and stripped by `certain`,
    /// through every such wrapper, as the other wrappers are.
    #[test]
    fn an_uncertain_type_is_seen_inside_another_and_stripped_to_its_value() {
        let listed = Type::List(Box::new(uncertain(Type::String)));
        assert!(listed.mentions(&|ty| matches!(ty, Type::Uncertain(_))));
        assert!(!Type::List(Box::new(Type::String)).mentions(&|ty| matches!(ty, Type::Uncertain(_))));
        assert_eq!(uncertain(uncertain(Type::Bool)).certain(), &Type::Bool);
        assert_eq!(Type::Bool.certain(), &Type::Bool);
        let mut rewritten = listed;
        assert!(rewritten.replace_within(&mut |ty| match ty {
            Type::Uncertain(inner) => {
                *ty = (**inner).clone();
                true
            }
            _ => false,
        }));
        assert_eq!(rewritten, Type::List(Box::new(Type::String)));
    }
}
