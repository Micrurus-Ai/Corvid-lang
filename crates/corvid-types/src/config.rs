//! `corvid.toml` parser and dimension-table builder.
//!
//! Users declare custom effect-system dimensions in `corvid.toml`:
//!
//! ```toml
//! [effect-system.dimensions.freshness]
//! composition = "Max"
//! type = "timestamp"
//! default = "0"
//! semantics = "max age of data in a call chain"
//! ```
//!
//! The compiler reads the file at check-time and merges the declared
//! dimensions into the `EffectRegistry` alongside the built-ins. Custom
//! dimensions that collide with a built-in name are rejected — users
//! cannot redefine `cost`, `trust`, `reversible`, `data`, `latency`, or
//! `confidence`.

use corvid_ast::{CompositionRule, DimensionSchema, DimensionValue};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The parsed shape of `corvid.toml`. Unknown top-level keys (e.g.
/// `[llm]`, `[build]`) are tolerated — this struct only claims the
/// `[effect-system]` section. Future slices can flesh out the rest.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct CorvidConfig {
    /// The `corvid.toml` this was read from, when it was read from one: a
    /// relative path inside it is relative to that file's directory.
    #[serde(skip)]
    pub source: Option<PathBuf>,
    #[serde(rename = "effect-system")]
    pub effect_system: EffectSystemConfig,
    #[serde(rename = "package-policy")]
    pub package_policy: PackagePolicyConfig,
    pub run: RunConfig,
    /// Phase 33S0: file-I/O scope configuration. The executing
    /// `io.read_text` / `io.write_text` / `io.list_dir` primitives
    /// (33S1) enforce that resolved paths stay inside `root` —
    /// path traversal (`..`) and absolute-path escapes are
    /// rejected. Parsing only in 33S0; enforcement lands in 33S1.
    /// `corvid new` scaffolds `[io] root = "."` so the default
    /// starter project works while making the boundary explicit.
    pub io: IoConfig,
    /// Phase 33S0: HTTP-client egress configuration. The
    /// executing `http.get` / `http.post_json` primitives (33S2)
    /// enforce that the target host appears in `allow`; SSRF
    /// block (private / loopback / link-local) is always on
    /// regardless of allow contents. Parsing only in 33S0;
    /// enforcement lands in 33S2.
    pub http: HttpConfig,
    /// Slice 46g: retrieval configuration. `embedder` selects the
    /// embedding provider (`"openai"` or `"ollama"`); `model` names
    /// the embedding model; `endpoint` overrides the provider URL
    /// (Ollama's default is localhost). When no embedder is
    /// configured, `rag_search` falls back to LEXICAL search — an
    /// honest degradation, not an error.
    pub rag: RagConfig,
    /// Slice 46f: MCP server configuration. Servers are UNTRUSTED
    /// by default — every `mcp_call` against them goes through the
    /// runtime approver; `trust = "autonomous"` loosens a server
    /// explicitly.
    pub mcp: McpConfig,
    /// B21: where model answers come from. `answers = "recorded"` serves
    /// them from the project's `answers/` files, offline and free;
    /// `"live"`, or no setting, asks the configured model.
    pub models: ModelsConfig,
    /// Native durable jobs ND-3: `[jobs] run`, the tier a worker runs the
    /// project's durable jobs on.
    pub jobs: JobsConfig,
    /// `[python] library`: which Python a built program that imports Python
    /// uses. Read by [`python_library`].
    pub python: PythonConfig,
}

/// `[python]`: the Python a built program uses. An unknown key is an error,
/// so a misspelled `library` never leaves a built program on a Python
/// nobody chose.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct PythonConfig {
    /// `"found"`, or the path of a Python shared library; read by
    /// [`python_library`].
    pub library: Option<String>,
    /// A standalone Python version, such as `"3.12.8"`, that `corvid build`
    /// fetches and places beside the binary; read by [`python_library`].
    pub bundle: Option<String>,
}

/// Which Python a built program opens when it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PythonLibrary {
    /// The first Python 3 shared library found where the program starts,
    /// looked up as `corvid run` looks it up.
    Found,
    /// This library, as `corvid.toml` writes it: absolute, or relative to
    /// the folder `corvid.toml` is in.
    Path(PathBuf),
    /// The standalone Python of this version, such as `3.12.8`, which
    /// `corvid build` places beside the binary and the built program opens
    /// from there. `corvid run` keeps the developer's own Python.
    Bundled(String),
}

impl std::fmt::Display for PythonLibrary {
    /// The line of `corvid.toml` that declares it.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Found => write!(f, "`[python] library = \"found\"`"),
            Self::Path(path) => write!(f, "`[python] library = \"{}\"`", path.display()),
            Self::Bundled(version) => write!(f, "`[python] bundle = \"{version}\"`"),
        }
    }
}

/// The Python a built program that imports Python uses, as the project's
/// `corvid.toml` declares it, or why it cannot be built. Which Python runs
/// decides which code and which installed packages run, on a machine the
/// author may never see, so it is never picked by default: a build of a
/// program that imports Python stops until the line is written.
/// `corvid run` and `corvid serve` do not ask for it; they use the Python
/// on the developer's own machine, or the one the line names when it is
/// written.
pub fn python_library(config: Option<&CorvidConfig>) -> Result<PythonLibrary, String> {
    let python = config.map(|config| &config.python);
    declared_python_library(python.and_then(|python| python.library.as_deref()), python.and_then(|python| python.bundle.as_deref()))
}

/// [`python_library`], from the `[python] library` and `[python] bundle`
/// values alone: the runtime reads them from the `corvid.toml` a program
/// runs with, on both engines. They answer one question, so declaring both
/// is refused.
pub fn declared_python_library(library: Option<&str>, bundle: Option<&str>) -> Result<PythonLibrary, String> {
    const HOW: &str = "write `library = \"found\"` under `[python]` in `corvid.toml` to use the first Python 3 found where \
                       the program starts, as `corvid run` does, `library = \"<path>\"` to name one Python's shared \
                       library, such as `/usr/lib/x86_64-linux-gnu/libpython3.12.so.1.0`, or `bundle = \"<version>\"`, \
                       such as `bundle = \"3.12.8\"`, to carry a standalone Python beside the program";
    match (library, bundle) {
        (Some(_), Some(_)) => Err(
            "`[python]` declares both `library` and `bundle`; declare one: `bundle` carries its own Python beside the \
             program, and `library` uses a Python installed where it runs"
                .into(),
        ),
        (None, Some(version)) => bundled_python_version(version).map(PythonLibrary::Bundled),
        (None, None) => Err(format!(
            "Python library required: this program imports Python, and a built program runs the Python its \
             `corvid.toml` declares; {HOW}"
        )),
        (Some("found"), None) => Ok(PythonLibrary::Found),
        (Some(path), None) if path.trim().is_empty() => Err(format!("`[python] library = \"\"` names no Python; {HOW}")),
        (Some(path), None) => Ok(PythonLibrary::Path(PathBuf::from(path))),
    }
}

/// A `[python] bundle` version as written, or why it is not one: three
/// numbers, such as `3.12.8`, naming one exact Python 3 release. Which
/// releases Corvid can fetch is the build's own table; this is only the form.
fn bundled_python_version(version: &str) -> Result<String, String> {
    let parts: Vec<&str> = version.split('.').collect();
    let exact = parts.len() == 3 && parts[0] == "3" && parts.iter().all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    if exact {
        Ok(version.to_string())
    } else {
        Err(format!(
            "`[python] bundle = \"{version}\"` is not a Python version; name one exact Python 3 release, such as `bundle = \"3.12.8\"`"
        ))
    }
}

/// `[jobs]`: how a worker runs the project's durable jobs. An unknown key
/// is an error, so a misspelled setting never leaves jobs on a tier nobody
/// chose.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct JobsConfig {
    /// `"interpreter"` or `"native"`; read by [`JobsConfig::tier`].
    pub run: Option<String>,
}

/// The tier a worker runs durable jobs on. Both give a job the same
/// outcome, refusals and result fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobTier {
    /// The interpreter, which runs every program.
    Interpreter,
    /// The program's compiled job runner (`corvid build --target=jobs`),
    /// one process per job.
    Native,
}

impl JobsConfig {
    /// The declared tier, `Interpreter` when the setting is left out (as
    /// before ND-3), or why the value is not one of the two.
    pub fn tier(&self) -> Result<JobTier, String> {
        match self.run.as_deref() {
            None | Some("interpreter") => Ok(JobTier::Interpreter),
            Some("native") => Ok(JobTier::Native),
            Some(other) => Err(format!(
                "`[jobs] run = \"{other}\"` is not a tier; write `\"native\"` to run each job as compiled code, or `\"interpreter\"` to run it on the interpreter"
            )),
        }
    }
}

/// B21: parsed `[models]` table. An unknown key is an error, so a misspelled
/// `[models.backends]` never leaves a model on a backend nobody chose.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct ModelsConfig {
    /// `"recorded"` or `"live"`; read by [`ModelsConfig::source`].
    pub answers: Option<String>,
    /// The model asked when a question has no recorded answer; read by
    /// [`ModelsConfig::unrecorded_model`]. Left out, such a question has
    /// no answer.
    pub unrecorded: Option<String>,
    /// Native model inference N5: `[models.backends]`, the engine that runs
    /// each imported model, by the name the program imports it as. A model
    /// with no entry runs on its pure-Rust backend; no other is ever picked
    /// for it.
    pub backends: std::collections::BTreeMap<String, String>,
    /// `[models.onnxruntime]`, for a model run by ONNX Runtime.
    pub onnxruntime: OnnxRuntimeConfig,
}

/// `[models.onnxruntime]`: where ONNX Runtime is loaded from. Corvid
/// searches no directories and downloads nothing.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case", deny_unknown_fields)]
pub struct OnnxRuntimeConfig {
    /// The library (`libonnxruntime.dylib`, `.so` or `onnxruntime.dll`),
    /// absolute or relative to the directory of `corvid.toml`.
    pub library: Option<std::path::PathBuf>,
    /// N5b: the execution providers to run on, in priority order: `cpu`,
    /// `coreml` (Apple's Neural Engine and GPU) or `cuda` (an NVIDIA GPU).
    /// Left out, the CPU. One that the library cannot register stops the
    /// program before it starts; it is never skipped.
    pub providers: Option<Vec<String>>,
}

/// Where a project's model answers come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerSource {
    /// The project's recorded answers, in `answers/`.
    Recorded,
    /// The configured model provider.
    Live,
}

impl ModelsConfig {
    /// The declared source, `Live` when the setting is left out (the
    /// model the developer configured answers, as before B21), or why
    /// the value is not one of the two.
    pub fn source(&self) -> Result<AnswerSource, String> {
        match self.answers.as_deref() {
            None | Some("live") => Ok(AnswerSource::Live),
            Some("recorded") => Ok(AnswerSource::Recorded),
            Some(other) => Err(format!(
                "`[models] answers = \"{other}\"` is not a source; write `\"recorded\"` to answer from `answers/`, or `\"live\"` to ask the configured model"
            )),
        }
    }
}

/// What a model named in `unrecorded` starts with: a model on this
/// computer, asked through Ollama. It costs nothing to ask, which is why
/// it is the one kind a fallback may name.
pub const LOCAL_MODEL_PREFIX: &str = "ollama:";

impl ModelsConfig {
    /// The model that answers what nobody recorded, if the project names
    /// one, or why the line cannot stand. Corvid never picks a model by
    /// finding one: the name is written in `corvid.toml`.
    pub fn unrecorded_model(&self) -> Result<Option<&str>, String> {
        let Some(model) = self.unrecorded.as_deref() else { return Ok(None) };
        if self.source()? != AnswerSource::Recorded {
            return Err(format!(
                "`[models] unrecorded = \"{model}\"` names the model for questions with no recorded answer, and this project does not answer from recorded answers; write `answers = \"recorded\"`, or remove the `unrecorded` line"
            ));
        }
        let name = model.strip_prefix(LOCAL_MODEL_PREFIX).unwrap_or("");
        if name.trim().is_empty() {
            return Err(format!(
                "`[models] unrecorded = \"{model}\"` is not a model on this computer; write `unrecorded = \"ollama:<name>\"` with a model Ollama has, such as `ollama:llama3.2`. A hosted model is not accepted here yet, because it would spend money on every new question"
            ));
        }
        Ok(Some(model))
    }
}

/// Slice 46f: parsed `[mcp]` table.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct McpConfig {
    pub servers: std::collections::HashMap<String, McpServerEntry>,
}

/// One `[mcp.servers.<name>]` entry: stdio (`command`) or HTTP
/// (`url`) transport, plus the trust tier.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct McpServerEntry {
    pub command: Vec<String>,
    pub url: Option<String>,
    /// `"autonomous"` skips the approver; anything else (or absent)
    /// keeps the safe default: approval required.
    pub trust: Option<String>,
}

/// The name of the one tool that calls an MCP server, `std:mcp`'s
/// `mcp_call`: the runtime dispatches a tool by this name to a configured
/// server, and the checker counts a call to it as an approval step when
/// the server is untrusted.
pub const MCP_CALL_TOOL: &str = "mcp_call";

impl McpServerEntry {
    /// Whether calls to this server go ahead without a person's approval:
    /// `trust = "autonomous"`. Anything else, or nothing, keeps every call
    /// approval-gated. The one reading of `trust`, for the runtime that
    /// asks and the checker that counts the asking.
    pub fn is_autonomous(&self) -> bool {
        self.trust.as_deref() == Some("autonomous")
    }
}

impl McpConfig {
    /// Whether a call to `server` asks a person to approve it: the server is
    /// declared and not `trust = "autonomous"`. A server that is not
    /// declared asks nothing; the call answers that it is not configured.
    pub fn asks_approval(&self, server: &str) -> bool {
        self.servers.get(server).is_some_and(|entry| !entry.is_autonomous())
    }

    /// The declared servers, by name, sorted: every server a call can
    /// reach. The runtime knows the same names (`servers_from_config`
    /// keeps every entry), so a call to any other answers that it is not
    /// configured, and the checker refuses one that names it with a
    /// literal.
    pub fn declared_servers(&self) -> Vec<String> {
        let mut names: Vec<String> = self.servers.keys().cloned().collect();
        names.sort();
        names
    }

    /// The declared servers a call asks a person about, by name, sorted:
    /// the servers a call whose server is named at run time may reach and
    /// be asked about.
    pub fn untrusted_servers(&self) -> Vec<String> {
        let mut names: Vec<String> =
            self.servers.iter().filter(|(_, entry)| !entry.is_autonomous()).map(|(name, _)| name.clone()).collect();
        names.sort();
        names
    }
}

/// What a reviewer is asked to approve for a call to an untrusted MCP
/// server: `mcp:<server>:<tool>`.
pub fn mcp_approval_label(server: &str, tool: &str) -> String {
    format!("mcp:{server}:{tool}")
}

/// What a reviewer is asked to approve when a confidence-gated tool is
/// called with less confidence than its gate: `ConfidenceGate:<tool>`.
pub fn confidence_gate_approval_label(tool: &str) -> String {
    format!("ConfidenceGate:{tool}")
}

/// Slice 46g: parsed `[rag]` table from `corvid.toml`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct RagConfig {
    pub embedder: Option<String>,
    pub model: Option<String>,
    pub endpoint: Option<String>,
}

/// Phase 33S0: parsed `[io]` table from `corvid.toml`. Fields
/// validated/normalised here; semantic enforcement (path
/// confinement, traversal rejection) lands in 33S1.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct IoConfig {
    /// File-I/O root. When `None`, executing file-I/O surfaces
    /// fail closed in 33S1 with a clear "missing `[io] root`"
    /// diagnostic. `corvid new` scaffolds `"."` so a fresh
    /// project works out of the box. Relative paths resolve
    /// against the directory containing `corvid.toml`; absolute
    /// paths are taken as-is.
    pub root: Option<String>,
}

/// Phase 33S0: parsed `[http]` table from `corvid.toml`. Fields
/// validated/normalised here; semantic enforcement (SSRF block,
/// allowlist check) lands in 33S2.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct HttpConfig {
    /// Allowlist of HTTP egress hosts. Each entry is a host
    /// string (no scheme, no path, no port — exact hostname
    /// match against the request URL's host). When the list is
    /// empty, executing HTTP surfaces fail closed in 33S2 with
    /// a clear "missing `[http] allow`" diagnostic. SSRF block
    /// (private / loopback / link-local) runs regardless and
    /// rejects RFC1918 + 127.0.0.0/8 + 169.254.0.0/16 unilaterally.
    pub allow: Vec<String>,
    /// The certificate authorities outgoing HTTPS trusts besides the
    /// built-in web roots: PEM files, relative to the directory holding
    /// `corvid.toml` or absolute. Empty means the built-in roots only;
    /// nothing else (no `SSL_CERT_FILE`, no system store) is ever read.
    /// Loaded and checked by `corvid_runtime::http_trust::HttpTrust`.
    pub trust: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct RunConfig {
    /// Optional default execution tier for `corvid run` when the CLI
    /// invocation does not pass `--target`.
    pub target: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct PackagePolicyConfig {
    /// When false, `corvid add` rejects packages whose public exports
    /// require human/supervisor approval.
    pub allow_approval_required: bool,
    /// When false, `corvid add` rejects packages whose exported agents
    /// already have effect-constraint violations in their own module.
    pub allow_effect_violations: bool,
    /// When true, every exported agent must be marked `@deterministic`.
    pub require_deterministic: bool,
    /// When true, every exported agent must be marked `@replayable`.
    pub require_replayable: bool,
    /// When true, `corvid add` rejects unsigned package index entries.
    pub require_package_signatures: bool,
}

impl Default for PackagePolicyConfig {
    fn default() -> Self {
        Self {
            allow_approval_required: true,
            allow_effect_violations: true,
            require_deterministic: false,
            require_replayable: false,
            require_package_signatures: false,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct EffectSystemConfig {
    /// Map from dimension name → its declared composition rule, value
    /// type, default, and optional proof pointer. BTreeMap for stable
    /// iteration order in error messages.
    pub dimensions: BTreeMap<String, CustomDimensionConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct CustomDimensionConfig {
    /// One of "Sum", "Max", "Min", "Union", "LeastReversible".
    pub composition: String,
    /// One of "bool", "name", "cost", "number", "timestamp".
    /// (timestamp is treated as Number at the type level.)
    #[serde(rename = "type", default = "default_type")]
    pub ty: String,
    /// Identity element for the composition rule, as a string. Parsed
    /// per the declared type.
    #[serde(default)]
    pub default: Option<String>,
    /// Human-readable semantics, emitted in error messages when the
    /// dimension's constraint fails.
    #[serde(default)]
    pub semantics: Option<String>,
    /// Path (relative to corvid.toml) to a machine-checkable proof of
    /// the composition rule's algebraic laws. Unused at load time —
    /// consumed by `corvid test dimensions` when it replays proofs.
    #[serde(default)]
    pub proof: Option<String>,
}

fn default_type() -> String {
    "number".into()
}

/// Error produced when loading or validating `corvid.toml` dimensions.
#[derive(Debug, Clone, PartialEq)]
pub enum DimensionConfigError {
    /// The file exists but could not be read, or is not TOML Corvid
    /// accepts. `at` is the line and column (both from 1) the TOML reader
    /// stopped at, when it names one; `message` is its one-line reason.
    ParseError { path: PathBuf, message: String, at: Option<(usize, usize)> },
    /// Composition rule string wasn't one of the five archetypes.
    UnknownComposition { dimension: String, got: String },
    /// Type string wasn't one of the supported value kinds.
    UnknownType { dimension: String, got: String },
    /// Default value couldn't be parsed according to the declared type.
    BadDefault {
        dimension: String,
        ty: String,
        got: String,
    },
    /// User declared a dimension whose name collides with a built-in.
    /// The built-ins (`cost`, `trust`, `reversible`, `data`, `latency`,
    /// `confidence`, plus the streaming helpers `tokens` and
    /// `latency_ms`) are owned by the compiler; users cannot redefine
    /// them.
    CollidesWithBuiltin { dimension: String },
}

impl std::fmt::Display for DimensionConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParseError { path, message, at } => {
                write!(f, "`{}` cannot be read", path.display())?;
                if let Some((line, column)) = at {
                    write!(f, " at line {line}, column {column}")?;
                }
                write!(f, ": {message}")
            }
            Self::UnknownComposition { dimension, got } => write!(
                f,
                "dimension `{dimension}`: composition `{got}` is not one of \
                 Sum, Max, Min, Union, LeastReversible"
            ),
            Self::UnknownType { dimension, got } => write!(
                f,
                "dimension `{dimension}`: type `{got}` is not one of \
                 bool, name, cost, number, timestamp"
            ),
            Self::BadDefault { dimension, ty, got } => write!(
                f,
                "dimension `{dimension}`: default `{got}` cannot be parsed as {ty}"
            ),
            Self::CollidesWithBuiltin { dimension } => write!(
                f,
                "dimension `{dimension}` collides with a built-in dimension name; \
                 rename your dimension or remove it from corvid.toml"
            ),
        }
    }
}

impl std::error::Error for DimensionConfigError {}

/// Names the compiler owns. Users cannot redefine these in
/// `corvid.toml` — they're reserved for the built-in semantics.
pub const BUILTIN_DIMENSION_NAMES: &[&str] = &[
    "cost",
    "trust",
    "reversible",
    "data",
    "latency",
    "latency_ms",
    "confidence",
    "tokens",
];

/// The line and column (both counted from 1, the column in characters) of
/// byte `offset` in `text`, as an editor shows them.
fn line_and_column(text: &str, offset: usize) -> (usize, usize) {
    let mut end = offset.min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let before = &text[..end];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line, column)
}

impl CorvidConfig {
    /// Load `corvid.toml` from an explicit path. Returns `Ok(None)` if
    /// the file doesn't exist; `Err` if it exists but fails to parse.
    pub fn load_from_path(path: &Path) -> Result<Option<Self>, DimensionConfigError> {
        let bytes = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => {
                return Err(DimensionConfigError::ParseError {
                    path: path.to_path_buf(),
                    message: e.to_string(),
                    at: None,
                })
            }
        };
        toml::from_str::<Self>(&bytes)
            .map(|config| Some(CorvidConfig { source: Some(path.to_path_buf()), ..config }))
            .map_err(|e| DimensionConfigError::ParseError {
                path: path.to_path_buf(),
                // The reader's reason can run over lines ("invalid array" /
                // "expected `]`"); it is shown as one.
                message: e.message().lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(", "),
                at: e.span().map(|span| line_and_column(&bytes, span.start)),
            })
    }

    /// Walk from `start` upward looking for `corvid.toml`. Mirrors the
    /// `.env` discovery pattern so embedded hosts (CLI, REPL, LSP) all
    /// agree on which file configures the current project.
    pub fn load_walking(start: &Path) -> Result<Option<Self>, DimensionConfigError> {
        Self::load_walking_with_path(start).map(|found| found.map(|(_, config)| config))
    }

    /// [`Self::load_walking`], with the path of the file it read. The one
    /// walk every tool uses: `Ok(None)` when no folder from `start` upward
    /// holds a `corvid.toml`, `Err` when the nearest one cannot be read or
    /// parsed. A file that does not parse is never treated as no file:
    /// every setting in it (`[http] allow`, `[io] root`, MCP servers,
    /// budgets) would silently read as unset.
    pub fn load_walking_with_path(start: &Path) -> Result<Option<(PathBuf, Self)>, DimensionConfigError> {
        let mut cur: Option<&Path> = Some(start);
        while let Some(dir) = cur {
            let candidate = dir.join("corvid.toml");
            if candidate.exists() {
                return Ok(Self::load_from_path(&candidate)?.map(|config| (candidate, config)));
            }
            cur = dir.parent();
        }
        Ok(None)
    }

    /// Translate the TOML-declared dimensions into `DimensionSchema`
    /// entries ready to merge into the `EffectRegistry`. Each entry is
    /// validated:
    /// - composition must be one of the five archetypes
    /// - type must be one of the six value kinds
    /// - default must parse against the declared type
    /// - name must not collide with a built-in
    pub fn into_dimension_schemas(
        &self,
    ) -> Result<Vec<(DimensionSchema, CustomDimensionMeta)>, DimensionConfigError> {
        let mut out = Vec::new();
        for (name, cfg) in &self.effect_system.dimensions {
            if BUILTIN_DIMENSION_NAMES.contains(&name.as_str()) {
                return Err(DimensionConfigError::CollidesWithBuiltin {
                    dimension: name.clone(),
                });
            }
            let rule = parse_composition_rule(name, &cfg.composition)?;
            let ty = parse_dimension_type(name, &cfg.ty)?;
            let default = parse_default(name, &ty, cfg.default.as_deref(), rule)?;
            let schema = DimensionSchema {
                name: name.clone(),
                composition: rule,
                default,
            };
            let meta = CustomDimensionMeta {
                name: name.clone(),
                ty,
                semantics: cfg.semantics.clone(),
                proof_path: cfg.proof.clone(),
            };
            out.push((schema, meta));
        }
        Ok(out)
    }
}

/// Metadata about a custom dimension that doesn't fit in
/// `DimensionSchema` — preserved for error-message rendering and for
/// `corvid test dimensions` to drive the archetype's law-check
/// proptest.
#[derive(Debug, Clone)]
pub struct CustomDimensionMeta {
    pub name: String,
    pub ty: DimensionValueType,
    pub semantics: Option<String>,
    pub proof_path: Option<String>,
}

/// The six value kinds a dimension can inhabit. `Timestamp` is a
/// `Number` at the DimensionValue level but retained here for error
/// messages and future tooling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionValueType {
    Bool,
    Name,
    Cost,
    Number,
    Timestamp,
}

impl DimensionValueType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Name => "name",
            Self::Cost => "cost",
            Self::Number => "number",
            Self::Timestamp => "timestamp",
        }
    }
}

fn parse_composition_rule(
    dimension: &str,
    raw: &str,
) -> Result<CompositionRule, DimensionConfigError> {
    match raw {
        "Sum" | "sum" => Ok(CompositionRule::Sum),
        "Max" | "max" => Ok(CompositionRule::Max),
        "Min" | "min" => Ok(CompositionRule::Min),
        "Union" | "union" => Ok(CompositionRule::Union),
        "LeastReversible" | "least-reversible" | "least_reversible" => {
            Ok(CompositionRule::LeastReversible)
        }
        other => Err(DimensionConfigError::UnknownComposition {
            dimension: dimension.to_string(),
            got: other.to_string(),
        }),
    }
}

fn parse_dimension_type(
    dimension: &str,
    raw: &str,
) -> Result<DimensionValueType, DimensionConfigError> {
    match raw {
        "bool" => Ok(DimensionValueType::Bool),
        "name" => Ok(DimensionValueType::Name),
        "cost" | "money" => Ok(DimensionValueType::Cost),
        "number" | "float" | "f64" => Ok(DimensionValueType::Number),
        "timestamp" => Ok(DimensionValueType::Timestamp),
        other => Err(DimensionConfigError::UnknownType {
            dimension: dimension.to_string(),
            got: other.to_string(),
        }),
    }
}

fn parse_default(
    dimension: &str,
    ty: &DimensionValueType,
    raw: Option<&str>,
    rule: CompositionRule,
) -> Result<DimensionValue, DimensionConfigError> {
    match (ty, raw) {
        (DimensionValueType::Bool, Some("true")) => Ok(DimensionValue::Bool(true)),
        (DimensionValueType::Bool, Some("false")) => Ok(DimensionValue::Bool(false)),
        (DimensionValueType::Bool, Some(got)) => Err(DimensionConfigError::BadDefault {
            dimension: dimension.to_string(),
            ty: "bool".into(),
            got: got.to_string(),
        }),
        (DimensionValueType::Bool, None) => Ok(DimensionValue::Bool(true)),
        (DimensionValueType::Name, Some(v)) => Ok(DimensionValue::Name(v.to_string())),
        (DimensionValueType::Name, None) => Ok(DimensionValue::Name("none".into())),
        // Read as written, exactly (exact money EM-3).
        (DimensionValueType::Cost, Some(v)) => corvid_decimal::Decimal::parse(v.trim_start_matches('$'))
            .map(DimensionValue::Cost)
            .map_err(|_| DimensionConfigError::BadDefault {
                dimension: dimension.to_string(),
                ty: "cost".into(),
                got: v.to_string(),
            }),
        (DimensionValueType::Cost, None) => Ok(DimensionValue::Cost(corvid_decimal::Decimal::ZERO)),
        (DimensionValueType::Number | DimensionValueType::Timestamp, Some(v)) => v
            .parse::<f64>()
            .map(DimensionValue::Number)
            .map_err(|_| DimensionConfigError::BadDefault {
                dimension: dimension.to_string(),
                ty: ty.as_str().to_string(),
                got: v.to_string(),
            }),
        (DimensionValueType::Number | DimensionValueType::Timestamp, None) => match rule {
            CompositionRule::Min => Ok(DimensionValue::Number(f64::INFINITY)),
            _ => Ok(DimensionValue::Number(0.0)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_minimal_effect_system_section() {
        let toml = r#"
            [effect-system.dimensions.freshness]
            composition = "Max"
            type = "timestamp"
            default = "0"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let schemas = cfg.into_dimension_schemas().unwrap();
        assert_eq!(schemas.len(), 1);
        let (schema, meta) = &schemas[0];
        assert_eq!(schema.name, "freshness");
        assert_eq!(schema.composition, CompositionRule::Max);
        assert_eq!(meta.ty, DimensionValueType::Timestamp);
    }

    #[test]
    fn loads_multiple_dimensions_stable_order() {
        let toml = r#"
            [effect-system.dimensions.fairness]
            composition = "Max"
            type = "number"
            default = "0.0"

            [effect-system.dimensions.carbon]
            composition = "Sum"
            type = "number"
            default = "0.0"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let schemas = cfg.into_dimension_schemas().unwrap();
        let names: Vec<&str> = schemas.iter().map(|(s, _)| s.name.as_str()).collect();
        // BTreeMap gives alphabetical order — carbon before fairness.
        assert_eq!(names, vec!["carbon", "fairness"]);
    }

    #[test]
    fn unknown_composition_is_rejected_with_helpful_message() {
        let toml = r#"
            [effect-system.dimensions.freshness]
            composition = "Product"
            type = "number"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let err = cfg.into_dimension_schemas().unwrap_err();
        match err {
            DimensionConfigError::UnknownComposition { dimension, got } => {
                assert_eq!(dimension, "freshness");
                assert_eq!(got, "Product");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn collision_with_builtin_is_rejected() {
        let toml = r#"
            [effect-system.dimensions.cost]
            composition = "Sum"
            type = "cost"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let err = cfg.into_dimension_schemas().unwrap_err();
        assert!(matches!(
            err,
            DimensionConfigError::CollidesWithBuiltin { dimension } if dimension == "cost"
        ));
    }

    #[test]
    fn each_builtin_name_is_rejected() {
        for name in BUILTIN_DIMENSION_NAMES {
            let toml = format!(
                r#"
                [effect-system.dimensions.{name}]
                composition = "Max"
                type = "number"
            "#
            );
            let cfg: CorvidConfig = toml::from_str(&toml).unwrap();
            let err = cfg.into_dimension_schemas().unwrap_err();
            assert!(
                matches!(err, DimensionConfigError::CollidesWithBuiltin { .. }),
                "`{name}` was not rejected as a built-in collision"
            );
        }
    }

    #[test]
    fn bad_default_is_rejected_with_type_context() {
        let toml = r#"
            [effect-system.dimensions.carbon]
            composition = "Sum"
            type = "number"
            default = "not-a-number"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let err = cfg.into_dimension_schemas().unwrap_err();
        match err {
            DimensionConfigError::BadDefault { dimension, ty, got } => {
                assert_eq!(dimension, "carbon");
                assert_eq!(ty, "number");
                assert_eq!(got, "not-a-number");
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[test]
    fn missing_default_is_filled_from_archetype_identity() {
        let toml = r#"
            [effect-system.dimensions.confidence_user]
            composition = "Min"
            type = "number"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let schemas = cfg.into_dimension_schemas().unwrap();
        let (schema, _) = &schemas[0];
        // Min's identity is +∞ so the running min starts there and any
        // real value lowers it. Verify the identity was filled in.
        match schema.default {
            DimensionValue::Number(n) => assert!(n.is_infinite()),
            ref other => panic!("unexpected default: {other:?}"),
        }
    }

    #[test]
    fn unknown_top_level_sections_are_tolerated() {
        let toml = r#"
            name = "my-project"
            version = "0.1.0"

            [llm]
            default_model = "claude-opus-4-6"

            [build]
            target = "native"

            [effect-system.dimensions.freshness]
            composition = "Max"
            type = "timestamp"
            default = "0"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        let schemas = cfg.into_dimension_schemas().unwrap();
        assert_eq!(schemas.len(), 1);
    }

    #[test]
    fn loads_run_target_default() {
        let toml = r#"
            [run]
            target = "interpreter"
        "#;
        let cfg: CorvidConfig = toml::from_str(toml).unwrap();
        assert_eq!(cfg.run.target.as_deref(), Some("interpreter"));
    }

    #[test]
    fn missing_file_returns_none() {
        let tmp = std::env::temp_dir().join("corvid-test-missing");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let result = CorvidConfig::load_walking(&tmp).unwrap();
        assert!(result.is_none());
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error_naming_its_line_and_column_never_no_file() {
        let tmp = std::env::temp_dir().join(format!("corvid-test-unparseable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let nested = tmp.join("src");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(tmp.join("corvid.toml"), "[http]\nallow = [\"api.example.com\"\n\n[io]\nroot = \"data\n").unwrap();
        let error = CorvidConfig::load_walking_with_path(&nested).expect_err("a file that does not parse is an error");
        match &error {
            DimensionConfigError::ParseError { path, at, message } => {
                assert_eq!(path, &tmp.join("corvid.toml"));
                assert!(at.is_some(), "the TOML reader names where it stopped: {error}");
                assert!(!message.contains('\n'), "the reason is one line: {message:?}");
            }
            other => panic!("expected a parse error, got {other:?}"),
        }
        let shown = error.to_string();
        assert!(shown.contains("corvid.toml` cannot be read at line "), "{shown}");
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn line_and_column_count_from_one_in_characters() {
        assert_eq!(super::line_and_column("a = 1\nbé = \"x", 0), (1, 1));
        assert_eq!(super::line_and_column("a = 1\nbé = \"x", 6), (2, 1));
        // `é` is two bytes and one column, so the space after it, at byte
        // 9, is column 3; byte 8, inside `é`, is still column 2.
        assert_eq!(super::line_and_column("a = 1\nbé = \"x", 9), (2, 3));
        assert_eq!(super::line_and_column("a = 1\nbé = \"x", 8), (2, 2));
    }

    #[test]
    fn walking_finds_config_in_parent() {
        let tmp = std::env::temp_dir().join("corvid-test-walking");
        let _ = std::fs::remove_dir_all(&tmp);
        let nested = tmp.join("a").join("b").join("c");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(
            tmp.join("corvid.toml"),
            r#"
[effect-system.dimensions.freshness]
composition = "Max"
type = "timestamp"
default = "0"
"#,
        )
        .unwrap();
        let cfg = CorvidConfig::load_walking(&nested).unwrap().unwrap();
        assert_eq!(cfg.effect_system.dimensions.len(), 1);
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    // -------- Slice 33S0: [io] root + [http] allow parsing --------

    /// 33S0 — A `corvid.toml` with `[io] root = "."` parses into
    /// `CorvidConfig::io.root = Some(".")`. The enforcement (path
    /// confinement against the root) lands in 33S1; this slice
    /// just verifies the value reaches the loaded config.
    #[test]
    fn io_root_parses_from_corvid_toml_when_set() {
        let parsed: CorvidConfig = toml::from_str(
            r#"
[io]
root = "."
"#,
        )
        .expect("parse [io] root config");
        assert_eq!(parsed.io.root.as_deref(), Some("."));
    }

    /// 33S0 — Absent `[io] root` parses to `None` (the executing
    /// surfaces in 33S1 fail closed with a clear diagnostic).
    #[test]
    fn io_root_absent_parses_to_none() {
        let parsed: CorvidConfig =
            toml::from_str("# no [io] table").expect("parse empty config");
        assert!(parsed.io.root.is_none());
    }

    /// 33S0 — Absolute paths in `[io] root` parse through as
    /// strings (semantic interpretation — resolve relative
    /// against corvid.toml directory; treat absolute as-is —
    /// lives in 33S1 alongside the actual enforcement).
    #[test]
    fn io_root_accepts_both_relative_and_absolute_strings() {
        for value in [".", "./data", "/var/lib/corvid-app/data"] {
            let parsed: CorvidConfig =
                toml::from_str(&format!("[io]\nroot = \"{value}\""))
                    .unwrap_or_else(|err| panic!("parse failed for `{value}`: {err}"));
            assert_eq!(parsed.io.root.as_deref(), Some(value));
        }
    }

    /// 33S0 — `[http] allow = ["api.example.com", "..."]` parses
    /// into `CorvidConfig::http.allow`. SSRF block enforcement +
    /// allowlist check both land in 33S2; this just verifies the
    /// value reaches the loaded config.
    #[test]
    fn http_allow_parses_as_vec_of_strings() {
        let parsed: CorvidConfig = toml::from_str(
            r#"
[http]
allow = ["api.example.com", "api.anthropic.com"]
"#,
        )
        .expect("parse [http] allow config");
        assert_eq!(
            parsed.http.allow,
            vec!["api.example.com".to_string(), "api.anthropic.com".to_string()]
        );
    }

    /// 33S0 — Absent `[http] allow` parses to an empty Vec.
    /// (33S2 treats empty as "no host allowed; egress fails
    /// closed.")
    #[test]
    fn http_allow_absent_parses_to_empty_vec() {
        let parsed: CorvidConfig =
            toml::from_str("# no [http] table").expect("parse empty config");
        assert!(parsed.http.allow.is_empty());
    }

    /// 33S0 — Both new sections coexist with the existing
    /// `[effect-system]`, `[package-policy]`, `[run]` sections
    /// without breaking pre-33S0 corvid.toml files.
    #[test]
    fn io_and_http_sections_compose_with_existing_sections() {
        let parsed: CorvidConfig = toml::from_str(
            r#"
[run]
target = "native"

[io]
root = "."

[http]
allow = ["api.example.com"]
"#,
        )
        .expect("parse mixed config");
        assert_eq!(parsed.run.target.as_deref(), Some("native"));
        assert_eq!(parsed.io.root.as_deref(), Some("."));
        assert_eq!(parsed.http.allow, vec!["api.example.com".to_string()]);
    }
}

#[cfg(test)]
mod unrecorded_model_tests {
    use super::ModelsConfig;

    fn models(answers: Option<&str>, unrecorded: Option<&str>) -> ModelsConfig {
        ModelsConfig { answers: answers.map(str::to_string), unrecorded: unrecorded.map(str::to_string), ..Default::default() }
    }

    /// The model for questions nobody recorded is one the project names,
    /// on this computer, beside recorded answers. Anything else is said
    /// when the program starts, with what to write.
    #[test]
    fn the_model_for_unrecorded_questions_is_local_named_and_beside_recorded_answers() {
        assert_eq!(models(Some("recorded"), None).unrecorded_model(), Ok(None));
        assert_eq!(models(Some("recorded"), Some("ollama:llama3.2")).unrecorded_model(), Ok(Some("ollama:llama3.2")));

        // A hosted model would spend money on a line that reads as a fallback.
        let hosted = models(Some("recorded"), Some("claude-haiku-5-5")).unrecorded_model().unwrap_err();
        assert!(hosted.contains("unrecorded = \"ollama:<name>\"") && hosted.contains("spend money"), "{hosted}");
        // A prefix with no name names no model.
        assert!(models(Some("recorded"), Some("ollama:")).unrecorded_model().is_err());

        // With every question going to the model already, the line has nothing to do.
        for answers in [Some("live"), None] {
            let said = models(answers, Some("ollama:llama3.2")).unrecorded_model().unwrap_err();
            assert!(said.contains("does not answer from recorded answers") && said.contains("answers = \"recorded\""), "{said}");
        }
    }

    /// The key is read from `corvid.toml` as written.
    #[test]
    fn the_key_is_read_from_the_projects_file() {
        let read: ModelsConfig = toml::from_str("answers = \"recorded\"\nunrecorded = \"ollama:llama3.2\"\n").unwrap();
        assert_eq!(read.unrecorded_model(), Ok(Some("ollama:llama3.2")));
        assert!(toml::from_str::<ModelsConfig>("unrecoded = \"ollama:llama3.2\"\n").is_err(), "a misspelt key is refused");
    }
}

#[cfg(test)]
mod python_library_tests {
    use super::{python_library, CorvidConfig, PythonLibrary};
    use std::path::PathBuf;

    /// A built program's Python is declared, never picked: with no
    /// `[python] library`, or no `corvid.toml` at all, the refusal names the
    /// missing line and both of its values.
    #[test]
    fn a_missing_python_library_is_refused_naming_the_line_and_its_values() {
        let without: CorvidConfig = toml::from_str("[llm]\n").unwrap();
        for config in [Some(&without), None] {
            let said = python_library(config).unwrap_err();
            assert!(said.starts_with("Python library required: this program imports Python"), "{said}");
            assert!(said.contains("`library = \"found\"` under `[python]` in `corvid.toml`"), "{said}");
            assert!(said.contains("`library = \"<path>\"`"), "{said}");
        }
        let empty: CorvidConfig = toml::from_str("[python]\nlibrary = \"\"\n").unwrap();
        assert!(python_library(Some(&empty)).unwrap_err().starts_with("`[python] library = \"\"` names no Python"));
    }

    #[test]
    fn a_declared_python_library_is_read_as_written() {
        let found: CorvidConfig = toml::from_str("[python]\nlibrary = \"found\"\n").unwrap();
        assert_eq!(python_library(Some(&found)), Ok(PythonLibrary::Found));
        let path: CorvidConfig = toml::from_str("[python]\nlibrary = \"/opt/python3.12/lib/libpython3.12.so.1.0\"\n").unwrap();
        let library = python_library(Some(&path)).unwrap();
        assert_eq!(library, PythonLibrary::Path(PathBuf::from("/opt/python3.12/lib/libpython3.12.so.1.0")));
        assert_eq!(library.to_string(), "`[python] library = \"/opt/python3.12/lib/libpython3.12.so.1.0\"`");
        assert!(toml::from_str::<CorvidConfig>("[python]\nlibary = \"found\"\n").is_err(), "a misspelt key is refused");
    }

    /// `bundle` names one exact release; anything else, or `bundle` and
    /// `library` together, is refused by name.
    #[test]
    fn a_bundled_python_is_one_exact_version_and_never_beside_a_library() {
        let bundled: CorvidConfig = toml::from_str("[python]\nbundle = \"3.12.8\"\n").unwrap();
        let library = python_library(Some(&bundled)).unwrap();
        assert_eq!(library, PythonLibrary::Bundled("3.12.8".into()));
        assert_eq!(library.to_string(), "`[python] bundle = \"3.12.8\"`");
        for loose in ["3.12", "3", "latest", "3.12.x", "2.7.18", "3.12.8 ", ""] {
            let config: CorvidConfig = toml::from_str(&format!("[python]\nbundle = \"{loose}\"\n")).unwrap();
            let said = python_library(Some(&config)).unwrap_err();
            assert!(said.contains("is not a Python version") && said.contains("`bundle = \"3.12.8\"`"), "{loose}: {said}");
        }
        let both: CorvidConfig = toml::from_str("[python]\nlibrary = \"found\"\nbundle = \"3.12.8\"\n").unwrap();
        let said = python_library(Some(&both)).unwrap_err();
        assert!(said.starts_with("`[python]` declares both `library` and `bundle`; declare one"), "{said}");
        let none: CorvidConfig = toml::from_str("[llm]\n").unwrap();
        assert!(python_library(Some(&none)).unwrap_err().contains("`bundle = \"<version>\"`"), "the missing line names `bundle` too");
    }
}
