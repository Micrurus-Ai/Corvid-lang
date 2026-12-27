//! IR node types.
//!
//! A flatter, normalized form of the typed AST. References are already
//! resolved to `DefId`/`LocalId`; every expression carries its `Type`.

use corvid_ast::{
    Backoff, BackpressurePolicy, BinaryOp, Effect, HttpMethod, RouteResponseKind, Span, UnaryOp,
};
use corvid_resolve::{DefId, LocalId};
use corvid_types::Type;

/// The files a program was compiled from ([`IrFile::sources`]).
#[derive(Debug, Clone, Default)]
pub struct ProgramSources {
    /// The root file.
    pub root: ShownSource,
    /// Each imported module's file, by the path `IrFile::agent_sources`
    /// names it with.
    pub modules: std::collections::HashMap<std::path::PathBuf, ShownSource>,
    /// The project the program belongs to: the nearest directory above the
    /// root file holding a `corvid.toml`, or the root file's own. What a
    /// built program carries beside it is named relative to it.
    pub project: std::path::PathBuf,
}

/// One source file: the path a person is shown for it, relative to the
/// project and never the build machine's own, and its text.
#[derive(Debug, Clone, Default)]
pub struct ShownSource {
    pub shown: String,
    pub text: String,
}

/// A full `.cor` file in IR form.
#[derive(Debug, Clone)]
pub struct IrFile {
    /// Digest of the resolved import graph used by the native executable cache.
    pub import_fingerprint: Option<[u8; 32]>,
    /// The directory of the program's root file, set by the driver when it
    /// compiles a file on disk; `None` for a source with no path. Native
    /// code finds a model an imported module declares by the module's path
    /// relative to it ([`crate::module_key`], native local models NL-6).
    pub root_dir: Option<std::path::PathBuf>,
    /// The program's root file, as a full path, set with [`Self::root_dir`].
    /// A compiled program whose `traces:` block records names it in each
    /// trace, by its way from the trace directory, so `corvid replay` needs
    /// no `--source`.
    pub source_path: Option<std::path::PathBuf>,
    pub imports: Vec<IrImport>,
    pub types: Vec<IrType>,
    pub tools: Vec<IrTool>,
    pub prompts: Vec<IrPrompt>,
    /// The file of each agent that came from an imported module, by
    /// agent name; an agent of the root file is not listed. A span is an
    /// offset into its agent's file, so this says which file a run
    /// error's span is in.
    pub agent_sources: std::collections::HashMap<String, std::path::PathBuf>,
    /// The module each agent of an imported module came from, by the
    /// agent's id, which no two agents share; an agent of the root file is
    /// not listed. A job names an imported agent by its module
    /// ([`IrFile::job_name`]), so two agents of one name in two files are
    /// two jobs' agents.
    pub agent_modules: std::collections::HashMap<DefId, std::path::PathBuf>,
    /// The file of each type, tool and prompt that came from an imported
    /// module, by name, so a refusal of one is shown in its own file. A
    /// name declared in more than one file maps to `None`: which file it
    /// means is not known, so no place is given, never a wrong one. A name
    /// not listed is declared in the root file only.
    pub declaration_sources: std::collections::HashMap<String, Option<std::path::PathBuf>>,
    /// The offset each line of the root file starts at, in order, so a
    /// span of a root agent can be given as a line where the source text
    /// is not at hand (a native binary's run-time error). Empty when the
    /// program was not compiled from source text.
    pub line_starts: Vec<u32>,
    /// The text of each file the program was compiled from, with the path
    /// a person is shown for it, so a failed call's place is shown from
    /// the text that was compiled ([`Self::place_of`]): by the interpreter,
    /// and by a built program, which has the lines written in when it is
    /// built. `None` when the program was not compiled from files.
    ///
    /// Never part of a program's identity: nothing serializes, hashes or
    /// compares an `IrFile`, so a comment edited in the source changes no
    /// cache key, job identity or trace fingerprint through this field.
    pub sources: Option<std::sync::Arc<ProgramSources>>,
    pub agents: Vec<IrAgent>,
    pub evals: Vec<IrEval>,
    pub tests: Vec<IrTest>,
    pub fixtures: Vec<IrFixture>,
    pub mocks: Vec<IrMock>,
    /// `server` blocks lowered to IR (Phase 35V2-P42-E0). Each route
    /// carries its method/path/types and the lowered handler body, so
    /// the HTTP-serve layer can register routes and dispatch to the
    /// handler agent.
    pub servers: Vec<IrServer>,
    /// `model` declarations' runtime-relevant fields (slice 46a).
    pub models: Vec<IrModel>,
    /// `connector` blocks lowered to IR (slice 52g-3). Each operation
    /// also lowers to an `IrTool` in `tools` (so it is callable and
    /// typed exactly like a tool); the connector entry here carries the
    /// declarative HTTP dispatch metadata (base URL, credentials,
    /// method/path/body, status→error map, reliability) the runtime
    /// needs to build a `ConnectorRequest` when one of those tools is
    /// called.
    pub connectors: Vec<IrConnector>,
    /// `action` declarations (B10): which agents are actions, and who
    /// may call each from outside the program. Each also lowers to an
    /// `IrAgent` in `agents` of the same name, so Corvid code calls it
    /// as any agent.
    pub actions: Vec<IrAction>,
    /// The program's `traces:` declaration (lineage L3, L5): whether its
    /// runs are recorded, where and for how long. `None` when the program
    /// declares none. `corvid serve` and a compiled binary both follow it.
    pub traces: Option<IrTraces>,
    /// Every `form_for` call of the program, in the order of their
    /// numbers: what each posts to, and the words on its button when the
    /// source writes them as text. A refused form is drawn again with the
    /// button of the form it says it is
    /// (docs/proposals/a-refused-form-keeps-its-buttons-words.md).
    pub forms: Vec<crate::IrForm>,
}

/// A `traces:` declaration as a run follows it.
#[derive(Debug, Clone, PartialEq)]
pub enum IrTraces {
    /// `traces: none`: nothing is recorded.
    Off,
    /// A `traces:` block: each run is recorded under `location`, and a
    /// trace older than `keep_seconds` is deleted.
    /// `export` names the variable holding the collector each finished
    /// run is sent to (lineage L4), when the block declares one.
    /// `export_auth` is the collector's credential, by secret name only
    /// (collector credentials CC-1).
    Record { location: corvid_ast::DatabaseLocation, keep_seconds: u64, export: Option<String>, export_auth: Option<IrConnectorAuth> },
}

/// An `action` (B10): the agent `name`, callable from outside the program
/// only by a caller its `policy` admits. An empty policy is `requires
/// anyone`, which the source spelled out.
#[derive(Debug, Clone, PartialEq)]
pub struct IrAction {
    pub name: String,
    pub agent: DefId,
    pub policy: IrRoutePolicy,
    /// Who decides an `approve` the action's body reaches.
    pub approval: Option<corvid_ast::ApprovalSpec>,
    /// The `assistants:` line, when an assistant is offered the action.
    pub assistants: Option<corvid_ast::AssistantExposure>,
    /// `runs at once: N` on the action (DC-2): at most N of its durable runs
    /// busy at once, within the server's count.
    pub runs_at_once: Option<u32>,
    pub span: Span,
}

/// A `connector` block lowered to IR (slice 52g-3). Its operations
/// are lowered into `IrFile::tools` as ordinary callable tools; the
/// dispatch metadata that turns a tool call into an HTTP request lives
/// here, keyed back to the tool by `IrOperation::tool_id`.
#[derive(Debug, Clone)]
pub struct IrConnector {
    pub name: String,
    /// Absolute `http(s)://` base URL. Operation paths are appended.
    /// `None` for a `hosts: allowed_hosts` connector, whose operations
    /// take the whole URL as a parameter.
    pub base_url: Option<String>,
    /// Credential material, always as `secret(...)` reference NAMES —
    /// never literal values (the parser rejects literals). Resolved to
    /// live secrets by the runtime at dispatch, never embedded in a
    /// trace.
    pub auth: Option<IrConnectorAuth>,
    /// Retry attempts (slice 52g-4 reliability). `None` = no retry.
    pub retry: Option<u64>,
    /// Token-bucket rate limit (slice 52g-4). `None` = unlimited.
    pub rate_limit: Option<IrRateLimit>,
    /// Circuit-breaker consecutive-failure threshold (slice 52g-4).
    pub circuit_breaker: Option<u64>,
    /// The connector's declared `timeout:` in seconds. Always present in
    /// a checked program (the checker requires it); `None` only in IR
    /// built from unchecked source, which the runtime refuses to send.
    pub timeout_secs: Option<u64>,
    /// The connector's declared `redirects:` policy. Present in every
    /// checked program, as `timeout_secs` is.
    pub redirects: Option<corvid_ast::RedirectPolicy>,
    /// The execution modes this connector is allowed to run in (slice
    /// 52g-3b). Never empty (the checker rejects an undeclared set).
    /// The deployment selects exactly one at start.
    pub modes: Vec<corvid_ast::ConnectorMode>,
    pub operations: Vec<IrOperation>,
    pub span: Span,
}

/// Connector credentials — every field is a `secret(...)` reference
/// NAME, resolved to a live value only at dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrConnectorAuth {
    Bearer { secret: String },
    Header { name: String, secret: String },
    Basic { username_secret: String, password_secret: String },
}

impl IrConnectorAuth {
    /// The names of the secrets this auth reads, in order, as the source's
    /// `ConnectorAuth::secret_names` gives them.
    pub fn secret_names(&self) -> Vec<&str> {
        match self {
            Self::Bearer { secret } | Self::Header { secret, .. } => vec![secret],
            Self::Basic { username_secret, password_secret } => vec![username_secret, password_secret],
        }
    }
}

/// A connector's token-bucket rate limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrRateLimit {
    pub limit: u64,
    pub window_secs: u64,
}

/// One connector `operation` lowered to dispatch metadata. The
/// operation is ALSO an `IrTool` (looked up by `tool_id`); this record
/// says how to turn a call to that tool into a `ConnectorRequest`.
#[derive(Debug, Clone)]
pub struct IrOperation {
    pub name: String,
    /// DefId of the `IrTool` this operation lowered to.
    pub tool_id: DefId,
    pub method: HttpMethod,
    /// Path template appended to the connector base URL. `{name}`
    /// placeholders bind from the operation's params by name.
    pub path: String,
    /// The request body: which param supplies it and how it encodes.
    /// `None` = no body (e.g. a GET).
    pub body: Option<IrOperationBody>,
    /// The record parameter whose fields become the query, if any.
    pub query: Option<String>,
    /// `header "Name": value` lines, in source order.
    pub headers: Vec<IrOperationHeader>,
    /// The `String` parameter holding the whole URL, on a `hosts:
    /// allowed_hosts` connector; `path` is empty then.
    pub url_param: Option<String>,
    /// `response: text` — the body is read as text, not JSON.
    pub response_text: bool,
    /// `streams:` — how a `Stream<T>` operation's events are framed.
    pub streams: Option<corvid_ast::StreamFormat>,
    /// `until "..."` — the event data that ends the stream cleanly.
    pub stream_until: Option<String>,
    /// `on failure -> Variant`: the error variant every failure becomes.
    pub on_failure: Option<String>,
    /// `auth: bearer(token)`: the `Secret` parameter this call sends as
    /// its bearer credential, in place of the connector's `auth:`.
    pub bearer_param: Option<String>,
    /// `on STATUS -> Variant` map: an HTTP status becomes a typed error
    /// variant instead of a transport failure (slice 52g-4).
    pub error_map: Vec<IrStatusErrorMapping>,
    /// This operation's timeout in seconds: its own `timeout:` when it
    /// declares one, otherwise the connector's.
    pub timeout_secs: Option<u64>,
    /// The `mock:` payload expression, lowered (slice 52g-3b). In
    /// `mock` mode the runtime evaluates this to produce the operation
    /// response. `None` when the connector's allowed modes exclude
    /// `mock` (the checker requires one whenever `mock` is allowed).
    pub mock: Option<IrExpr>,
    /// The exact temporal graph accepted by the checker.
    pub protocol: Option<corvid_ast::ProviderProtocolDecl>,
    pub span: Span,
}

/// One `header` line of an operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrOperationHeader {
    pub name: String,
    pub value: IrOperationHeaderValue,
}

/// Where an operation header's value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrOperationHeaderValue {
    /// The named `String` parameter.
    Param(String),
    /// The same text on every call.
    Literal(String),
}

/// Which param supplies an operation's request body, and its encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrOperationBody {
    pub param_name: String,
    pub encoding: corvid_ast::BodyEncoding,
}

/// `on STATUS -> Variant` — maps an HTTP status code to a typed error
/// variant name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrStatusErrorMapping {
    pub status: u16,
    pub variant: String,
}

/// A `server` block lowered to IR.
#[derive(Debug, Clone)]
pub struct IrServer {
    pub id: DefId,
    pub name: String,
    pub routes: Vec<IrRoute>,
    /// `runs kept:` in milliseconds (durable action runs DR-1).
    pub runs_kept_ms: Option<u64>,
    /// `retries answered for:` in milliseconds (RA-1).
    pub retries_answered_ms: Option<u64>,
    /// `runs at once:` (durable run concurrency DC-1), checked to 1..=256.
    pub runs_at_once: Option<u32>,
    /// `page language: "fr"`, checked as a `Locale` is: the language both
    /// servers write on a page that does not say its own.
    pub page_language: Option<String>,
    pub span: Span,
}

/// One `route METHOD "path" ... -> RESPONSE: BODY` entry.
#[derive(Debug, Clone)]
pub struct IrRoute {
    pub method: HttpMethod,
    pub path: String,
    pub path_params: Vec<IrRoutePathParam>,
    /// Resolved type of the `query` binding, when the route declares one.
    pub query_ty: Option<Type>,
    /// Resolved type of the `body` binding, when the route declares one.
    pub body_ty: Option<Type>,
    pub form_encoded: bool,
    pub response_kind: RouteResponseKind,
    pub response_ty: Type,
    /// Names of the effects the route's handler declares (`uses ...`).
    pub effect_names: Vec<String>,
    /// The lowered handler body. The `path`/`query`/`body` bindings the
    /// resolver introduced are referenced by `IrExprKind::Local` inside
    /// this block.
    pub body: IrBlock,
    /// Name of the synthetic per-route handler agent (slice 52a) that
    /// `lower_file` appends to `ir.agents`. Its params reuse the
    /// route's `path`/`query`/`body`/`actor` `LocalId`s, so `corvid
    /// serve` executes any route body by invoking this agent by name
    /// through the ordinary agent machinery.
    pub handler_agent: String,
    /// The explicit source-declared boundary policy for a direct
    /// `Upload<Format>` body. The checker guarantees this is present
    /// and carries a maximum size whenever `upload_format` is present.
    pub upload_policy: Option<corvid_ast::UploadSpec>,
    /// Complete source-declared queue/reviewer policy for approval
    /// boundaries reachable from this route.
    pub approval_policy: Option<corvid_ast::ApprovalSpec>,
    /// The `Upload<Format>` format tag (`Csv`, `Pdf`, `Image`, …) when
    /// the route body is an upload (slice 52c-2). `corvid serve` uses
    /// it to enforce the accepted MIME set on the multipart part. The
    /// resolved inner `Type` loses the tag (the format name is not a
    /// declared type), so it is carried here from the AST.
    pub upload_format: Option<String>,
    /// The route's `requires` authorization policy (slice 52f), lowered
    /// from the AST so `corvid serve` can enforce it before the handler
    /// runs. `None` = a public route.
    pub policy: Option<IrRoutePolicy>,
    /// The route's `verified <scheme>(...)` clause (verified webhooks,
    /// B16): `corvid serve` checks the provider's signature over the raw
    /// body before decoding it or running the handler.
    pub verified: Option<IrWebhookVerification>,
    pub span: Span,
}

/// A verified route's clause, as the server needs it. The checker has
/// already refused an unknown scheme or an unusable window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrWebhookVerification {
    /// The signing scheme (`stripe`).
    pub scheme: String,
    /// The name the signing secret is read by at startup.
    pub secret: String,
    /// How old a signed request may be, in seconds; `None` for a scheme
    /// that signs no time, whose source wrote `replays: accepted`.
    pub window_secs: Option<u64>,
}

/// A route's `requires authenticated|role|permission` clause, lowered
/// into the IR (slice 52f). All listed roles AND all listed permissions
/// must be satisfied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrRoutePolicy {
    pub authenticated: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

impl IrRoutePolicy {
    /// The policy a `requires` clause declares; routes and actions both
    /// lower through this.
    pub fn from_ast(policy: &corvid_ast::RoutePolicy) -> Self {
        Self {
            authenticated: policy.authenticated,
            roles: policy.roles.clone(),
            permissions: policy.permissions.clone(),
        }
    }

    /// Whether the route requires authentication at all — an explicit
    /// `authenticated`, or any role/permission requirement (which implies
    /// it).
    pub fn requires_auth(&self) -> bool {
        self.authenticated || !self.roles.is_empty() || !self.permissions.is_empty()
    }
}

/// A typed `{name}` path parameter on a route.
#[derive(Debug, Clone)]
pub struct IrRoutePathParam {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

/// `import python "..." as alias`.
#[derive(Debug, Clone)]
pub struct IrImport {
    pub id: DefId,
    pub source: IrImportSource,
    pub module: String,
    pub content_hash: Option<IrImportContentHash>,
    pub alias: Option<String>,
    pub span: Span,
    /// For a model import (B51), the model file the driver opened when it
    /// checked the program, which the interpreter runs. `None` until the
    /// driver fills it in, and for every other import.
    pub model: Option<corvid_models::LoadedModel>,
    /// The imported module that declares this import, by its path; `None`
    /// for the program's own file. A model import is found by its alias
    /// and this module, so two modules may each import a model as
    /// `scorer`. Never written to a trace, which names the alias alone.
    pub declared_in: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone)]
pub struct IrImportContentHash {
    pub algorithm: String,
    pub hex: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrImportSource {
    Python,
    Corvid,
    RemoteCorvid,
    PackageCorvid,
    /// A local model file (B51).
    Model,
}

/// A user-declared struct.
#[derive(Debug, Clone)]
pub struct IrType {
    pub id: DefId,
    pub name: String,
    pub fields: Vec<IrField>,
    /// Sum-type variants (slice 45h); empty for record types. The
    /// declared field names/types are 45i pattern + exhaustiveness
    /// metadata; runtime payloads are positional.
    pub variants: Vec<IrEnumVariant>,
    pub span: Span,
}

/// One lowered sum-type variant (slice 45h).
#[derive(Debug, Clone)]
pub struct IrEnumVariant {
    pub name: String,
    pub fields: Vec<IrField>,
    /// The status a returned error of this case is answered with, from
    /// `@status(code)`; `None` when the case names none. The checker has
    /// refused any status a case may not name.
    pub status: Option<u16>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct IrField {
    pub name: String,
    pub ty: Type,
    /// Value refinement (slice 50j) — enforced at typed decode; the
    /// violation message feeds the structured-output repair loop.
    pub refinement: Option<corvid_ast::Refinement>,
    /// The field's key in the public JSON form when it differs from its
    /// name (`@json(key:)` or the type's `@json(case:)`, B01), computed
    /// once at lowering by `corvid_ast::json_key`. Read it through
    /// [`IrField::key`].
    pub json_key: Option<String>,
    /// Words shown to a person for this field. Never used as a key.
    pub label: Option<String>,
    pub span: Span,
}

impl IrField {
    /// The key this field has in the public JSON form: what HTTP bodies,
    /// `to_json`, `from_json`, prompt schemas and replies, OpenAPI and
    /// the generated clients all use. Code uses [`IrField::name`].
    pub fn key(&self) -> &str {
        self.json_key.as_deref().unwrap_or(&self.name)
    }

    /// What a page calls this field: its `shown as`, or else the label a
    /// form draws from its name (`seats` is "Seats"). A refusal's entry
    /// says it as `label`.
    pub fn shown_label(&self) -> String {
        self.label.clone().unwrap_or_else(|| crate::readable_label::readable_label(&self.name))
    }
}

/// The Python function a typed host call runs.
#[derive(Debug, Clone)]
pub struct IrPythonCall {
    /// The module as the source writes it, which is how traces name it.
    pub module: String,
    pub member: String,
    /// The module whose import it is, as on [`IrImport::declared_in`].
    pub declared_in: Option<std::path::PathBuf>,
    /// The project's own file, for a module written as a path. The driver
    /// fills it after lowering; `None` is an installed module.
    pub file: Option<std::path::PathBuf>,
}

/// A tool declaration (no body — externally implemented).
#[derive(Debug, Clone)]
pub struct IrTool {
    /// The Python function implementing this typed host call.
    pub python: Option<IrPythonCall>,
    pub python_approval_required: bool,
    /// Circuit breaker threshold (slice 50k).
    pub breaker: Option<u64>,
    pub id: DefId,
    pub name: String,
    pub params: Vec<IrParam>,
    pub return_ty: Type,
    pub effect: Effect,
    pub effect_names: Vec<String>,
    /// If any declared effect has `trust: autonomous_if_confident(T)`,
    /// this carries the confidence threshold. At runtime, the
    /// interpreter checks composed input confidence and activates the
    /// approval gate if confidence is below this threshold.
    pub confidence_gate: Option<f64>,
    /// Provenance Propagation (slice 7b): true when any of this
    /// tool's declared effects carries `data: grounded` (or is the
    /// built-in `retrieval` effect). Mirrors the typechecker's
    /// Design X return-type wrapping: if this is set, the runtime
    /// MUST wrap the tool's result in `Value::Grounded` so the
    /// value-level invariant matches the type-level invariant. The
    /// IR computes this once at lower time from the effect registry
    /// so the interpreter doesn't need to consult the registry.
    pub produces_grounded: bool,
    /// The tool's composed worst-case cost (the `cost` dimension of its
    /// effect row), pre-computed at lower time from the effect registry
    /// (slice 52d-1). Used by effect-aware `parallel` scheduling to
    /// compute a block's combined cost without consulting the registry
    /// at runtime. Mirrors `produces_grounded`. Exact, as written
    /// (exact money XM-1).
    pub effect_cost: corvid_decimal::Decimal,
    /// True unless the tool's composed effect row is `reversible:
    /// false` (slice 52d-1). Composed via `LeastReversible` — one
    /// irreversible effect makes the tool irreversible. The
    /// cancellation×reversibility rule (52d-2) reads this at the
    /// tool-execution site: an arm that has called an irreversible tool
    /// is past a non-reversible boundary and must not be cancelled.
    pub effect_reversible: bool,
    pub span: Span,
}

/// One arm of a `parallel:` block (slice 46e).
#[derive(Debug, Clone)]
pub struct IrParallelArm {
    pub name: String,
    pub local_id: LocalId,
    pub call: IrExpr,
    pub span: Span,
}

/// One role block of a multi-message prompt (slice 46b).
#[derive(Debug, Clone, PartialEq)]
pub struct IrPromptMessage {
    pub role: String,
    pub template: String,
}

/// A `model` declaration's runtime-relevant fields (slice 46a).
/// Until 46a, model decls were a static checker-side catalog with
/// no lowering; sampling made them load-bearing at dispatch: the
/// VM resolves `prompt override > model field > adapter default`.
#[derive(Debug, Clone, PartialEq)]
pub struct IrModel {
    pub name: String,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub max_tokens: Option<u64>,
    /// Declared context window (slice 46c). Drives deterministic
    /// oldest-first history truncation at dispatch.
    pub context_window: Option<u64>,
    /// The provider that serves the model and the provider's id for it,
    /// `provider: openai` and `name: "gpt-4o-mini"` (embeddings E1). A
    /// call to the model goes to that provider with that id.
    pub provider: Option<String>,
    pub provider_model: Option<String>,
    /// `embeds: N`: the model is an embedding model, its vectors this long.
    pub embeds: Option<u32>,
    /// `transcribes: true` (AI breadth B1): the model turns audio into a
    /// transcript, through its provider.
    pub transcribes: bool,
    /// `speaks: mp3` and `voice: "alloy"` (AI breadth B2): the model turns
    /// text into speech in that format and voice, through its provider.
    pub speaks: Option<String>,
    pub voice: Option<String>,
    /// `draws: png` and `size: "1024x1024"` (AI breadth B3): the model draws
    /// images in that format and size, through its provider.
    pub draws: Option<String>,
    pub size: Option<String>,
    /// `quality: low`: the provider's quality setting, which sets what a
    /// drawing costs, so it is declared, never the provider's default.
    pub quality: Option<String>,
    /// The model's price, from `input_cost_per_million` and
    /// `output_cost_per_million` (model prices MP-1). The checker holds the
    /// two to both or neither.
    /// What the model declares for capability routing (declared model
    /// routing DM-1): its capability, output format, privacy tier,
    /// jurisdiction and latency tier, as written.
    pub routing: IrModelRouting,
    pub price: Option<IrModelPrice>,
    pub span: Span,
}

/// A model's routing fields, as its declaration writes them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IrModelRouting {
    pub capability: Option<String>,
    pub output_format: Option<String>,
    pub privacy_tier: Option<String>,
    pub jurisdiction: Option<String>,
    pub latency_tier: Option<String>,
}

/// What a million tokens cost on a model, in dollars, as providers publish
/// it: exact amounts, as the source writes them (exact money XM-1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IrModelPrice {
    pub input_per_million: corvid_decimal::Decimal,
    pub output_per_million: corvid_decimal::Decimal,
    /// A million prompt tokens read from the provider's cache (AI breadth B6c).
    pub cache_read_per_million: Option<corvid_decimal::Decimal>,
    /// A million prompt tokens written to the provider's cache.
    pub cache_write_per_million: Option<corvid_decimal::Decimal>,
    /// A million prompt and completion tokens through the provider's batch
    /// API (batch requests BR-3), declared together or not at all.
    pub batch_per_million: Option<(corvid_decimal::Decimal, corvid_decimal::Decimal)>,
}

#[derive(Debug, Clone)]
pub struct IrPrompt {
    pub id: DefId,
    pub name: String,
    /// The module that declares it, `None` for the program's own file, as
    /// on [`IrImport::declared_in`]: a prompt routed to a module's model is
    /// checked against that module's models.
    pub declared_in: Option<std::path::PathBuf>,
    pub params: Vec<IrParam>,
    pub return_ty: Type,
    pub template: String,
    /// Multi-message role blocks (slice 46b). Empty = the classic
    /// single-template form.
    pub messages: Vec<IrPromptMessage>,
    /// Conversation history (slice 46c): index of the parameter
    /// typed `List<AiMessage>`. Its messages splice after the
    /// declaration's system blocks and before the current turn.
    pub history_param: Option<usize>,
    pub effect_names: Vec<String>,
    /// The prompt's composed worst-case cost, exact (exact money XM-1).
    pub effect_cost: corvid_decimal::Decimal,
    pub effect_confidence: f64,
    /// Provenance Propagation (slice 7b): true when any of this
    /// prompt's declared effects carries `data: grounded`. The
    /// runtime wraps the prompt's result in `Value::Grounded` when
    /// set, matching the typechecker's Design X return-type
    /// wrapping. Computed once at lower time from the effect
    /// registry.
    pub produces_grounded: bool,
    /// Index of the parameter whose content must appear in the LLM response.
    /// Set when the prompt declares `cites <param> strictly`.
    pub cites_strictly_param: Option<usize>,
    /// Stream-only prompt modifiers preserved for the interpreter tier.
    pub min_confidence: Option<f64>,
    pub max_tokens: Option<u64>,
    /// Per-prompt sampling overrides (slice 46a): beat the model
    /// declaration's fields; `None` falls through.
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    /// Structured-output auto-repair attempts (slice 46h).
    pub repair_attempts: Option<u64>,
    /// `with provider_cache` (AI breadth B6b): the provider may cache the
    /// prompt's fixed text.
    pub provider_cache: bool,
    /// `with batch` (batch requests BR-3): sent to the provider's batch
    /// API from a durable job, which waits for the answer.
    pub batch: bool,
    /// Judged output guard (slice 50l): (criteria, min score).
    pub judged_guard: Option<(String, f64)>,
    pub backpressure: Option<BackpressurePolicy>,
    pub escalate_to: Option<String>,
    /// Runtime calibration flag. When true, prompt calls record
    /// confidence-vs-accuracy observations if the adapter supplies
    /// correctness metadata.
    pub calibrated: bool,
    /// Runtime prompt-response cache opt-in. Cache identity includes
    /// selected model, rendered prompt, JSON arguments, and output schema.
    pub cacheable: bool,
    /// Phase 20h: minimum model capability this prompt requires
    /// (`basic` | `standard` | `expert` | custom). The runtime
    /// uses this to pick the cheapest declared model whose own
    /// `capability` field satisfies the requirement. `None` means
    /// the prompt uses the default-capability model (first in the
    /// catalog, or the `default_model`-backed pipeline that shipped
    /// before the model substrate existed).
    pub capability_required: Option<String>,
    /// Required model output format (`strict_json`,
    /// `markdown_strict`, etc.). Runtime selection uses this as a
    /// hard eligibility filter.
    pub output_format_required: Option<String>,
    /// Phase 20h slice C: pattern-dispatched per-call model
    /// selection. Empty `arms` means the prompt uses the standard
    /// capability-based dispatch (slice B). Non-empty means the
    /// runtime evaluates each arm's guard in order and dispatches
    /// to the first match's model.
    pub route: Vec<IrRouteArm>,
    /// Phase 20h slice E: progressive refinement chain. Empty
    /// means the prompt doesn't use progressive dispatch. Non-empty
    /// means the runtime runs stages in order; each non-final
    /// stage's `threshold` is the minimum output confidence at
    /// which to accept the stage's result. If a stage's output is
    /// below its threshold, the runtime escalates to the next
    /// stage. The final stage has `threshold = None` and always
    /// runs as the terminal fallback.
    pub progressive: Vec<IrProgressiveStage>,
    /// Phase 20h slice I: A/B rollout. `None` means no rollout
    /// is configured. `Some(spec)` routes a fraction of calls to
    /// `spec.variant_def_id` and the rest to `spec.baseline_def_id`.
    /// Runtime chooses per-call (deterministic or random — that's
    /// Dev B's C-rt cohort decision).
    pub rollout: Option<IrRolloutSpec>,
    /// Phase 20h slice F: concurrent voting across multiple models.
    /// `None` means no ensemble. `Some(spec)` means the runtime
    /// dispatches to every model in `spec.models` concurrently and
    /// applies `spec.vote` to pick the winner.
    pub ensemble: Option<IrEnsembleSpec>,
    /// Phase 20h slice G: three-stage propose / challenge /
    /// adjudicate pipeline. Runtime dispatches sequentially —
    /// adjudicator's output is the prompt's result. Prior stages'
    /// outputs are available as reserved template variables.
    pub adversarial: Option<IrAdversarialSpec>,
    pub span: Span,
}

/// One arm of a prompt's `route:` clause at IR level.
#[derive(Debug, Clone)]
pub struct IrRouteArm {
    pub pattern: IrRoutePattern,
    /// DefId of the target `model` declaration.
    pub model_def_id: DefId,
    pub model_name: String,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum IrRoutePattern {
    Wildcard,
    Guard(IrExpr),
}

/// One stage of a prompt's `progressive:` chain at IR level.
/// `threshold = None` marks the terminal fallback (always runs).
#[derive(Debug, Clone)]
pub struct IrProgressiveStage {
    pub model_def_id: DefId,
    pub model_name: String,
    pub threshold: Option<f64>,
    pub span: Span,
}

/// Lowered A/B rollout spec.
#[derive(Debug, Clone)]
pub struct IrRolloutSpec {
    /// Percentage of calls routed to the variant (0.0 – 100.0).
    pub variant_percent: f64,
    pub variant_def_id: DefId,
    pub variant_name: String,
    pub baseline_def_id: DefId,
    pub baseline_name: String,
    pub span: Span,
}

/// Lowered ensemble voting spec.
#[derive(Debug, Clone)]
pub struct IrEnsembleSpec {
    /// Models to dispatch to concurrently. Runtime fires them via
    /// `tokio::join!` and applies the vote strategy to the results.
    pub models: Vec<IrEnsembleMember>,
    pub vote: IrVoteStrategy,
    pub weighting: Option<IrEnsembleWeighting>,
    pub disagreement_escalation: Option<IrEnsembleMember>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct IrEnsembleMember {
    pub def_id: DefId,
    pub name: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrVoteStrategy {
    Majority,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrEnsembleWeighting {
    AccuracyHistory,
}

/// Lowered adversarial pipeline. Runtime runs proposer →
/// challenger → adjudicator; the adjudicator's output is returned.
#[derive(Debug, Clone)]
pub struct IrAdversarialSpec {
    pub proposer_def_id: DefId,
    pub proposer_name: String,
    pub challenger_def_id: DefId,
    pub challenger_name: String,
    pub adjudicator_def_id: DefId,
    pub adjudicator_name: String,
    pub span: Span,
}

/// An agent declaration with a typed body.
#[derive(Debug, Clone)]
pub struct IrAgent {
    pub id: DefId,
    pub name: String,
    pub extern_abi: Option<IrExternAbi>,
    pub params: Vec<IrParam>,
    pub return_ty: Type,
    /// `@budget($...)`, exact as written (exact money XM-1).
    pub cost_budget: Option<corvid_decimal::Decimal>,
    pub wrapping_arithmetic: bool,
    /// True when the source carries `@replayable` or `@deterministic`
    /// (`@deterministic` implies `@replayable`). Lowered from
    /// `AgentAttribute::is_replayable(&attributes)`. Consumed by the
    /// durable-job executor (slice `35V2-P38-C-2`) to gate per-job
    /// trace emission, and by future replay-mode wiring (slice
    /// `35V2-P38-C-3` onward) to decide whether a job is safely
    /// replayable.
    pub is_replayable: bool,
    /// True when this entry lowered from a `fn` pure-function
    /// declaration (slice 45r): the checker proved the body
    /// effect-free, so every tier may treat calls as direct,
    /// trace-free invocations. `fn`s share the agent IR so no
    /// execution tier needs new machinery.
    #[allow(dead_code)]
    pub pure_fn: bool,
    /// `@retry(max_attempts: N, ...)` (slice 45q) — the agent-side
    /// default retry policy for durable jobs executing this agent.
    /// Enqueue-time values take precedence.
    pub retry_max_attempts: Option<u64>,
    /// Backoff from `@retry(..., backoff: ...)`: (exponential?, ms).
    pub retry_backoff_ms: Option<(bool, u64)>,
    /// `@idempotency(key: param)` (slice 45q) — the parameter whose
    /// value derives the durable job's idempotency key.
    pub idempotency_key_param: Option<String>,
    pub body: IrBlock,
    pub span: Span,
    /// The hash of the declaration's whole source text, which names it in
    /// a durable job's journal on both engines when it is given to a
    /// prompt ([`crate::source_hash`]). `None` when lowering was not given
    /// the source, or for an agent the compiler made.
    pub source_hash: Option<String>,
    /// Per-parameter ownership at the callee ABI.
    /// `None` = ownership analysis hasn't run on this agent (every
    /// parameter is treated as Owned, matching pre-17b semantics).
    /// `Some(v)` with `v.len() == params.len()` — each entry matches
    /// the parameter at the same index.
    ///
    /// Populated by `corvid-codegen-cl`'s ownership pass after IR
    /// lowering and before Cranelift codegen. The interpreter tier
    /// (`corvid-vm`) ignores this field — refcount there is via `Arc`
    /// and has no ABI distinction.
    pub borrow_sig: Option<Vec<ParamBorrow>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrExternAbi {
    C,
}

/// An eval declaration lowered into IR.
#[derive(Debug, Clone)]
pub struct IrEval {
    pub id: DefId,
    pub name: String,
    /// What the eval answers at an `approve`, when its source says.
    pub approvals: Option<corvid_ast::CheckApprovals>,
    pub body: IrBlock,
    pub assertions: Vec<IrEvalAssert>,
    pub span: Span,
}

/// A test declaration lowered into IR. The runner lands in Phase 26 after the
/// compiler can already preserve test bodies and assertion metadata.
#[derive(Debug, Clone)]
pub struct IrTest {
    pub id: DefId,
    pub name: String,
    pub trace_fixture: Option<String>,
    /// What the test answers at an `approve`, when its source says.
    pub approvals: Option<corvid_ast::CheckApprovals>,
    /// Who calls the actions the test calls directly, when its source
    /// says (its `caller:` line).
    pub caller: Option<IrTestCaller>,
    pub body: IrBlock,
    pub assertions: Vec<IrEvalAssert>,
    pub span: Span,
}

/// A test's `caller:` line, with all a run needs to decide each of the
/// test's direct calls to an action as a server decides a request
/// (docs/proposals/a-test-calls-as-a-person.md).
#[derive(Debug, Clone)]
pub struct IrTestCaller {
    pub who: IrTestCallerWho,
    /// Each role the program's `identity` block declares and the
    /// permissions it grants: the map a server reads a person's
    /// permissions by.
    pub role_permissions: std::collections::BTreeMap<String, Vec<String>>,
    /// The calls, by span, the test makes to an action directly, written
    /// without their `Caller` arguments. Each is decided before the action
    /// runs, and each `Caller` parameter is filled in when it is admitted.
    /// Calls inside the actions keep the rules every call has.
    pub calls: std::collections::HashSet<Span>,
}

/// Who a test's `caller:` line says is calling.
#[derive(Debug, Clone)]
pub enum IrTestCallerWho {
    SignedOut,
    Person {
        id: String,
        display_name: String,
        /// Held directly, beside what the roles grant.
        permissions: Vec<String>,
        roles: Vec<String>,
        tenant: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct IrFixture {
    pub id: DefId,
    pub name: String,
    pub params: Vec<IrParam>,
    pub return_ty: Type,
    pub body: IrBlock,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct IrMock {
    pub target_id: DefId,
    pub target_name: String,
    pub params: Vec<IrParam>,
    pub return_ty: Type,
    pub body: IrBlock,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum IrEvalAssert {
    Value {
        expr: IrExpr,
        confidence: Option<f64>,
        runs: Option<u64>,
        span: Span,
    },
    Snapshot {
        expr: IrExpr,
        span: Span,
    },
    Called {
        def_id: DefId,
        name: String,
        span: Span,
    },
    Approved {
        label: String,
        span: Span,
    },
    /// `assert <call> stops at <label>`.
    StopsAt {
        call: IrExpr,
        label: String,
        span: Span,
    },
    /// `assert refused <call> because <reason>`.
    Refused {
        call: IrExpr,
        because: corvid_ast::RefusalReason,
        span: Span,
    },
    Cost {
        op: BinaryOp,
        /// Exact (exact money XM-3b).
        bound: corvid_decimal::Decimal,
        span: Span,
    },
    Similar {
        expr: IrExpr,
        expected: IrExpr,
        min: f64,
        span: Span,
    },
    Judged {
        expr: IrExpr,
        criteria: String,
        min: f64,
        span: Span,
    },
    Ordering {
        before_id: DefId,
        before_name: String,
        after_id: DefId,
        after_name: String,
        span: Span,
    },
}

impl IrEvalAssert {
    /// Where the assertion is written.
    pub fn span(&self) -> Span {
        match self {
            IrEvalAssert::Value { span, .. }
            | IrEvalAssert::Snapshot { span, .. }
            | IrEvalAssert::Called { span, .. }
            | IrEvalAssert::Approved { span, .. }
            | IrEvalAssert::StopsAt { span, .. }
            | IrEvalAssert::Refused { span, .. }
            | IrEvalAssert::Cost { span, .. }
            | IrEvalAssert::Similar { span, .. }
            | IrEvalAssert::Judged { span, .. }
            | IrEvalAssert::Ordering { span, .. } => *span,
        }
    }
}

/// Callee-side ABI for a refcounted parameter. Non-refcounted params
/// (Int, Float, Bool) have no RC ABI decision — this enum describes
/// them as `Owned` trivially (no retain/release either way).
///
/// Defined in corvid-ir rather than corvid-codegen-cl so the
/// interpreter crate can see it (and explicitly ignore it) without a
/// cross-crate cycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamBorrow {
    /// Caller transfers a +1 on the argument; callee is responsible
    /// for eventual drop. Matches pre-17b behavior for all parameters.
    Owned,
    /// Caller does not transfer a +1; callee must NOT drop and must
    /// emit `Dup` locally before storing the value into a long-lived
    /// location or returning it. Saves one retain at the caller + one
    /// release at the callee when the body is read-only on the param.
    Borrowed,
}

#[derive(Debug, Clone)]
pub struct IrParam {
    pub name: String,
    pub local_id: LocalId,
    pub ty: Type,
    /// The parameter's `where` refinement, checked when a call starts.
    pub refinement: Option<corvid_ast::Refinement>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct IrBlock {
    pub stmts: Vec<IrStmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum IrStmt {
    /// `x = expr` — binds `local_id` to the value of `value`.
    Let {
        local_id: LocalId,
        name: String,
        ty: Type,
        value: IrExpr,
        span: Span,
    },

    /// `return expr?`, or `return status 422 <page>` from a route that
    /// answers `html`: `status` is the refusal the page is sent with, and
    /// travels with the returned value to whichever server answers it.
    Return {
        value: Option<IrExpr>,
        status: Option<u16>,
        span: Span,
    },

    /// `yield expr`
    Yield {
        value: IrExpr,
        span: Span,
    },

    /// `if cond: then else else_`
    If {
        cond: IrExpr,
        then_block: IrBlock,
        else_block: Option<IrBlock>,
        span: Span,
    },

    /// `for var in iter: body`
    For {
        var_local: LocalId,
        var_name: String,
        iter: IrExpr,
        body: IrBlock,
        /// The list `iter` names is a copy made for this loop alone, so
        /// the loop walks it as it is and takes no snapshot of its own.
        /// Set only on a loop the compiler writes for a list method
        /// (`list_transform_loop`), which writes its answers into that
        /// copy; every `for` a program writes has it `false`, and walks a
        /// snapshot.
        walks_its_own_copy: bool,
        span: Span,
    },

    /// `parallel:` block (slice 46e): named arms run concurrently;
    /// arm trace buffers flush in ARM ORDER at the join; the error
    /// rule is arm-ordered. Interpreter-only in v1.
    Parallel {
        arms: Vec<IrParallelArm>,
        span: Span,
    },

    /// Destructuring binding: `Decision { refund, .. } = value`. The
    /// pattern is irrefutable (the checker holds it to names, `_`,
    /// `name @ pattern` and record patterns of those), so each name it
    /// binds is a path of field reads from the value. Both engines bind
    /// the names from `bindings`, which carry the checker's types, so
    /// the interpreter and native code read one statement the same way.
    Destructure {
        value: IrExpr,
        bindings: Vec<IrDestructureBinding>,
        span: Span,
    },

    /// `while cond: body` (slice 45k). The condition re-evaluates
    /// before every iteration.
    While {
        cond: IrExpr,
        body: IrBlock,
        span: Span,
    },

    /// `atomic:` (B09 P7a): the body's table writes commit together,
    /// or are all undone when the body is left through an error.
    /// `database` is the one database the body's tables live in, or
    /// `None` when the body touches no table.
    Atomic {
        database: Option<IrDatabase>,
        body: IrBlock,
        span: Span,
    },

    /// `approve Label(args)` — authorizes matching dangerous tool calls.
    Approve {
        label: String,
        args: Vec<IrExpr>,
        /// `by "finance"`: the role that decides this step on a server,
        /// in place of the entry point's `@approval` role.
        by: Option<String>,
        span: Span,
    },

    /// Expression evaluated for side effects.
    Expr {
        expr: IrExpr,
        span: Span,
    },

    /// Place assignment (slice 45b): `x.field = v`, `xs[i] = v`, and
    /// compound `target op= value`. `local_id` is the ROOT local the
    /// path starts from; an empty `path` means the statement rebinds
    /// or compound-updates the local itself (`x += 1`). The compound
    /// operator lives here (not desugared) so index expressions in
    /// the path evaluate exactly once.
    Assign {
        local_id: LocalId,
        root_ty: Type,
        name: String,
        path: Vec<IrPathSeg>,
        op: Option<BinaryOp>,
        value: IrExpr,
        span: Span,
    },

    /// `break`, `continue`, `pass` — dedicated IR variants.
    Break {
        span: Span,
    },
    Continue {
        span: Span,
    },
    Pass {
        span: Span,
    },

    /// Increment a refcounted local's refcount.
    /// Inserted by the ownership analysis pass at non-final uses of a
    /// binding. Codegen lowers this as a single `corvid_retain` call.
    /// The interpreter ignores it (Arc handles refcount implicitly).
    ///
    /// `Dup` on a non-refcounted local is a no-op — the analysis pass
    /// emits it only for refcounted types, but the codegen double-
    /// checks via the local's declared type before emitting.
    Dup {
        local_id: LocalId,
        span: Span,
    },

    /// Release a refcounted local's refcount.
    /// Inserted at final use (unless the use is a consume/move) or at
    /// scope exit for any still-owned bindings. Codegen lowers this as
    /// a single `corvid_release` call. The interpreter ignores it.
    Drop {
        local_id: LocalId,
        span: Span,
    },
}

impl IrStmt {
    /// Where the statement is written.
    pub fn span(&self) -> Span {
        match self {
            IrStmt::Let { span, .. }
            | IrStmt::Return { span, .. }
            | IrStmt::Yield { span, .. }
            | IrStmt::If { span, .. }
            | IrStmt::For { span, .. }
            | IrStmt::Parallel { span, .. }
            | IrStmt::Destructure { span, .. }
            | IrStmt::While { span, .. }
            | IrStmt::Atomic { span, .. }
            | IrStmt::Approve { span, .. }
            | IrStmt::Expr { span, .. }
            | IrStmt::Assign { span, .. }
            | IrStmt::Break { span, .. }
            | IrStmt::Continue { span, .. }
            | IrStmt::Pass { span, .. }
            | IrStmt::Dup { span, .. }
            | IrStmt::Drop { span, .. } => *span,
        }
    }
}

/// One lambda parameter (slice 45j): the resolver-assigned local
/// slot the argument binds to when the closure is applied.
#[derive(Debug, Clone)]
pub struct IrLambdaParam {
    pub local_id: LocalId,
    pub name: String,
}

/// One arm of a lowered `match` (slice 45i).
#[derive(Debug, Clone)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub guard: Option<IrExpr>,
    pub body: IrExpr,
    pub span: Span,
}

/// A name a destructuring statement binds: the local, its type as the
/// checker gave it, and the field reads that take it out of the value,
/// each with the type the checker gave that read (a field of a grounded
/// record is read grounded). An empty path binds the whole value.
#[derive(Debug, Clone)]
pub struct IrDestructureBinding {
    pub local_id: LocalId,
    pub name: String,
    pub ty: Type,
    pub path: Vec<IrFieldRead>,
}

/// One field read on a destructured name's path, and its type.
#[derive(Debug, Clone)]
pub struct IrFieldRead {
    pub field: String,
    pub ty: Type,
}

/// A lowered `match` pattern (slice 45i). Bindings carry resolved
/// `LocalId`s; variant patterns carry the owning type's lowered
/// `DefId` + variant index; builtin patterns cover Option/Result.
#[derive(Debug, Clone)]
pub enum IrPattern {
    Wildcard,
    Literal(IrLiteral),
    Bind {
        local_id: LocalId,
        name: String,
    },
    At {
        local_id: LocalId,
        name: String,
        inner: Box<IrPattern>,
    },
    Variant {
        owner: DefId,
        variant_index: u32,
        variant_name: String,
        args: Vec<IrPattern>,
    },
    Some_(Box<IrPattern>),
    None_,
    Ok_(Box<IrPattern>),
    Err_(Box<IrPattern>),
    Record {
        /// (field name, subpattern). Shorthand fields lower to a
        /// `Bind` subpattern.
        fields: Vec<(String, IrPattern)>,
    },
}

impl IrPattern {
    /// Every local this pattern binds, nested patterns included.
    pub fn bound_locals(&self, out: &mut Vec<LocalId>) {
        match self {
            IrPattern::Wildcard | IrPattern::Literal(_) | IrPattern::None_ => {}
            IrPattern::Bind { local_id, .. } => out.push(*local_id),
            IrPattern::At { local_id, inner, .. } => {
                out.push(*local_id);
                inner.bound_locals(out);
            }
            IrPattern::Variant { args, .. } => args.iter().for_each(|arg| arg.bound_locals(out)),
            IrPattern::Some_(inner) | IrPattern::Ok_(inner) | IrPattern::Err_(inner) => inner.bound_locals(out),
            IrPattern::Record { fields } => fields.iter().for_each(|(_, field)| field.bound_locals(out)),
        }
    }

    /// Whether this pattern binds `local_id`.
    pub fn binds(&self, local_id: LocalId) -> bool {
        let mut bound = Vec::new();
        self.bound_locals(&mut bound);
        bound.contains(&local_id)
    }
}

/// One segment of a place-assignment path (slice 45b).
#[derive(Debug, Clone)]
pub enum IrPathSeg {
    /// `.field` on a struct value.
    Field(String),
    /// `[index]` on a list value; the index expression is lowered IR.
    Index(IrExpr),
}

/// The parts of native outage unwinding (recoverable failures TE-3).
/// See `docs/proposals/native-recoverable-failures.md`.
#[derive(Debug, Clone)]
pub enum IrOutage {
    /// A call that can fail, whose caller tests the pending slot right
    /// after it. Means exactly `inner`.
    Checked(Box<IrExpr>),
    /// `Bool`: an outage is unwinding.
    Pending,
    /// `Bool`, always `true`: a `try` took the outage, which is forgotten.
    /// `by_fallback` when its `else` answers in the outage's place, so a
    /// question nobody recorded an answer for says a fallback answered it,
    /// as on the interpreter; not before a retry or when an `Err` stands.
    Clear { by_fallback: bool },
    /// The value an unwinding function returns, or a `try` starts from:
    /// zero bits of the expression's type, which nothing reads.
    Unwind,
    /// `Nothing`: start a `try ... timeout` attempt that must finish
    /// within this many milliseconds (TE-3e).
    DeadlineBegin(u64),
    /// `Nothing`: end the innermost attempt's deadline.
    DeadlineEnd,
    /// `Int`: how many deadlines are active, read when a `try` starts.
    DeadlineDepth,
    /// `Bool`: an outage is unwinding that the `try` which read this
    /// depth at its start may catch: any outage but a timeout of a
    /// deadline set outside that `try`.
    PendingFor(Box<IrExpr>),
    /// The `Failure` record of the outage a `try ... else failure -> ...`
    /// is taking, read before the slot is cleared (failure values FV-2).
    Failure,
}

#[derive(Debug, Clone)]
pub struct IrExpr {
    pub kind: IrExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum IrExprKind {
    /// A literal value.
    Literal(IrLiteral),

    /// Reference to a parameter or local binding.
    Local {
        local_id: LocalId,
        name: String,
    },

    /// Reference to a top-level declaration (imports only in v0.1).
    Decl {
        def_id: DefId,
        name: String,
    },

    /// `tool_or_agent_or_prompt(args)` — resolved to a specific declaration.
    Call {
        kind: IrCallKind,
        callee_name: String,
        args: Vec<IrExpr>,
    },

    /// A builtin method on a built-in receiver type (slice 45c).
    /// The kind comes from `corvid_types::BuiltinMethodKind` — the
    /// shared table that also drives the checker; the interpreter
    /// executes one arm per kind.
    BuiltinMethod {
        kind: corvid_types::BuiltinMethodKind,
        receiver: Box<IrExpr>,
        args: Vec<IrExpr>,
    },

    FieldAccess {
        target: Box<IrExpr>,
        field: String,
    },

    Index {
        target: Box<IrExpr>,
        index: Box<IrExpr>,
    },

    BinOp {
        op: BinaryOp,
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },

    /// Integer arithmetic under an enclosing `@wrapping` agent.
    /// Defaults remain checked; this node makes the opt-out explicit
    /// for every runtime/codegen tier.
    WrappingBinOp {
        op: BinaryOp,
        left: Box<IrExpr>,
        right: Box<IrExpr>,
    },

    UnOp {
        op: UnaryOp,
        operand: Box<IrExpr>,
    },

    /// Integer unary operations under an enclosing `@wrapping` agent.
    WrappingUnOp {
        op: UnaryOp,
        operand: Box<IrExpr>,
    },

    /// `match` expression (slice 45i).
    Match {
        scrutinee: Box<IrExpr>,
        arms: Vec<IrMatchArm>,
    },

    /// Named struct literal (slice 45n): `Decision { refund: true,
    /// amount, ..base }` lowered with fields in SOURCE order plus an
    /// optional spread. The interpreter builds the new cell from the
    /// spread's field values first (handle copies — a NEW cell whose
    /// fields share), then applies the named overrides.
    /// Interpreter-only in v1; compiled tiers degrade loudly (the
    /// positional constructor stays native).
    StructLiteral {
        def_id: DefId,
        type_name: String,
        fields: Vec<(String, IrExpr)>,
        spread: Option<Box<IrExpr>>,
    },

    /// Lambda expression (slice 45j). Evaluates to a closure value
    /// that snapshots the visible environment BY VALUE at creation
    /// (shared heap cells still share — the snapshot copies handles,
    /// not cells). Interpreter-only in v1; compiled tiers degrade
    /// loudly.
    Lambda {
        params: Vec<IrLambdaParam>,
        body: Box<IrExpr>,
        /// The hash of the lambda's own source text, which names it in a
        /// durable job's journal on both engines ([`crate::source_hash`]).
        /// `None` when lowering was not given the source.
        source_hash: Option<String>,
    },

    /// Dynamic fan-out (B46): `body` evaluated for each item of
    /// `iterable`, bound to `var_local`, at most `limit` at a time; the
    /// value is a `List` of the results in the input's order.
    ParallelFor {
        var_local: LocalId,
        var_name: String,
        iterable: Box<IrExpr>,
        limit: Box<IrExpr>,
        body: Box<IrExpr>,
    },

    /// Map literal (slice 45g): parallel key/value lowered exprs.
    MapLiteral {
        keys: Vec<IrExpr>,
        values: Vec<IrExpr>,
    },

    List {
        items: Vec<IrExpr>,
    },

    /// `grounded.unwrap_discarding_sources()` — consciously erase the
    /// provenance wrapper and keep the inner value.
    UnwrapGrounded {
        value: Box<IrExpr>,
    },

    WeakNew {
        strong: Box<IrExpr>,
    },
    WeakUpgrade {
        weak: Box<IrExpr>,
    },
    StreamSplitBy {
        stream: Box<IrExpr>,
        key: String,
    },
    StreamMerge {
        groups: Box<IrExpr>,
        policy: StreamMergePolicy,
    },
    StreamOrderedBy {
        stream: Box<IrExpr>,
        policy: StreamMergePolicy,
    },
    StreamResumeToken {
        stream: Box<IrExpr>,
    },
    ResumeStream {
        prompt_def_id: DefId,
        prompt_name: String,
        token: Box<IrExpr>,
    },
    ResultOk {
        inner: Box<IrExpr>,
    },
    ResultErr {
        inner: Box<IrExpr>,
    },
    OptionSome {
        inner: Box<IrExpr>,
    },
    OptionNone,
    Ask {
        prompt: Box<IrExpr>,
        target_ty: Type,
    },
    Choose {
        options: Box<IrExpr>,
    },
    TryPropagate {
        inner: Box<IrExpr>,
    },
    TryRetry {
        body: Box<IrExpr>,
        attempts: u64,
        backoff: Backoff,
        /// Per-attempt wall-clock bound (slice 50k).
        timeout_ms: Option<u64>,
        /// `else <fallback>`, evaluated only when the last attempt failed
        /// with an outage (`InterpError::is_outage`).
        fallback: Option<Box<IrExpr>>,
        /// `else failure -> ...`: the local the fallback reads the caught
        /// outage from, a `Failure` record.
        failure: Option<LocalId>,
    },
    /// `trusted(expr)` (slice 50i) — compile-time taint unwrap;
    /// runtime identity.
    TrustBoundary {
        inner: Box<IrExpr>,
    },

    /// How native code unwinds an outage (recoverable failures TE-3).
    /// Only native lowering's expansion pass builds these, after the
    /// front end, so the checker and the interpreter never see one.
    Outage(IrOutage),

    /// `replay <trace>: when <pat> -> <body> else <body>` — the
    /// language-level replay primitive. Runtime semantics
    /// (21-inv-E-runtime): load the trace referenced by `trace`,
    /// walk its event stream, match each event against the arms in
    /// source order, and execute the first matching arm's body with
    /// captures bound. If no event in the trace matches any arm,
    /// execute `else_body`.
    ///
    /// Arms retain their `when` source order so runtime dispatch is
    /// unambiguous (first-match-wins). The `else_body` is separate
    /// rather than a trailing arm so codegen and the checker can
    /// both treat it as required — the grammar enforced that in
    /// 21-inv-E-1.
    Replay {
        trace: Box<IrExpr>,
        arms: Vec<IrReplayArm>,
        else_body: Box<IrExpr>,
    },

    /// `Page(items, next_cursor)` (slice 52c-2) — builds a cursor-
    /// paginated response envelope. The interpreter materialises a
    /// struct-shaped value `{ items, next_cursor, has_more }`, where
    /// `has_more` is derived from `next_cursor`'s presence, so a
    /// `Page<Item>` route serialises to the standard pagination
    /// envelope at the HTTP boundary.
    PageNew {
        items: Box<IrExpr>,
        next_cursor: Box<IrExpr>,
    },

    /// `Shelf.get(key)`, `Shelf.insert(row)`, `Shelf.save(row)` or
    /// `Shelf.delete(row)` (B09). `args` are the key's values for `get`,
    /// one per key field in declaration order, and the one row otherwise;
    /// the call's type is the operation's result.
    TableOp {
        op: corvid_types::TableOp,
        table: IrTable,
        args: Vec<IrExpr>,
    },

    /// A query chain (B09 P2): `Shelf.where(fn (s) -> cond)` or
    /// `Shelf.all()`, then optional `order_by`, `descending` and `take`.
    /// It runs as one database query and has type `List<Shelf>`, or the
    /// aggregate's type when it ends in one.
    TableQuery {
        table: IrTable,
        /// `None` for `all()`.
        filter: Option<IrTableFilter>,
        /// The column `order_by` reads.
        order: Option<String>,
        descending: bool,
        take: Option<Box<IrExpr>>,
        /// `count()`, or `sum`, `min` or `max` of a column (aggregates J1).
        aggregate: Option<IrQueryAggregate>,
        /// `nearest(fn (row) -> row.column, query)` (embeddings E2c): the
        /// rows ranked by closeness to `query`, which makes the query's
        /// type `List<Ranked<Row>>`.
        nearest: Option<IrNearest>,
    },
}

/// A query's `nearest` stage: the embedding column it ranks by, and the
/// vector it ranks against.
#[derive(Debug, Clone)]
pub struct IrNearest {
    pub column: String,
    pub query: Box<IrExpr>,
}

/// A query's last stage when it reduces the rows to one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrQueryAggregate {
    pub op: corvid_types::table_ops::QueryAggregate,
    /// The column `sum`, `min`, `max` or `sum_by` reads; `None` for
    /// `count` and `count_by`.
    pub column: Option<String>,
    /// The column's declared type, which decides how a `sum` is added.
    pub column_ty: Option<Type>,
    /// The column `count_by` and `sum_by` group by, with its declared
    /// type, which each `Map` key has.
    pub key: Option<(String, Type)>,
}

/// The expressions a query chain evaluates before it runs, in
/// evaluation order: the `where` values, the vector `nearest` ranks
/// against, then the `take` count. IR walkers visit a `TableQuery`
/// through this.
pub fn table_query_operands<'a>(
    filter: &'a Option<IrTableFilter>,
    nearest: &'a Option<IrNearest>,
    take: &'a Option<Box<IrExpr>>,
) -> Vec<&'a IrExpr> {
    let mut operands = filter.as_ref().map(IrTableFilter::values).unwrap_or_default();
    operands.extend(nearest.as_ref().map(|nearest| nearest.query.as_ref()));
    operands.extend(take.as_deref());
    operands
}

/// A `where` condition as the database runs it (B09 P2). The values
/// compared with columns are evaluated by the agent before the query.
#[derive(Debug, Clone)]
pub enum IrTableFilter {
    Const(bool),
    /// A `Bool` column read on its own.
    Column(String),
    And(Box<IrTableFilter>, Box<IrTableFilter>),
    Or(Box<IrTableFilter>, Box<IrTableFilter>),
    Not(Box<IrTableFilter>),
    Compare { column: String, op: corvid_types::table_ops::QueryCompare, value: Box<IrExpr> },
    Text { column: String, test: corvid_types::table_ops::QueryTextTest, value: Box<IrExpr> },
    /// `values.contains(row.column)` (J3): the column holds one of a list.
    InList { column: String, values: Box<IrExpr> },
    /// `Other.where(...).keys().contains(row.column)` (J3b) on a table in
    /// the same database: the column holds one of the inner query's keys,
    /// read in the same statement.
    InQuery { column: String, inner: Box<IrSubquery> },
}

/// The inner query of an [`IrTableFilter::InQuery`].
#[derive(Debug, Clone)]
pub struct IrSubquery {
    pub table: IrTable,
    /// `None` for `all()`.
    pub filter: Option<IrTableFilter>,
}

impl IrTableFilter {
    /// Every value expression in the condition, left to right.
    pub fn values(&self) -> Vec<&IrExpr> {
        let mut out = Vec::new();
        self.collect_values(&mut out);
        out
    }

    fn collect_values<'a>(&'a self, out: &mut Vec<&'a IrExpr>) {
        match self {
            Self::Const(_) | Self::Column(_) => {}
            Self::And(left, right) | Self::Or(left, right) => {
                left.collect_values(out);
                right.collect_values(out);
            }
            Self::Not(inner) => inner.collect_values(out),
            Self::Compare { value, .. } | Self::Text { value, .. } | Self::InList { values: value, .. } => out.push(value),
            Self::InQuery { inner, .. } => {
                if let Some(filter) = &inner.filter {
                    filter.collect_values(out);
                }
            }
        }
    }

    /// [`Self::values`], mutably.
    pub fn for_each_value_mut(&mut self, visit: &mut dyn FnMut(&mut IrExpr)) {
        match self {
            Self::Const(_) | Self::Column(_) => {}
            Self::And(left, right) | Self::Or(left, right) => {
                left.for_each_value_mut(visit);
                right.for_each_value_mut(visit);
            }
            Self::Not(inner) => inner.for_each_value_mut(visit),
            Self::Compare { value, .. } | Self::Text { value, .. } | Self::InList { values: value, .. } => visit(value),
            Self::InQuery { inner, .. } => {
                if let Some(filter) = &mut inner.filter {
                    filter.for_each_value_mut(visit);
                }
            }
        }
    }

    /// Each inner query's table and condition, outermost first.
    pub fn for_each_subquery<'a>(&'a self, visit: &mut dyn FnMut(&'a IrSubquery)) {
        match self {
            Self::And(left, right) | Self::Or(left, right) => {
                left.for_each_subquery(visit);
                right.for_each_subquery(visit);
            }
            Self::Not(inner) => inner.for_each_subquery(visit),
            Self::InQuery { inner, .. } => {
                visit(inner);
                if let Some(filter) = &inner.filter {
                    filter.for_each_subquery(visit);
                }
            }
            _ => {}
        }
    }

    /// [`Self::values`], as mutable references in the same order.
    pub fn values_mut(&mut self) -> Vec<&mut IrExpr> {
        let mut out = Vec::new();
        self.collect_values_mut(&mut out);
        out
    }

    fn collect_values_mut<'a>(&'a mut self, out: &mut Vec<&'a mut IrExpr>) {
        match self {
            Self::Const(_) | Self::Column(_) => {}
            Self::And(left, right) | Self::Or(left, right) => {
                left.collect_values_mut(out);
                right.collect_values_mut(out);
            }
            Self::Not(inner) => inner.collect_values_mut(out),
            Self::Compare { value, .. } | Self::Text { value, .. } | Self::InList { values: value, .. } => out.push(value),
            Self::InQuery { inner, .. } => {
                if let Some(filter) = &mut inner.filter {
                    filter.collect_values_mut(out);
                }
            }
        }
    }
}

/// [`table_query_operands`], as mutable references in the same order.
pub fn table_query_operands_mut<'a>(
    filter: &'a mut Option<IrTableFilter>,
    nearest: &'a mut Option<IrNearest>,
    take: &'a mut Option<Box<IrExpr>>,
) -> Vec<&'a mut IrExpr> {
    let mut operands = filter.as_mut().map(IrTableFilter::values_mut).unwrap_or_default();
    operands.extend(nearest.as_mut().map(|nearest| nearest.query.as_mut()));
    operands.extend(take.as_deref_mut());
    operands
}

/// What a table operation needs to run (B09): the table's row type,
/// key and columns, and the database that holds it.
#[derive(Debug, Clone)]
pub struct IrTable {
    pub def_id: DefId,
    pub name: String,
    /// The key's columns, in declaration order: one, or several that
    /// identify a row together.
    pub keys: Vec<String>,
    /// Column names in declaration order, with `revision` last.
    pub columns: Vec<String>,
    /// Each `unique` rule's columns (B09 P10).
    pub unique: Vec<Vec<String>>,
    pub database: IrDatabase,
    /// `table Chunk grounded:` (embeddings E4c-1): each `nearest` result
    /// is grounded, with its row as the source.
    pub grounded: bool,
}

/// A `database` block's engine and location (B09).
#[derive(Debug, Clone)]
pub struct IrDatabase {
    pub name: String,
    pub engine: String,
    pub location: corvid_ast::DatabaseLocation,
    /// The `tls:` setting, for a networked engine.
    pub tls: Option<String>,
    /// The `connections:` setting, for a networked engine.
    pub connections: Option<u32>,
    /// The secret naming the database's data key, from `encryption:
    /// key(secret("NAME"))` (encryption at rest K2). Its `Secret` columns
    /// are sealed with it.
    pub encryption_key_secret: Option<String>,
    /// The secret naming the key being rotated away from, from
    /// `previous: secret("NAME")` (K4). It still opens rows sealed under it.
    pub encryption_previous_secret: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamMergePolicy {
    Fifo,
    FairRoundRobin,
    Sorted,
}

impl StreamMergePolicy {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "fifo" => Some(Self::Fifo),
            "fair_round_robin" => Some(Self::FairRoundRobin),
            "sorted" => Some(Self::Sorted),
            _ => None,
        }
    }
}

/// One lowered arm of a replay block: pattern + optional
/// whole-event capture + body. Per-arg captures (tool-arg
/// identifier captures) live inside the pattern so the runtime
/// sees them alongside the literal / wildcard arg shapes.
#[derive(Debug, Clone)]
pub struct IrReplayArm {
    pub pattern: IrReplayPattern,
    /// `Some(local)` iff the arm had an `as <ident>` tail. The
    /// local's type is already in the type side-table from the
    /// checker slice (21-inv-E-3) and will be populated with the
    /// recorded event's payload value at runtime.
    pub capture: Option<IrReplayCapture>,
    pub body: Box<IrExpr>,
    pub span: Span,
}

/// A whole-event capture's runtime handle: the `LocalId` the
/// arm body reads from, plus the declared name for diagnostics.
#[derive(Debug, Clone)]
pub struct IrReplayCapture {
    pub local_id: LocalId,
    pub name: String,
    pub span: Span,
}

/// A lowered replay pattern. The string `prompt` / `tool` /
/// `label` fields are what the runtime matches against recorded
/// events' names — trace events carry strings, not DefIds.
#[derive(Debug, Clone)]
pub enum IrReplayPattern {
    Llm {
        prompt: String,
        span: Span,
    },
    Tool {
        tool: String,
        arg: IrReplayToolArgPattern,
        span: Span,
    },
    Approve {
        label: String,
        span: Span,
    },
}

impl IrReplayPattern {
    pub fn span(&self) -> Span {
        match self {
            Self::Llm { span, .. } | Self::Tool { span, .. } | Self::Approve { span, .. } => *span,
        }
    }
}

/// The three shapes a tool-arg pattern can take, one-to-one with
/// the AST forms. `Capture` carries the same `IrReplayCapture`
/// handle the whole-event capture uses, so runtime binding is
/// uniform.
#[derive(Debug, Clone)]
pub enum IrReplayToolArgPattern {
    Wildcard,
    StringLit(String),
    Capture(IrReplayCapture),
}

#[derive(Debug, Clone)]
pub enum IrLiteral {
    Int(i64),
    Float(f64),
    /// B06 — an exact decimal literal (`19.99` where a `Decimal` is meant).
    Decimal(corvid_decimal::Decimal),
    /// B06 — a duration literal (`30 seconds`), exact.
    Duration(corvid_time::Duration),
    /// B06 — a zone literal (`"Europe/Berlin"` where a `TimeZone` is meant).
    TimeZone(corvid_time::TimeZone),
    /// B06 — a currency literal (`"EUR"` where a `Currency` is meant).
    Currency(corvid_currency::Currency),
    /// B06 — a locale literal (`"de-DE"` where a `Locale` is meant).
    Locale(corvid_currency::Locale),
    String(String),
    Bool(bool),
    Nothing,
}

/// What the call resolves to. Lets the codegen emit the right thing.
#[derive(Debug, Clone)]
pub enum IrCallKind {
    /// Tool call. Codegen dispatches through the runtime so effect +
    /// audit metadata can travel with the call.
    Tool {
        def_id: DefId,
        effect: Effect,
    },
    /// Prompt call. Codegen routes through the LLM runtime.
    Prompt {
        def_id: DefId,
        /// The local holding the route arm that chose this call's model
        /// (-1 when no arm held), set only by native code's rewrite of a
        /// prompt whose route has guards (native prompt routes GR-1).
        route_arm: Option<LocalId>,
        /// The `adversarial:` prompt this call adjudicates for, set only
        /// by native code's expansion of a call to one: the call's two
        /// arguments are the proposal and the challenge, and its answer is
        /// the verdict the runtime records under that prompt's name.
        adversarial_of: Option<String>,
    },
    /// Agent call — recursion or composition.
    Agent {
        def_id: DefId,
    },
    Fixture {
        def_id: DefId,
    },
    /// Struct constructor — `Order(id, amount)` builds an `Order`.
    /// Args are field values in declaration order. Codegen lowers as
    /// an allocation followed by per-field stores.
    /// Sum-variant construction (slice 45h): `Approved("alice")`.
    /// `def_id` is the OWNING sum type (lowered); the index selects
    /// the variant.
    EnumConstructor {
        def_id: DefId,
        variant_index: u32,
    },
    StructConstructor {
        def_id: DefId,
    },
    /// Call of a function-typed LOCAL (slice 45j): `f(1)` where `f`
    /// holds a closure value. The interpreter looks the local up in
    /// the environment and applies the closure.
    ClosureLocal {
        local_id: LocalId,
        signature: Type,
    },
    /// Call of a function value that is not a name: `fs[0](x)`,
    /// `handlers.welcome(x)`, `make()(x)`. The callee expression is the
    /// call's first argument, so every walk over a call's arguments sees
    /// it; the interpreter evaluates it and applies the closure to the rest.
    ClosureValue {
        signature: Type,
    },
    /// A call to an imported model file (B51), by the name the program
    /// imports it under. The runtime holds the opened file under that
    /// name, so the interpreter runs it and traces the call; native code
    /// refuses a program with one.
    Model {
        name: String,
        /// The module whose import it is, as on [`IrImport::declared_in`].
        declared_in: Option<std::path::PathBuf>,
    },
    /// An operation on an imported tokenizer (B51 N2), `tok.encode(text)`:
    /// `name` is the import's alias. Traced and replayed as a model call.
    Tokenizer {
        name: String,
        operation: corvid_models::TokenizerOperation,
        declared_in: Option<std::path::PathBuf>,
    },
    /// `listen.transcribe(audio)` on an imported speech model (Native
    /// model inference N4d): `name` is the import's alias. It answers a
    /// `Stream<Segment>`, traced and replayed as a streamed model call.
    Transcribe {
        name: String,
        declared_in: Option<std::path::PathBuf>,
    },
    /// `text_small.embed(text)` on a declared embedding model (embeddings
    /// E1): `model` is the declaration's name, which the runtime knows with
    /// its provider, id and dimension. It answers the model's `Embedding`.
    Embed { model: String },
    /// `scribe.transcribe(audio)` on a declared model that
    /// `transcribes: true` (AI breadth B1): the recording goes to the
    /// model's provider. It answers a `Stream<Segment>`, recorded and
    /// replayed as a local speech model's transcript is.
    TranscribeHosted { model: String },
    /// `narrator.speak(text)` on a declared model that `speaks:` a format
    /// (AI breadth B2): the text goes to the model's provider. It answers
    /// `Bytes` in the declared format.
    Speak { model: String },
    /// `painter.draw(prompt)` on a declared model that `draws:` a format (AI
    /// breadth B3): the prompt goes to the model's provider. It answers
    /// `Bytes` in the declared format.
    Draw { model: String },
    /// `ranker.rerank(query, items, fn (item) -> text)` on an imported
    /// cross-encoder (AI breadth B4): `name` is the import's alias. It
    /// answers the items best first, each with the reranker's score.
    Rerank {
        name: String,
        declared_in: Option<std::path::PathBuf>,
    },
    /// Something we couldn't resolve (graceful degradation).
    Unknown,
}

/// Where each line of `source` starts, for [`IrFile::line_starts`].
pub fn line_starts_of(source: &str) -> Vec<u32> {
    std::iter::once(0).chain(source.match_indices('\n').map(|(at, _)| at as u32 + 1)).collect()
}

impl IrFile {
    /// Where `span` is in the file of `agent`, as a person reads it
    /// ([`corvid_ast::place_lines`]): an agent from an imported module is
    /// shown in that module, as `IrFile::agent_sources` names it, and any
    /// other in the root file. `None` when the program has no sources or
    /// the span names nothing in them.
    pub fn place_of(&self, agent: Option<&str>, span: corvid_ast::Span) -> Option<String> {
        let module = agent.and_then(|agent| self.agent_sources.get(agent));
        self.sources.as_ref()?.place_of(module.map(|path| path.as_path()), span)
    }
}

impl ProgramSources {
    /// Where `span` is in the imported module at `module`, or in the root
    /// file when `module` is `None`: the one rule both engines show a place
    /// by ([`IrFile::place_of`]).
    pub fn place_of(&self, module: Option<&std::path::Path>, span: corvid_ast::Span) -> Option<String> {
        let file = match module {
            Some(path) => self.modules.get(path)?,
            None => &self.root,
        };
        corvid_ast::place_lines(&file.shown, &file.text, span)
    }
}

/// The 1-based line of `offset` given `line_starts`, or 0 when there are
/// none.
pub fn line_of(line_starts: &[u32], offset: usize) -> u32 {
    line_starts.partition_point(|start| *start as usize <= offset) as u32
}
