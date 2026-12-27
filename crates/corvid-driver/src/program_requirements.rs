//! What a program needs from its environment to run (B43 SH-1a): every
//! variable it reads, with what reads it and when, plus its databases, its
//! `traces:` choice and its sign-in providers.
//!
//! One list, read from the compiled program and its module graph, for
//! every consumer: `corvid ship` plans a deploy from it, `corvid serve`
//! checks it at start, and the generated deploy files list it. Before
//! this, each consumer read its own part, and serve checked encryption
//! keys for the root module only.
//!
//! Some needs live in the IR (secret calls, connector credentials, webhook
//! secrets); others exist only in the parsed declarations (`identity`,
//! `traces:`, a database no table uses), so both are read, for the root
//! module and every imported one.

use std::path::Path;

use corvid_ast::{DatabaseLocation, Decl};
use corvid_ir::{IrCallKind, IrExprKind, IrLiteral};

use crate::table_schema::{declared_databases, DeclaredDatabase};
use crate::Diagnostic;

/// Everything a program needs from its environment.
#[derive(Debug, Clone)]
pub struct ProgramRequirements {
    /// Every environment variable the program reads, each once per reader,
    /// in a stable order.
    pub variables: Vec<RequiredVariable>,
    /// Agents that read a secret whose name is computed at run time, so no
    /// tool can list it. `corvid ship` refuses these.
    pub computed_secret_names: Vec<String>,
    pub databases: Vec<DeclaredDatabase>,
    /// The `traces:` declaration: `None` when the program has none,
    /// `Some(None)` for `traces: none`, `Some(Some(recording))` when it records.
    pub traces: Option<Option<corvid_ast::TraceRecording>>,
    /// The declared connectors, by name. A deploy must state their mode.
    pub connectors: Vec<String>,
    /// The wire names of the declared sign-in providers.
    pub identity_providers: Vec<String>,
    /// Whether the program calls a model, through a prompt or an
    /// `embed()`, so its models' keys, and where their answers come from
    /// (recorded or live), matter to a deploy.
    pub calls_models: bool,
}

/// One environment variable a program reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredVariable {
    pub name: String,
    pub reader: VariableReader,
    pub when: NeededWhen,
}

/// What reads a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VariableReader {
    /// `secret("NAME")` or `secret_read("NAME")` in this agent.
    SecretCall { agent: String },
    /// A connector's declared credential.
    Connector { connector: String },
    /// A `verified` route's signing secret.
    Webhook { route: String },
    /// A database's `encryption: key(secret(...))`.
    DatabaseEncryption { database: String },
    /// An identity block's `encryption: key(secret(...))`, the key its kept
    /// tokens are sealed under (user credentials C3a).
    IdentityEncryption { identity: String },
    /// A database's `location: env(...)`.
    DatabaseLocation { database: String },
    /// The `traces:` block's `location: env(...)`.
    TracesLocation,
    /// A sign-in provider's OAuth client id.
    OAuthClientId { provider: String },
    /// A sign-in provider's OAuth client secret.
    OAuthClientSecret { provider: String },
    /// The address people reach the app at, which a sign-in provider sends
    /// them back to; a server whose provider sign-in can run does not start
    /// without it.
    PublicAddress,
    /// The API key of the hosted provider a declared `model` names, with
    /// `provider:` (embeddings E1b; deploy SH-1d).
    ModelProviderKey { model: String, provider: String },
}

/// When a missing variable is noticed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NeededWhen {
    /// `corvid serve` refuses to start without it.
    AtStart,
    /// When connectors run in `real` mode; serve refuses to start in that mode.
    ConnectorsReal,
    /// At the first operation that uses it.
    AtFirstUse,
    /// At the call that reads it, which receives the absence as a value.
    AtCall,
}

impl std::fmt::Display for VariableReader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SecretCall { agent } => write!(f, "secret read in `{agent}`"),
            Self::Connector { connector } => write!(f, "connector `{connector}`"),
            Self::Webhook { route } => write!(f, "verified route {route}"),
            Self::DatabaseEncryption { database } => write!(f, "database `{database}` encryption key"),
            Self::IdentityEncryption { identity } => write!(f, "identity `{identity}` key for kept tokens"),
            Self::DatabaseLocation { database } => write!(f, "database `{database}` location"),
            Self::TracesLocation => write!(f, "traces location"),
            Self::OAuthClientId { provider } => write!(f, "sign-in provider `{provider}` client id"),
            Self::OAuthClientSecret { provider } => write!(f, "sign-in provider `{provider}` client secret"),
            Self::PublicAddress => write!(f, "the address a sign-in provider sends people back to"),
            Self::ModelProviderKey { model, provider } => write!(f, "model `{model}`'s {provider} key"),
        }
    }
}

impl std::fmt::Display for NeededWhen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::AtStart => "at start",
            Self::ConnectorsReal => "when connectors are real",
            Self::AtFirstUse => "at first use",
            Self::AtCall => "at the call",
        })
    }
}

impl ProgramRequirements {
    /// The variables `corvid serve` must have before it binds.
    pub fn needed_at_start(&self) -> impl Iterator<Item = &RequiredVariable> {
        self.variables.iter().filter(|v| v.when == NeededWhen::AtStart)
    }
}

/// The requirements of the program at `source_path`. The program must
/// compile; its diagnostics are returned otherwise.
pub fn program_requirements(source: &str, source_path: &Path) -> Result<ProgramRequirements, Vec<Diagnostic>> {
    let config = crate::load_corvid_config_for(source_path);
    let ir = crate::compile_to_ir_with_config_at_path(source, source_path, config.as_ref())?;
    let tokens = corvid_syntax::lex(source).map_err(|_| Vec::new())?;
    let (file, _) = corvid_syntax::parse_file(&tokens);
    let (modules, _, _) = crate::modules::resolve_module_graph(&file, source_path, &|_| None);
    let mut loaded: Vec<&corvid_resolve::ResolvedModule> = modules.all_modules.values().collect();
    loaded.sort_by(|a, b| a.path.cmp(&b.path));
    let module_files: Vec<&corvid_ast::File> =
        std::iter::once(&file).chain(loaded.iter().map(|module| module.file.as_ref())).collect();

    let mut variables = Vec::new();
    let mut computed_secret_names = Vec::new();
    let mut calls_models = false;
    corvid_ir::for_each_expr(&ir, &mut |_, expr| {
        if matches!(&expr.kind, IrExprKind::Call { kind: IrCallKind::Prompt { .. } | IrCallKind::Embed { .. } | IrCallKind::TranscribeHosted { .. } | IrCallKind::Speak { .. } | IrCallKind::Draw { .. }, .. }) {
            calls_models = true;
        }
    });

    // Secret reads in code: the name is the first argument when literal.
    corvid_ir::for_each_expr(&ir, &mut |agent, expr| {
        let IrExprKind::Call { kind: IrCallKind::Tool { .. }, callee_name, args } = &expr.kind else { return };
        if callee_name != "secret" && callee_name != "secret_read" {
            return;
        }
        match args.first().map(|arg| &arg.kind) {
            Some(IrExprKind::Literal(IrLiteral::String(name))) => variables.push(RequiredVariable {
                name: name.clone(),
                reader: VariableReader::SecretCall { agent: agent.to_string() },
                when: NeededWhen::AtCall,
            }),
            _ => computed_secret_names.push(agent.to_string()),
        }
    });

    // A declared model names its provider, so the key it needs is known
    // before the app runs. The deploy names the provider's first key
    // variable, the one the runtime reads first, so the deploy files name
    // exactly one variable per key. A model that needs no key (Ollama, a
    // local file) adds nothing, and nor does a program that calls no model.
    if calls_models {
        for model in &ir.models {
            let Some(provider) = model.provider.as_deref().and_then(corvid_runtime::llm::providers::provider_named) else {
                continue;
            };
            if let Some(name) = provider.key_vars.first() {
                variables.push(RequiredVariable {
                    name: (*name).to_string(),
                    reader: VariableReader::ModelProviderKey { model: model.name.clone(), provider: provider.name.to_string() },
                    when: NeededWhen::AtFirstUse,
                });
            }
        }
    }

    for connector in &ir.connectors {
        for name in crate::connector_startup::connector_secret_names(connector) {
            variables.push(RequiredVariable {
                name,
                reader: VariableReader::Connector { connector: connector.name.clone() },
                when: NeededWhen::ConnectorsReal,
            });
        }
    }

    for server in &ir.servers {
        for route in &server.routes {
            if let Some(verified) = &route.verified {
                variables.push(RequiredVariable {
                    name: verified.secret.clone(),
                    reader: VariableReader::Webhook { route: format!("{} {}", route.method.as_str(), route.path) },
                    when: NeededWhen::AtStart,
                });
            }
        }
    }

    let databases = declared_databases(source, source_path)?;
    for database in &databases {
        // The current key and, while rotating, the previous one (K4): both
        // are read at start, so a missing one stops the server by name.
        for secret in database.encryption_key_secret.iter().chain(&database.encryption_previous_secret) {
            variables.push(RequiredVariable {
                name: secret.clone(),
                reader: VariableReader::DatabaseEncryption { database: database.name.clone() },
                when: NeededWhen::AtStart,
            });
        }
        if let DatabaseLocation::Env(name) = &database.location {
            variables.push(RequiredVariable {
                name: name.clone(),
                reader: VariableReader::DatabaseLocation { database: database.name.clone() },
                when: NeededWhen::AtFirstUse,
            });
        }
    }

    let traces = file.decls.iter().find_map(|decl| match decl {
        Decl::Traces(traces) => Some(traces.recording.clone()),
        _ => None,
    });
    if let Some(Some(recording)) = &traces {
        if let Some(DatabaseLocation::Env(name)) = &recording.location {
            variables.push(RequiredVariable {
                name: name.clone(),
                reader: VariableReader::TracesLocation,
                when: NeededWhen::AtStart,
            });
        }
    }

    let mut identity_providers = Vec::new();
    for module_file in &module_files {
        for decl in &module_file.decls {
            let Decl::Identity(identity) = decl else { continue };
            // The key kept tokens are sealed under, and the previous one
            // while rotating: both read at start, so a missing one stops
            // the server by name (user credentials C3a).
            if let Some(encryption) = &identity.encryption {
                for secret in std::iter::once(&encryption.secret).chain(&encryption.previous) {
                    variables.push(RequiredVariable {
                        name: secret.clone(),
                        reader: VariableReader::IdentityEncryption { identity: identity.name.name.clone() },
                        when: NeededWhen::AtStart,
                    });
                }
            }
            for provider in &identity.providers {
                let name = provider.kind.wire_name();
                variables.push(RequiredVariable {
                    name: provider.kind.client_id_var(),
                    reader: VariableReader::OAuthClientId { provider: name.clone() },
                    when: NeededWhen::AtStart,
                });
                variables.push(RequiredVariable {
                    name: provider.kind.client_secret_var(),
                    reader: VariableReader::OAuthClientSecret { provider: name.clone() },
                    when: NeededWhen::AtStart,
                });
                identity_providers.push(name);
            }
            if !identity.providers.is_empty() {
                variables.push(RequiredVariable {
                    name: corvid_runtime::sign_in::public_address::PUBLIC_URL_ENV.to_string(),
                    reader: VariableReader::PublicAddress,
                    when: NeededWhen::AtStart,
                });
            }
        }
    }

    variables.sort_by(|a, b| (a.when, &a.name).cmp(&(b.when, &b.name)));
    variables.dedup();
    computed_secret_names.sort();
    computed_secret_names.dedup();
    identity_providers.sort();
    identity_providers.dedup();
    let connectors = ir.connectors.iter().map(|connector| connector.name.clone()).collect();
    Ok(ProgramRequirements { variables, computed_secret_names, databases, traces, connectors, identity_providers, calls_models })
}
