//! The Corvid Application Contract (Phase 51 slice 51a).
//!
//! A machine-readable description of a Corvid application's PUBLIC
//! surface — routes, public agents and prompts, the types they
//! exchange, and (uniquely) the AI-native capabilities of each:
//! whether it streams, whether its output is `Grounded`, whether its
//! input carries untrusted `Tainted` content, whether it can raise
//! approvals, its confidence floor, and its worst-case cost/latency.
//!
//! This is the sibling of [`crate::emit::emit_abi`]: the ABI
//! descriptor describes the C/cdylib export surface; the application
//! contract describes the HTTP + agent surface a FRONTEND consumes.
//! Both are emitted after resolve + type/effect checking and share
//! the same [`crate::type_description`] type shapes.
//!
//! Slice 51a ships the structural spine. The OpenAPI 3.1 projection
//! (51b), the richer AI-native event/approval metadata (51c), `@ui`
//! hints (51d), and typed-error presentation (51e) layer on top of
//! this model.

use corvid_ast::{Decl, DimensionValue, EffectDecl, File, Refinement, TypeRef};
use corvid_resolve::Resolved;
use corvid_types::{compute_worst_case_cost, effects::EffectRegistry, Checked};
use serde::{Deserialize, Serialize};

/// The full application contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplicationContract {
    /// Contract format version (independent of the compiler version).
    pub contract_version: u32,
    pub compiler_version: String,
    pub generated_at: String,
    pub source_path: String,
    /// Public types the surface exchanges, with their field
    /// refinements projected as value constraints.
    pub types: Vec<ContractType>,
    /// Declared HTTP routes.
    pub routes: Vec<ContractRoute>,
    /// Declared `live` subscriptions (B14): a client subscribes by name
    /// and receives the matching rows, then each committed change.
    /// Empty when the program declares none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub live: Vec<ContractLive>,
    /// Declared `action`s (B10): the operations a person, an assistant
    /// and the program share, each with who may call it from outside.
    /// Empty when the program declares none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ContractAction>,
    /// Public agents (agent invocations, not ordinary REST). An action is
    /// listed under `actions`, not here.
    pub agents: Vec<ContractCallable>,
    /// Public prompts exposed to callers.
    pub prompts: Vec<ContractCallable>,
    /// Declared identity surfaces (slice 51g) — the providers a client
    /// can sign in with and the login-session configuration. Empty
    /// when the program declares no `identity` block.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub identities: Vec<ContractIdentity>,
    /// Declared `connector` surfaces (slice 52g-3d) — the external APIs
    /// this application integrates, the execution modes each is ALLOWED
    /// to run in, and the operations it exposes. This is the static
    /// advertised surface (what the app CAN do); the mode a given
    /// deployment actually SELECTED is recorded in the runtime's
    /// `connector.mode_selected` startup event, not here. Only connectors
    /// that declare `published: yes` are listed; a `published: no`
    /// connector is backend only. Empty when none is published.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connectors: Vec<ContractConnector>,
    /// Each model a prompt can run on, with its prices per million tokens
    /// as exact decimal strings and where they come from (model prices
    /// MP-4b). A served contract carries the deployment's effective prices.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<crate::contract_cost::ContractModel>,
    /// Each `schedule`, in source order (schedules in the contract SC-1):
    /// when it runs and what an outage does to it, for an operations page
    /// and an assistant. Never its arguments, which can name a tenant or a
    /// person. Empty when the program declares none; a contract without it
    /// still reads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schedules: Vec<ContractSchedule>,
    /// Whether a retried action call answers once (RA-1): the header a
    /// caller names an attempt with and how long the server keeps an
    /// answer, so a client sends a key only when the server honors it.
    /// Absent when no server declares `retries answered for:`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retries: Option<ContractRetries>,
    /// What the connector operations send and read. Never serialized:
    /// see [`ConnectorWire`] for why it stays out of every published copy.
    #[serde(skip)]
    pub connector_wire: ConnectorWire,
}

impl ApplicationContract {
    /// The actions that run only as durable runs (durable action runs
    /// DR-1): `corvid serve` keeps their runs durably, and `corvid act
    /// --server` starts them as runs. One rule both read.
    pub fn durable_action_names(&self) -> Vec<String> {
        self.actions
            .iter()
            .filter(|action| action.progress.as_ref().is_some_and(|progress| progress.durable))
            .map(|action| action.callable.name.clone())
            .collect()
    }
}

/// How retried action calls answer once (RA-1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContractRetries {
    /// The request header naming the attempt: `Idempotency-Key`.
    pub header: String,
    /// How long an answer is kept for a retry, in seconds.
    pub kept_seconds: u64,
}

impl ContractRetries {
    /// The header a call to `action` names its attempt with, or `None`
    /// when the action takes no key: one that needs no sign-in, whose
    /// callers cannot be told apart, and one that answers a stream, which
    /// is sent as it is made and not kept to be sent again. Both servers
    /// refuse a key on either, `400`.
    pub fn key_for(&self, action: &ContractAction) -> Option<String> {
        (action.policy.is_some() && !action.callable.capabilities.streaming).then(|| self.header.clone())
    }
}

/// The `retries answered for:` a server declares, as the contract lists it.
fn contract_retries(file: &File) -> Option<ContractRetries> {
    file.decls.iter().find_map(|decl| match decl {
        Decl::Server(server) => server
            .retries_answered
            .as_ref()
            .and_then(|kept| corvid_types::run_retention::retries_answered_millis(kept).ok())
            .map(|ms| ContractRetries { header: "Idempotency-Key".to_string(), kept_seconds: ms / 1000 }),
        _ => None,
    })
}

/// A `schedule` in the contract (schedules in the contract SC-1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContractSchedule {
    /// The id `corvid graph` names it by (`corvid_ast::schedule_ids`).
    pub id: String,
    pub cron: String,
    /// The IANA time zone the cron is read in.
    pub zone: String,
    /// The agent it runs.
    pub runs: String,
    /// The action it runs, when the agent is a declared action, so a page
    /// can link to what an assistant may also call.
    pub action: Option<String>,
    /// What happens to the runs missed while the scheduler was down, as the
    /// source writes it (`corvid_ast::MissedRuns::describe`).
    pub missed: Option<String>,
    /// How many times a failed run is retried before it is dead-lettered.
    pub retries: Option<u32>,
    /// The effects its declaration uses, such as `billing`.
    pub effects: Vec<String>,
}

/// The program's schedules as the contract lists them.
fn contract_schedules(file: &File, resolved: &Resolved, checked: &Checked) -> Vec<ContractSchedule> {
    let schedules: Vec<&corvid_ast::ScheduleDecl> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Schedule(schedule) => Some(schedule),
            _ => None,
        })
        .collect();
    // The actions the contract lists: this file's, an action being an agent
    // declared with `action`. A module's actions are not served, so a
    // schedule of one names no action here.
    let actions: std::collections::HashSet<&str> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Agent(agent) if agent.action.is_some() => Some(agent.name.name.as_str()),
            _ => None,
        })
        .collect();
    schedules
        .iter()
        .zip(corvid_ast::schedule_ids(schedules.iter().copied()))
        .map(|(schedule, id)| ContractSchedule {
            id,
            cron: schedule.cron.clone(),
            zone: schedule.zone.clone(),
            runs: schedule.target.name.clone(),
            // The agent the compiler bound the target to, never the name
            // looked up again.
            action: match corvid_types::scheduled_agent(schedule, resolved, checked) {
                Some(agent @ corvid_types::ScheduledAgent::Local(_)) => {
                    Some(agent.agent_name(resolved)).filter(|name| actions.contains(name.as_str()))
                }
                _ => None,
            },
            missed: schedule.missed.map(corvid_ast::MissedRuns::describe),
            retries: schedule.retries,
            effects: schedule.effect_row.effects.iter().map(|effect| effect.name.name.clone()).collect(),
        })
        .collect()
}

/// A declared `connector` in the contract (slice 52g-3d). Credentials
/// are deliberately absent — only the secret REFERENCE names would ever
/// be knowable, and even those are omitted; the contract advertises the
/// integration surface, never anything credential-shaped.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractConnector {
    pub name: String,
    /// The API root, for a connector that calls one API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// `allowed_hosts` for a connector whose operations take a URL and may
    /// call any host the project's `[http] allow` permits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hosts: Option<String>,
    /// The execution modes this connector is allowed to run in
    /// (`mock`/`replay`/`real`). The deployment selects exactly one at
    /// start; there is no default.
    pub modes: Vec<String>,
    /// The declared `redirects:` policy (`never`, `same_host` or
    /// `allowed_hosts`), so a client or an assistant can see where a
    /// request may be sent next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirects: Option<String>,
    pub operations: Vec<ContractOperation>,
}

/// What a program's connector operations send and read: each
/// operation's body, query and return types, its header names, and the
/// declared types they reach, described as the contract describes its
/// public types.
///
/// It is NOT part of the published contract. `corvid serve` publishes
/// the contract at `/.well-known/corvid` and `/openapi.json`, which
/// clients, generated SDKs and assistants read, and a connector's
/// request and response records are backend detail the source never
/// chose to publish ("nothing is exposed by default"). The field holding
/// this is never serialized, so no output can carry it; the backend's
/// own tooling and tests read it in process, and
/// [`crate::openapi::component_schemas`] turns its types into the same
/// JSON Schema routes get.
#[derive(Debug, Clone, Default)]
pub struct ConnectorWire {
    pub operations: Vec<ConnectorWireOperation>,
    pub types: Vec<ContractType>,
}

/// One connector operation's wire shape; see [`ConnectorWire`].
#[derive(Debug, Clone)]
pub struct ConnectorWireOperation {
    pub connector: String,
    pub operation: String,
    /// The request body's type, named as routes name theirs, and how it
    /// is sent (`json` or `form`).
    pub body_type: Option<String>,
    pub body_encoding: Option<String>,
    /// The record whose fields become the query string.
    pub query_type: Option<String>,
    /// What the operation returns, as declared.
    pub response_type: String,
    /// The request headers its `header` lines set, by name.
    pub headers: Vec<String>,
}

/// One `operation` of a connector in the contract (slice 52g-3d).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractOperation {
    pub name: String,
    pub method: String,
    pub path: String,
    /// The longest one request to this operation may take, in seconds:
    /// its own `timeout:` or the connector's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    /// Whether the operation is `dangerous` (requires an `approve`).
    pub dangerous: bool,
    /// `on status <code> -> Variant` mappings: the HTTP statuses that
    /// become typed error variants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_map: Vec<ContractStatusError>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<ContractProviderProtocol>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractProviderProtocol {
    pub statuses: Vec<String>,
    pub initial: String,
    pub terminal: Vec<String>,
    pub deadline_secs: u64,
    pub deadline_target: String,
    pub idempotency: String,
    pub poll_method: String,
    pub poll_path: String,
    pub interval: ContractProtocolInterval,
    /// The declared resume posture across a protocol change.
    pub on_protocol_change: String,
    /// The fingerprint of this protocol GRAPH. A client holding a contract
    /// can tell whether the protocol it was generated against is still the
    /// one the backend is running.
    pub fingerprint: String,
    pub states: Vec<ContractProtocolState>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractProtocolInterval {
    pub mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractProtocolState {
    pub name: String,
    pub transitions: Vec<ContractProtocolTransition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractProtocolTransition {
    pub status: String,
    pub target: String,
}

/// One `on status <code> -> Variant` mapping in the contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractStatusError {
    pub status: u16,
    pub variant: String,
}

/// Public Corvid guarantee id the contract emitter enforces (slice
/// 51r): `contract.matches_compiled_surface`. The emitted contract
/// describes exactly the checked public surface — private declarations
/// never appear, and every capability derives from the checked
/// signature + composed effect row. Declared as a literal so the
/// `corvid-guarantees` inverse-coverage sentinel finds the enforcement
/// site (`emit_application_contract` filtering on
/// `is_callable_from_outside_file`) wired to the registry row.
#[allow(dead_code)]
pub const GUARANTEE_ID_CONTRACT_FIDELITY: &str = "contract.matches_compiled_surface";

/// An `identity Name:` surface (slice 51g). The SDK and dev console
/// render sign-in buttons from `providers`; `session` documents the
/// login-session posture (all safe-defaults unless a loud opt-out
/// weakened them). This is the login identity — deliberately separate
/// from connector workspace tokens (slice 51j).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractIdentity {
    pub name: String,
    pub providers: Vec<ContractProvider>,
    pub session: ContractSession,
    /// The auth routes the runtime auto-exposes for this identity
    /// (slice 51h): a login + callback per provider, plus logout and
    /// session. Derived — the program does not write them.
    pub auth_routes: Vec<ContractAuthRoute>,
    /// The mandatory OAuth safe-defaults every auth route enforces
    /// (slice 51h). Listed so the contract is explicit about the
    /// guaranteed posture rather than leaving it to documentation.
    pub safeguards: Vec<String>,
    /// Account-linking policy (slice 51i).
    pub linking: ContractLinking,
    /// The longest a person may grant an assistant authority, in seconds
    /// (B11 `delegation: up_to`). Absent: no grant can be issued, and
    /// assistants act only inside the person's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegation_up_to_secs: Option<u64>,
}

/// The account-linking posture surfaced to clients (slice 51i).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractLinking {
    /// Always true — linking runs the explicit-confirmation flow, and
    /// there is no way to disable it.
    pub confirmation_required: bool,
    /// `never` | `verified_domain` — how a same-email account on a
    /// different provider is treated. Never a silent merge.
    pub email_match: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verified_domains: Vec<String>,
}

/// One auto-exposed auth route (slice 51h).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractAuthRoute {
    pub method: String,
    pub path: String,
    /// `login` | `callback` | `logout` | `session`.
    pub purpose: String,
    /// The provider wire-name, for `login` / `callback` routes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
}

/// One configured identity provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractProvider {
    /// `google`/`github`/`microsoft`/`apple`/`discord`/`slack`/`oidc`.
    pub kind: String,
    /// The wire name used in the auth route path (the alias for OIDC).
    pub name: String,
    /// The OIDC discovery URL, for `kind == "oidc"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discovery_url: Option<String>,
    /// The scopes sign-in asks for to keep the person's token (user
    /// credentials C2, `keep_token: scopes(...)`), so a sign-in screen can
    /// explain the consent. Only the declared names: the server builds the
    /// real request from source, and no token or per-person grant detail
    /// is ever part of the contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept_token_scopes: Vec<String>,
    /// Whether the kept token is renewed when it expires (user credentials
    /// C3b, `keep_token: scopes(...), refreshed`), so a settings page can
    /// say the person stays connected. Sign-in then asks for offline access.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_token_refreshed: bool,
}

/// The login-session posture surfaced to clients.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractSession {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime_secs: Option<u64>,
    pub cookie_secure: bool,
    pub cookie_http_only: bool,
    pub same_site: String,
    pub rotate_on_privilege_change: bool,
}

/// The current contract format version. Bumped only on a breaking
/// change to the emitted shape — the same compatibility discipline
/// the ABI descriptor carries.
pub const CONTRACT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractType {
    pub name: String,
    /// Record fields (empty for a sum type).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ContractField>,
    /// Sum-type variants (empty for a record) — name, payload fields,
    /// and per-variant presentation defaults, so a frontend handles
    /// error/state enums EXHAUSTIVELY.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<ContractVariant>,
}

/// One sum-type variant in the contract (slice 51e).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractVariant {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ContractField>,
    /// `@status(code)` — the HTTP status this variant maps to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u64>,
    /// `@ui(...)` presentation defaults (e.g. a user-facing message).
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub ui: std::collections::BTreeMap<String, serde_json::Value>,
}

/// The bounds a `where` refinement gives a field or a parameter, in the
/// JSON-Schema vocabulary (`minimum`/`maximum`, `minLength`/`maxLength`
/// on the wire), so a form, a client and an assistant's tool schema
/// validate from the same declaration. Fields and parameters both carry
/// one, flattened, so their JSON is the same shape.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractBounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minimum: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maximum: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_length: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u64>,
    /// A pattern the text must match: for `not_blank`, one found in any
    /// text that is not blank; for `at_most_places(n)`, the whole shape of
    /// a decimal written with no more than `n` digits after the point,
    /// anchored at both ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    /// The most digits after the point a `Decimal` may be written with,
    /// for `at_most_places(n)`. `pattern` says the same to a reader that
    /// checks text by a pattern; this is the number itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_decimal_places: Option<u8>,
    /// The range of a `Decimal`, each bound as its exact text, as the
    /// value itself travels. Never `minimum` and `maximum`: those are
    /// JSON numbers, which a reader takes through a float, and JSON
    /// Schema applies them to a number, which a `Decimal` on the wire is
    /// not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimal_minimum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimal_maximum: Option<String>,
    /// The author's own words for a value the rule refuses, `else "Order
    /// between 1 and 99"`: what the server tells a person or a model, in
    /// place of the rule's own sentence. The bounds above are unchanged
    /// by them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_message: Option<String>,
}

impl ContractBounds {
    /// The bounds `refinement` states on a slot whose type is named
    /// `type_name` with every alias expanded, or none.
    pub fn of(refinement: Option<&Refinement>, type_name: &str) -> Self {
        // A rule on an `Option<T>` is said of the `T` it holds
        // (`Type::ruled`), so its bounds are `T`'s; the field is published
        // as nullable and not required, as any optional field is.
        let ruled = type_name.strip_prefix("Option<").and_then(|inner| inner.strip_suffix('>')).unwrap_or(type_name);
        // A range on a `Decimal` is a range of decimals however its
        // bounds were written, so whole bounds are never published as an
        // integer's `minimum` on a value that travels as text.
        let on_a_decimal = refinement.filter(|_| ruled == "Decimal").map(Refinement::on_a_decimal);
        let bounds = match on_a_decimal.as_ref().or(refinement) {
            Some(Refinement::Between { min, max, .. }) => Self { minimum: Some(*min), maximum: Some(*max), ..Self::default() },
            Some(Refinement::DecimalBetween { min, max, .. }) => {
                Self { decimal_minimum: Some(min.to_string()), decimal_maximum: Some(max.to_string()), ..Self::default() }
            }
            // The places are part of the shape of the text an amount
            // travels as, which a pattern can say exactly: the one the
            // form's field carries. A range joined to them is published as
            // a range alone is.
            Some(Refinement::AtMostPlaces { places, range, .. }) => Self {
                max_decimal_places: Some(*places),
                pattern: Some(format!("^{}$", corvid_public_json::text_scalar::decimal_pattern(Some(*places)))),
                decimal_minimum: range.map(|range| range.min.to_string()),
                decimal_maximum: range.map(|range| range.max.to_string()),
                ..Self::default()
            },
            Some(Refinement::LenBetween { min, max, .. }) => {
                Self { min_length: Some(*min), max_length: Some(*max), ..Self::default() }
            }
            // Text that is not blank holds a character at least, whatever
            // its length range says, and one that is not white space.
            Some(Refinement::NotBlank { length, .. }) => Self {
                min_length: Some(length.map_or(1, |(min, _)| min.max(1))),
                max_length: length.map(|(_, max)| max),
                pattern: Some(corvid_ast::NOT_BLANK_PATTERN.to_string()),
                ..Self::default()
            },
            // A calc rule states no bounds a schema can carry. The server
            // holds the rule; the contract names it and its message in
            // slice 3 of calc refinements.
            Some(Refinement::Calc(_)) | None => Self::default(),
        };
        // A built-in rule's own words, `else "..."`, published where a
        // person or a model reads the rule. A calc rule's are published
        // with its name, in slice 3 of calc refinements.
        let rule_message = refinement.filter(|rule| rule.calc().is_none()).and_then(Refinement::message).map(str::to_string);
        Self { rule_message, ..bounds }
    }

    /// The rule these bounds state, with its author's words, for a reader
    /// that has the contract and not the program: the starter's form says
    /// and holds it as Corvid's own forms do. `None` for a slot with no
    /// rule, or with one of the program's own, which has no bounds.
    ///
    /// `len_between(0, n) and not_blank` comes back as `len_between(1, n)
    /// and not_blank`, which admits the same text.
    pub fn rule(&self) -> Option<Refinement> {
        let length = self.min_length.zip(self.max_length);
        let rule = match (self.minimum, self.maximum) {
            (Some(min), Some(max)) => Some(Refinement::Between { min, max, message: None }),
            _ if self.pattern.as_deref() == Some(corvid_ast::NOT_BLANK_PATTERN) => Some(Refinement::NotBlank { length, message: None }),
            _ => length.map(|(min, max)| Refinement::LenBetween { min, max, message: None }).or_else(|| self.decimal_rule()),
        };
        rule.map(|rule| rule.with_message(self.rule_message.clone()))
    }

    /// The rule these bounds state on a `Decimal`, when they state one: a
    /// range, a number of places, or both. Read back from the bounds so a
    /// schema says them in the words the server refuses with
    /// (`Refinement::in_words`), which are written in one place.
    pub fn decimal_rule(&self) -> Option<Refinement> {
        let bound = |text: &Option<String>| text.as_deref().and_then(|text| corvid_decimal::Decimal::parse(text).ok());
        let range = bound(&self.decimal_minimum).zip(bound(&self.decimal_maximum));
        match (self.max_decimal_places, range) {
            (Some(places), range) => Some(Refinement::AtMostPlaces { places, range: range.map(|(min, max)| corvid_ast::DecimalRange { min, max }), message: None }),
            (None, Some((min, max))) => Some(Refinement::DecimalBetween { min, max, message: None }),
            (None, None) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractField {
    pub name: String,
    /// JSON-Schema-flavored type name for the field.
    #[serde(rename = "type")]
    pub type_name: String,
    /// Value constraints from a `where` refinement (slice 50j),
    /// projected into the JSON-Schema vocabulary so frontends get
    /// client-side validation for free.
    #[serde(flatten)]
    pub bounds: ContractBounds,
    /// Optional `@ui(...)` presentation hints (slice 51d). A SEPARATE
    /// channel from the constraints above: a frontend may ignore
    /// these display suggestions but never the semantic constraints.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub ui: std::collections::BTreeMap<String, serde_json::Value>,
    /// Upload constraints (slice 51f) when this field is typed
    /// `Upload<Format>`: accepted MIME (format default merged with an
    /// explicit `@upload(mime:)`), max size, and retention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<ContractUpload>,
    /// The field's key in the public JSON form when it differs from its
    /// name (`@json(key:)` or the type's `@json(case:)`, B01). Bodies,
    /// OpenAPI and the generated clients use the key; Corvid code uses
    /// `name`. Read it through [`ContractField::key`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_key: Option<String>,
    /// Words shown to a person for this field. Never used as a key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

impl ContractField {
    /// The key this field has on the wire.
    pub fn key(&self) -> &str {
        self.json_key.as_deref().unwrap_or(&self.name)
    }
}

/// The upload surface of an `Upload<Format>` field (slice 51f). A
/// frontend renders a file picker constrained to `accepted_mime` and
/// `max_bytes`; the server rejects anything outside them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractUpload {
    /// The format tag (`Pdf`, `Image`, ...) from `Upload<Format>`.
    pub format: String,
    /// Accepted MIME types the boundary allows.
    pub accepted_mime: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention_days: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractRoute {
    pub method: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_params: Vec<ContractParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_media_type: Option<String>,
    /// Explicit multipart policy for a direct `Upload<Format>` route
    /// body. Its maximum is source-declared and enforced by the live
    /// boundary; it is never supplied by a runtime constant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<ContractUpload>,
    /// Complete queue/reviewer policy for approval-capable routes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ContractApprovalPolicy>,
    pub response_type: String,
    /// The status a returned `Err` is answered with: `422`, or `409` when
    /// the error is a `Conflict` (`crate::action_status`, the rule both
    /// servers answer from). Absent when the route cannot return one: it
    /// does not answer `json` with a declared `Result`. A case that names
    /// its own status is in `returned_error_status_by_case`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_error_status: Option<u16>,
    /// Each case of the error type that names its own status with
    /// `@status(code)`, by the case's name. Absent when no case names one,
    /// so a program that writes no `@status` has the contract it had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_error_status_by_case: Option<std::collections::BTreeMap<String, u16>>,
    /// Explicit response format for routes declared with a media type such as HTML.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_media_type: Option<String>,
    /// The statuses a route that answers a page gives beside `200`: each
    /// `return status` its body writes, and `303` where it can send the
    /// browser on (`crate::page_answers`). Absent when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_statuses: Vec<u16>,
    /// Permissions the route requires (from its effect row's trust /
    /// dangerous surface). Empty = no approval-requiring effect.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    /// Pagination surface (slice 51f) when the response is
    /// `Page<Item>` / `Stream<Item>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagination: Option<Pagination>,
    /// Auth policy (slice 51h) from a `requires authenticated|role|
    /// permission` clause. Present = the route needs a login session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<ContractRoutePolicy>,
    /// Present on a verified route (verified webhooks, B16): a
    /// provider's signed call, which no browser or assistant can make.
    /// Generated clients, the dev console and assistant discovery leave
    /// such a route out. The secret's name is never published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<ContractWebhook>,
    /// How long a request may run before it is answered `504`, in seconds,
    /// as the source declares it (`timeout:`), so a page can say how long
    /// it may take and a client can wait at least that long. Absent when
    /// the request has no limit or its server declares none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

/// A verified route's scheme, as the contract publishes it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContractWebhook {
    pub scheme: String,
    /// The headers the provider signs with, which a provider's tooling
    /// sends when it tests the route.
    pub signature_headers: Vec<String>,
    /// How old a signed request may be, in seconds; absent for a scheme
    /// that signs no time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within_secs: Option<u64>,
}

impl ContractWebhook {
    fn of(clause: &corvid_ast::WebhookVerification) -> Option<Self> {
        let scheme = corvid_types::webhook::scheme(&clause.scheme.name)?;
        Some(ContractWebhook {
            scheme: scheme.name.to_string(),
            signature_headers: scheme.signature_headers.iter().map(|h| h.to_string()).collect(),
            within_secs: corvid_types::webhook::window_seconds(clause).ok().flatten(),
        })
    }
}

/// A `live` declaration in the contract (B14). A client reaches it by
/// `name`, with `path_params` filling the path, and receives `row_type`
/// rows: a snapshot, then `Added`, `Updated` and `Removed` changes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractLive {
    pub server: String,
    pub name: String,
    pub path: String,
    pub path_params: Vec<ContractParam>,
    pub row_type: String,
    /// Fields identifying one row, in table declaration order.
    pub key_fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<ContractRoutePolicy>,
}

/// An `action` in the contract (B10): its input and result as any
/// callable's, and who may call it from outside the program. `policy`
/// absent means the source wrote `requires anyone`; an action always
/// declares its callers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractAction {
    #[serde(flatten)]
    pub callable: ContractCallable,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<ContractRoutePolicy>,
    /// The declared type that is the action's whole input, when it takes
    /// one parameter of a declared type. Otherwise the input is an object
    /// with one field per parameter. See `corvid_types::action_input`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_type: Option<String>,
    /// The status a returned `Err` is answered with: `422`, or `409` when
    /// the error is a `Conflict` (`crate::action_status`, the rule both
    /// servers answer from). Absent when the action declares no `Result`.
    /// A case that names its own status is in
    /// `returned_error_status_by_case`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_error_status: Option<u16>,
    /// Each case of the error type that names its own status with
    /// `@status(code)`, by the case's name. Absent when no case names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_error_status_by_case: Option<std::collections::BTreeMap<String, u16>>,
    /// Who decides an `approve` the action reaches: a call may answer
    /// `202` with an approval to poll.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<ContractApprovalPolicy>,
    /// Whether an authorized assistant is offered the action, and how.
    /// Absent: people only, and no assistant is told it exists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assistants: Option<ContractAssistants>,
    /// How a caller follows a run of the action live (live fan-out progress
    /// FP-2): present for every action that requires a sign-in, since a run
    /// is bound to the person who starts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<ContractActionProgress>,
    /// `@retired("…")` (retired declarations RD-2): the action still works,
    /// and this says why it is retired and what to use instead, for a page
    /// to show, a client to mark deprecated and an assistant to read.
    /// A reason, not a replacement's name, since moving off an action can
    /// mean a query or several calls (frontend's choice, review item 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<String>,
    /// The header a call names its attempt with, `Idempotency-Key`, when a
    /// retried call of this action is answered once (RA-1). Absent when it
    /// takes no key: the server declares no `retries answered for:`, the
    /// action needs no sign-in (its callers cannot be told apart), or it
    /// answers a stream (sent as it is made, never kept). A key sent where
    /// this is absent is refused, `400`. See [`ContractRetries::key_for`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_key: Option<String>,
    /// How long a request may run before it is answered `504`, in seconds,
    /// as the source declares it (`timeout:`), so a page can say how long
    /// it may take and a client can wait at least that long. Absent when
    /// the request has no limit or its server declares none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

/// How a caller follows a run of an action:the `Prefer` token that asks
/// for a run receipt, and the status and progress URLs, with `{run}` for the
/// receipt's run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContractActionProgress {
    pub prefer: String,
    pub status: String,
    pub stream: String,
    /// Where the person who started a run cancels it (cancel a run CR-1).
    #[serde(default)]
    pub cancel: String,
    /// The action can reach a `with batch` prompt, so it runs as a durable
    /// job (durable action runs DR-1): a caller must ask for a run receipt
    /// on its first POST, and a plain POST is `409 respond_async_required`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub durable: bool,
}

impl ContractActionProgress {
    /// The one way `corvid serve` offers it.
    pub fn served() -> Self {
        Self {
            prefer: "respond-async".into(),
            status: "/runs/{run}".into(),
            stream: "/runs/{run}/progress".into(),
            cancel: "/runs/{run}/cancel".into(),
            durable: false,
        }
    }
}

/// An action's `assistants:` line as the contract carries it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractAssistants {
    /// `confirm`: each call waits for the person the assistant acts for.
    pub mode: String,
    /// What an assistant reads to decide whether to call the action.
    pub description: String,
}

impl ContractAction {
    /// The endpoint every outside caller posts the input to.
    pub fn path(&self) -> String {
        format!("{ACTIONS_PATH}{}", self.callable.name)
    }
}

pub use corvid_types::action_input::ACTIONS_PATH;

/// A route's authentication/authorization policy (slice 51h).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractRoutePolicy {
    pub authenticated: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractApprovalPolicy {
    pub role: String,
    pub risk: String,
    pub data: String,
    pub expires_ms: u64,
    /// Exact (exact money XM-3b): a JSON number where the number reads
    /// back exactly, as every written amount does, decimal text otherwise.
    #[serde(with = "corvid_decimal::json_number")]
    pub max_cost_usd: corvid_decimal::Decimal,
    pub irreversible: bool,
}

impl ContractApprovalPolicy {
    /// A route's or an action's `@approval(...)`, as the contract carries it.
    pub fn of(policy: &corvid_ast::ApprovalSpec) -> Self {
        Self {
            role: policy.role.clone(),
            risk: policy.risk.clone(),
            data: policy.data.clone(),
            expires_ms: policy.expires_ms,
            max_cost_usd: policy.max_cost_usd,
            irreversible: policy.irreversible,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractParam {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    /// The parameter's `where` refinement, as a field's is published.
    #[serde(flatten)]
    pub bounds: ContractBounds,
}

/// A public agent or prompt, with its AI-native capabilities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContractCallable {
    pub name: String,
    pub inputs: Vec<ContractParam>,
    pub output_type: String,
    pub capabilities: Capabilities,
}

/// What a frontend must know to invoke a callable correctly — the
/// information ordinary API specs cannot express.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Capabilities {
    /// Output is a `Stream<T>` — the client consumes SSE events, not
    /// a single response.
    pub streaming: bool,
    /// Output is `Grounded<T>` — carries citation sources.
    pub grounded: bool,
    /// An input is `Tainted<T>` — the callee reads untrusted content
    /// (slice 50i); the frontend should treat inputs accordingly.
    pub tainted_input: bool,
    /// The callee (transitively) reaches an approval-requiring call,
    /// so an `approval_required` event is possible mid-invocation.
    pub approvals_possible: bool,
    /// Confidence floor, when the callee is confidence-gated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence_min: Option<f64>,
    /// The most the callee's model calls can cost, or why that is not
    /// known (model prices MP-4b): the compiler's token and call bounds,
    /// priced with the contract's `models`. It replaces `max_cost_usd`,
    /// which read only the callee's own effect row and so understated it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<crate::contract_cost::ContractCost>,
    /// The callee's `@budget`, the cap a run is stopped at, as an exact
    /// decimal string: a separate value from `cost`, the bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_usd: Option<String>,
    /// Latency class from the composed effect row (`fast`/`medium`/
    /// `slow`), when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latency_class: Option<String>,
    /// Pagination surface (slice 51f) when the output is `Page<Item>`
    /// (cursor) or `Stream<Item>` (stream). A generic paginated hook
    /// reads this to drive "load more" / consume-to-end uniformly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagination: Option<Pagination>,
}

/// How a callable's output is paginated (slice 51f).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pagination {
    pub style: PaginationStyle,
    /// The element type inside the page/stream.
    pub item_type: String,
    /// The query parameter that carries the opaque cursor
    /// (`cursor` for cursor pagination; absent for streams).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor_param: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaginationStyle {
    /// `Page<Item>` — opaque forward cursor, one page per request.
    Cursor,
    /// `Stream<Item>` — an SSE/element stream consumed to completion.
    Stream,
}

/// Options threaded from the caller (compiler version, timestamp).
pub struct ContractOptions<'a> {
    pub source_path: &'a str,
    pub compiler_version: &'a str,
    pub generated_at: &'a str,
    /// The prices the cost bounds use: the deployment's, when `corvid serve`
    /// publishes; `None` prices with the source's declared prices.
    pub pricing: Option<&'a crate::contract_cost::ContractPricing>,
    /// The program's imported modules, so a call into one is costed there;
    /// without them such a call's cost is unknown, never free.
    pub cost_imports: Option<&'a corvid_types::CostImports<'a>>,
}

/// Emit the application contract from the checked program.
pub fn emit_application_contract(
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    registry: &EffectRegistry,
    opts: &ContractOptions<'_>,
) -> ApplicationContract {
    emit_application_contract_and_plan(file, resolved, checked, registry, opts).0
}

/// [`emit_application_contract`], with what priced it: a built server
/// carries the plan, so its program prices the contract again with its
/// runtime's prices when it starts (`contract_cost::reprice`).
pub fn emit_application_contract_and_plan(
    file: &File,
    resolved: &Resolved,
    checked: &Checked,
    registry: &EffectRegistry,
    opts: &ContractOptions<'_>,
) -> (ApplicationContract, crate::contract_cost::ContractPlan) {
    let names = ContractTypes::new(file, resolved, checked);
    // An alias names no type of its own: every use of it is advertised
    // as the type it stands for.
    let types = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Type(t) if t.visibility.is_callable_from_outside_file() && t.alias.is_none() => {
                Some(contract_type(t, &names))
            }
            _ => None,
        })
        .chain(builtin_segment(checked))
        .chain(builtin_text_chunk(checked))
        .chain(builtin_refused(checked))
        .chain(builtin_failure(checked))
        .chain(model_outputs(checked))
        .collect();
    let connector_wire = connector_wire(file, &names);

    let routes = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Server(server) => Some(server),
            _ => None,
        })
        .flat_map(|server| server.routes.iter().filter(|route| !route.is_live()).map(|route| {
            let page_statuses = crate::page_answers::statuses(route, file, resolved, checked);
            ContractRoute { page_statuses, ..contract_route(server, route, &names) }
        }))
        .collect();
    let tables: std::collections::HashMap<_, _> = file.decls.iter().filter_map(|decl| match decl {
        Decl::Table(table) => Some((table.name().name.as_str(), table)),
        _ => None,
    }).collect();
    let live = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Server(server) => Some(server),
            _ => None,
        })
        .flat_map(|server| server.routes.iter().map(move |route| (server, route)))
        .filter_map(|(server, route)| {
            let row = names.name(route.response.live_row()?);
            let table = tables[row.as_str()];
            Some(ContractLive {
                server: server.name.name.clone(),
                name: route.live_name()?.into(),
                path: route.path.clone(),
                path_params: contract_path_params(route, &names),
                row_type: row,
                key_fields: table.keys.iter().map(|key| key.name.clone()).collect(),
                policy: route_policy(route),
            })
        })
        .collect();

    // `compute_worst_case_cost` is available for a tighter
    // per-body bound; the contract advertises the callable's
    // COMPOSED EFFECT-ROW surface (what a frontend should budget for),
    // which composes downstream effects through the call graph.
    let _ = (resolved, compute_worst_case_cost);

    let mut agents: Vec<ContractCallable> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            // A public agent whose signature holds a `Secret` is
            // server-only: no client could supply or receive one.
            Decl::Agent(a)
                if a.action.is_none()
                    && a.visibility.is_callable_from_outside_file()
                    && !signature_holds_secret(&a.params, &a.return_ty, checked) =>
            {
                Some(
                contract_callable(
                    &a.name.name,
                    &a.params,
                    &a.return_ty,
                    &a.effect_row,
                    registry,
                    &names,
                ),
                )
            }
            _ => None,
        })
        .collect();

    // An action is reachable from outside by declaration, whatever its
    // visibility, so every one is listed. Every server answers it, so it
    // runs under the limit they declare, unless it declares its own.
    let servers: Vec<&corvid_ast::ServerDecl> = file.decls.iter().filter_map(|decl| match decl {
        Decl::Server(server) => Some(server),
        _ => None,
    }).collect();
    let mut actions: Vec<ContractAction> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Agent(a) => a.action.as_ref().map(|spec| {
                // The caller is filled from the session, so it is not input.
                let inputs: Vec<(corvid_ast::Param, &corvid_types::Type)> = a
                    .params
                    .iter()
                    .filter_map(|p| checked.type_refs.get(&p.ty.span()).map(|ty| (p.clone(), ty)))
                    .filter(|(_, ty)| !corvid_types::action_input::is_caller(ty))
                    .collect();
                let whole = corvid_types::action_input::whole_input_type(inputs.iter().map(|(_, ty)| *ty)).is_some();
                let params: Vec<corvid_ast::Param> = inputs.iter().map(|(p, _)| p.clone()).collect();
                let error_status = names.returned_error_status(&a.return_ty);
                ContractAction {
                    callable: contract_callable(&a.name.name, &params, &a.return_ty, &a.effect_row, registry, &names),
                    policy: contract_policy(&spec.policy),
                    input_type: whole.then(|| names.name(&params[0].ty)),
                    returned_error_status: error_status.as_ref().map(|answered| answered.status),
                    returned_error_status_by_case: by_case(error_status),
                    approval: spec.approval.as_ref().map(ContractApprovalPolicy::of),
                    assistants: spec.assistants.as_ref().map(|line| ContractAssistants {
                        mode: line.mode.as_str().into(),
                        description: line.description.clone(),
                    }),
                    progress: contract_policy(&spec.policy).is_some().then(ContractActionProgress::served),
                    retired: a.retired.as_ref().map(|retired| retired.reason.clone()),
                    retry_key: None,
                    timeout_secs: corvid_ast::RequestLimit::for_action(servers.iter().map(|server| server.timeout.as_ref()), spec.timeout.as_ref())
                        .and_then(corvid_ast::RequestLimit::seconds),
                }
            }),
            _ => None,
        })
        .collect();

    let mut prompts: Vec<ContractCallable> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Prompt(p) if p.visibility.is_callable_from_outside_file() => Some(
                contract_callable(
                    &p.name.name,
                    &p.params,
                    &p.return_ty,
                    &p.effect_row,
                    registry,
                    &names,
                ),
            ),
            _ => None,
        })
        .collect();

    let identities = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Identity(i) => Some(contract_identity(i)),
            _ => None,
        })
        .collect();

    let connectors = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            // Only a connector that declares `published: yes` is listed;
            // the private wire description below keeps every connector.
            Decl::Connector(c) if c.published == Some(true) => Some(contract_connector(c)),
            _ => None,
        })
        .collect();

    // Each callable's model-cost bound and budget (model prices MP-4b),
    // priced with the given prices, else the declared ones. The caller
    // measures the reply schemas from the program's own IR (the driver
    // does, lowering with its modules); unmeasured, a structured reply's
    // bound is unknown.
    let pricing = opts.pricing.cloned().unwrap_or_else(|| crate::contract_cost::ContractPricing::declared(file, opts.cost_imports));
    let costs = CallableCosts { file, resolved, checked, registry, imports: opts.cost_imports };
    let mut plans = std::collections::BTreeMap::new();
    for agent in &mut agents {
        costs.fill(agent, &mut plans);
    }
    for action in &mut actions {
        // A durable action is marked even when it runs without a sign-in,
        // which `corvid serve` then refuses to start with, by name: a
        // durable run is bound to the person who starts it.
        if costs.fill(&mut action.callable, &mut plans) {
            action.progress.get_or_insert_with(ContractActionProgress::served).durable = true;
        }
    }
    for prompt in &mut prompts {
        costs.fill(prompt, &mut plans);
    }
    let retries = contract_retries(file);
    if let Some(retries) = &retries {
        for action in &mut actions {
            action.retry_key = retries.key_for(action);
        }
    }

    let mut contract = ApplicationContract {
        contract_version: CONTRACT_VERSION,
        compiler_version: opts.compiler_version.to_string(),
        generated_at: opts.generated_at.to_string(),
        source_path: opts.source_path.to_string(),
        types,
        routes,
        live,
        actions,
        agents,
        prompts,
        identities,
        connectors,
        models: Vec::new(),
        schedules: contract_schedules(file, resolved, checked),
        retries,
        connector_wire,
    };
    // The costs and the models are set where a server sets them when it
    // prices the contract itself, so the two cannot differ.
    crate::contract_cost::reprice(&mut contract, &plans, &pricing);
    (contract, crate::contract_cost::ContractPlan { pricing, costs: plans })
}

/// What fills a callable's cost bound and budget.
struct CallableCosts<'a> {
    file: &'a File,
    resolved: &'a Resolved,
    checked: &'a Checked,
    registry: &'a EffectRegistry,
    imports: Option<&'a corvid_types::CostImports<'a>>,
}

impl CallableCosts<'_> {
    /// The callable's bound, from the cost analysis an agent's `@budget` is
    /// checked with, and its `@budget`. Whether it can reach a `with batch`
    /// prompt, read from the same analysis.
    /// The plan it is priced with goes in `plans`, by name.
    fn fill(&self, callable: &mut ContractCallable, plans: &mut std::collections::BTreeMap<String, corvid_types::effects::CostPlan>) -> bool {
        let name = callable.name.as_str();
        let decl = self.file.decls.iter().find_map(|decl| match decl {
            Decl::Agent(agent) if agent.name.name == name => Some(Ok(agent)),
            Decl::Prompt(prompt) if prompt.name.name == name => Some(Err(prompt)),
            _ => None,
        });
        match decl {
            Some(Ok(agent)) => {
                let estimate = corvid_types::compute_worst_case_cost_with_types(
                    self.file,
                    self.resolved,
                    self.registry,
                    name,
                    &self.checked.types,
                    &self.checked.method_calls,
                    self.imports,
                );
                let reaches_batch = estimate.as_ref().is_some_and(|estimate| estimate.tree.reaches_batch());
                if let Some(estimate) = &estimate {
                    plans.insert(name.to_string(), corvid_types::effects::CostPlan::of(estimate));
                }
                callable.capabilities.budget_usd = agent
                    .constraints
                    .iter()
                    .filter(|constraint| corvid_types::effects::canonical_dimension_name(&constraint.dimension.name) == "cost")
                    .filter_map(corvid_types::effects::numeric_constraint_value)
                    .min()
                    .map(|budget| budget.to_string());
                reaches_batch
            }
            Some(Err(prompt)) => {
                let estimate = corvid_types::effects::compute_prompt_cost(prompt, self.registry, self.file, self.imports);
                plans.insert(name.to_string(), corvid_types::effects::CostPlan::of(&estimate));
                prompt.stream.batch.is_some()
            }
            None => false,
        }
    }
}

/// Project a declared `connector` into its contract surface (slice
/// 52g-3d). Credentials never appear — the contract advertises the
/// integration, not anything credential-shaped.
fn contract_connector(c: &corvid_ast::ConnectorDecl) -> ContractConnector {
    ContractConnector {
        name: c.name.name.clone(),
        base_url: c.base_url.clone(),
        hosts: c.base_url.is_none().then(|| "allowed_hosts".to_string()),
        modes: c.modes.iter().map(|m| m.as_str().to_string()).collect(),
        redirects: c.redirects.map(|policy| policy.as_str().to_string()),
        operations: c
            .operations
            .iter()
            .map(|op| ContractOperation {
                name: op.name.name.clone(),
                method: op.method.as_str().to_string(),
                path: op.path.clone(),
                timeout_secs: c.operation_timeout_secs(op),
                effects: op
                    .effect_row
                    .effects
                    .iter()
                    .map(|e| e.name.name.clone())
                    .collect(),
                dangerous: matches!(op.effect, corvid_ast::Effect::Dangerous),
                error_map: op
                    .error_map
                    .iter()
                    .map(|m| ContractStatusError {
                        status: m.status,
                        variant: m.variant.name.clone(),
                    })
                    .collect(),
                protocol: op.protocol.as_ref().map(contract_provider_protocol),
            })
            .collect(),
    }
}

/// The declared type of an operation parameter, named as routes name
/// their types.
fn param_type_name(op: &corvid_ast::OperationDecl, param: &str, names: &ContractTypes<'_>) -> Option<String> {
    op.params.iter().find(|p| p.name.name == param).map(|p| names.name(&p.ty))
}

/// The names of the declared types a connector sends or reads: its
/// operations' body, query and return types and every type their fields
/// reach.
fn connector_type_names(file: &File) -> std::collections::BTreeSet<String> {
    let decls: std::collections::HashMap<&str, &corvid_ast::TypeDecl> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Type(t) => Some((t.name.name.as_str(), t)),
            _ => None,
        })
        .collect();
    let mut pending: Vec<&TypeRef> = Vec::new();
    for decl in &file.decls {
        let Decl::Connector(connector) = decl else { continue };
        for op in &connector.operations {
            pending.push(&op.return_ty);
            let sent = op.body.iter().map(|b| &b.param.name).chain(op.query.iter().map(|q| &q.name));
            for name in sent {
                if let Some(param) = op.params.iter().find(|p| &p.name.name == name) {
                    pending.push(&param.ty);
                }
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    while let Some(ty) = pending.pop() {
        match ty {
            TypeRef::Named { name, .. } => {
                if let Some(decl) = decls.get(name.name.as_str()) {
                    if let Some(target) = &decl.alias {
                        // An alias is advertised as the type it stands
                        // for, so that type is what the connector sends.
                        pending.push(target);
                    } else if seen.insert(name.name.clone()) {
                        pending.extend(decl.fields.iter().map(|f| &f.ty));
                        pending.extend(decl.variants.iter().flat_map(|v| v.fields.iter().map(|f| &f.ty)));
                    }
                }
            }
            TypeRef::Generic { args, .. } => pending.extend(args.iter()),
            _ => {}
        }
    }
    seen
}

/// What each connector operation sends and reads, for the backend's own
/// tooling, never for a client. [`ConnectorWire`] explains why it is
/// kept apart from the published contract.
fn connector_wire(file: &File, names: &ContractTypes<'_>) -> ConnectorWire {
    let sent = connector_type_names(file);
    let types = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Type(t) if sent.contains(&t.name.name) => Some(contract_type(t, names)),
            _ => None,
        })
        .collect();
    let operations = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Connector(c) => Some(c),
            _ => None,
        })
        .flat_map(|c| {
            c.operations.iter().map(move |op| ConnectorWireOperation {
                connector: c.name.name.clone(),
                operation: op.name.name.clone(),
                body_type: op.body.as_ref().and_then(|b| param_type_name(op, &b.param.name, names)),
                body_encoding: op.body.as_ref().map(|b| {
                    let raw = op.params.iter().any(|p| {
                        p.name.name == b.param.name && {
                            let name = type_ref_name(&p.ty);
                            name == "Bytes" || name.starts_with("Upload<")
                        }
                    });
                    match b.encoding {
                        corvid_ast::BodyEncoding::Json if raw => "raw",
                        corvid_ast::BodyEncoding::Json => "json",
                        corvid_ast::BodyEncoding::Form => "form",
                        corvid_ast::BodyEncoding::Multipart => "multipart",
                    }
                    .to_string()
                }),
                query_type: op.query.as_ref().and_then(|q| param_type_name(op, &q.name, names)),
                response_type: names.name(&op.return_ty),
                headers: op.headers.iter().map(|h| h.name.clone()).collect(),
            })
        })
        .collect();
    ConnectorWire { operations, types }
}

fn contract_provider_protocol(protocol: &corvid_ast::ProviderProtocolDecl) -> ContractProviderProtocol {
    let interval = match protocol.interval {
        corvid_ast::ProtocolPollInterval::FixedSeconds(seconds) => ContractProtocolInterval {
            mode: "fixed".into(),
            seconds: Some(seconds),
        },
        corvid_ast::ProtocolPollInterval::Adaptive => ContractProtocolInterval {
            mode: "adaptive".into(),
            seconds: None,
        },
    };
    ContractProviderProtocol {
        statuses: protocol.statuses.iter().map(|s| s.name.clone()).collect(),
        initial: protocol.initial.name.clone(),
        terminal: protocol.terminal.iter().map(|s| s.name.clone()).collect(),
        deadline_secs: protocol.deadline_secs,
        deadline_target: protocol.deadline_target.name.clone(),
        // The transport is part of the advertised surface: a client
        // driving this operation needs to know the submit carries an
        // idempotency key, and which header it travels in.
        idempotency: format!(
            "intent via {}",
            protocol.idempotency.transport.describe()
        ),
        poll_method: protocol.poll.method.as_str().into(),
        poll_path: protocol.poll.path.clone(),
        interval,
        on_protocol_change: protocol.on_protocol_change.as_str().into(),
        fingerprint: protocol.fingerprint(),
        states: protocol.states.iter().map(|state| ContractProtocolState {
            name: state.name.name.clone(),
            transitions: state.transitions.iter().map(|transition| ContractProtocolTransition {
                status: transition.status.name.clone(),
                target: transition.target.name.clone(),
            }).collect(),
        }).collect(),
    }
}

fn contract_identity(decl: &corvid_ast::IdentityDecl) -> ContractIdentity {
    use corvid_ast::ProviderKind;
    let providers = decl
        .providers
        .iter()
        .map(|p| {
            let kept_token_scopes = p.keep_token.as_ref().map(|keep| keep.scopes.clone()).unwrap_or_default();
            let kept_token_refreshed = p.keep_token.as_ref().is_some_and(|keep| keep.refreshed);
            match &p.kind {
                ProviderKind::Oidc { discovery_url, alias } => ContractProvider {
                    kind: "oidc".into(),
                    name: alias.name.clone(),
                    discovery_url: Some(discovery_url.clone()),
                    kept_token_scopes,
                    kept_token_refreshed,
                },
                other => ContractProvider {
                    kind: other.wire_name(),
                    name: other.wire_name(),
                    discovery_url: None,
                    kept_token_scopes,
                    kept_token_refreshed,
                },
            }
        })
        .collect();
    let session = decl.session.clone().unwrap_or_default();

    // Auto-exposed auth routes (slice 51h): login + callback per
    // provider, plus a shared logout and session endpoint.
    let mut auth_routes = Vec::new();
    for p in &decl.providers {
        let provider = p.kind.wire_name();
        auth_routes.push(ContractAuthRoute {
            method: "GET".into(),
            path: format!("/auth/{provider}/login"),
            purpose: "login".into(),
            provider: Some(provider.clone()),
        });
        auth_routes.push(ContractAuthRoute {
            method: "GET".into(),
            path: format!("/auth/{provider}/callback"),
            purpose: "callback".into(),
            provider: Some(provider),
        });
    }
    auth_routes.push(ContractAuthRoute {
        method: "POST".into(),
        path: "/auth/logout".into(),
        purpose: "logout".into(),
        provider: None,
    });
    auth_routes.push(ContractAuthRoute {
        method: "GET".into(),
        path: "/auth/session".into(),
        purpose: "session".into(),
        provider: None,
    });

    // Account-linking routes (slice 51i): start a link to another
    // provider, then confirm ownership. Derived from the providers.
    for p in &decl.providers {
        let provider = p.kind.wire_name();
        auth_routes.push(ContractAuthRoute {
            method: "POST".into(),
            path: format!("/auth/link/{provider}/start"),
            purpose: "link_start".into(),
            provider: Some(provider),
        });
    }
    auth_routes.push(ContractAuthRoute {
        method: "POST".into(),
        path: "/auth/link/confirm".into(),
        purpose: "link_confirm".into(),
        provider: None,
    });

    let linking = decl.linking.clone().unwrap_or_default();

    ContractIdentity {
        name: decl.name.name.clone(),
        providers,
        session: ContractSession {
            lifetime_secs: session.lifetime_secs,
            cookie_secure: session.cookie.secure,
            cookie_http_only: session.cookie.http_only,
            same_site: session.cookie.same_site.wire_name().to_string(),
            rotate_on_privilege_change: session.rotate_on_privilege_change,
        },
        auth_routes,
        safeguards: mandatory_auth_safeguards(),
        // The checker refused a cap outside the bounds, so this is the
        // cap the grant endpoint enforces.
        delegation_up_to_secs: decl.delegation.as_ref().and_then(|policy| corvid_types::delegation::cap_seconds(policy).ok()),
        linking: ContractLinking {
            confirmation_required: true,
            email_match: linking.email_match.wire_name().to_string(),
            verified_domains: linking.verified_domains.clone(),
        },
    }
}

/// The OAuth safe-defaults every auto-exposed auth route enforces
/// (slice 51h). Named in the contract so the guaranteed posture is
/// explicit and machine-readable, not just documented.
fn mandatory_auth_safeguards() -> Vec<String> {
    [
        "authorization_code_with_pkce",
        "signed_expiring_state",
        "oidc_nonce",
        "exact_redirect_uri_allowlist",
        "jwks_signature_verification",
        "iss_aud_exp_nbf_validation",
        "secure_http_only_cookies",
        "session_rotation_on_privilege_change",
        "csrf_double_submit",
        "refresh_token_rotation",
        "encrypted_provider_tokens",
        "token_revocation",
        "redacted_auth_logs",
        "minimal_scopes",
        // Account-linking guarantees (slice 51i).
        "explicit_link_confirmation",
        "no_silent_email_merge",
        "link_ownership_proof",
        "link_audit_trail",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// A public type's contract entry. A field that holds a `Secret` never
/// leaves the server, so the contract, and every client and SDK
/// generated from it, has no such field.
/// The compiler-known `Segment`, when the program uses it, described as a
/// record from the field list the checker types it by: a page, a route
/// stream and an assistant see one shape, and `text` says it is
/// `Tainted`, so a frontend shows it as a machine transcript. A program's
/// own type named `Segment` resolves to that type instead, so it is not
/// counted.
fn builtin_segment(checked: &Checked) -> Option<ContractType> {
    builtin_record(checked, "Segment", corvid_types::Type::Segment, &corvid_types::segment_fields())
}

/// The compiler-known `TextChunk` (embeddings E4b), when the program uses
/// it, described from the field list the checker types it by.
fn builtin_text_chunk(checked: &Checked) -> Option<ContractType> {
    builtin_record(checked, "TextChunk", corvid_types::Type::TextChunk, &corvid_types::text_chunk_fields())
}

/// The compiler-known `Refused` (`Type.field.check(value)`), when the
/// program writes it, described from the field list the checker types it
/// by. A program's own type named `Refused` resolves to that type
/// instead, so it is not counted.
fn builtin_refused(checked: &Checked) -> Option<ContractType> {
    builtin_record(checked, "Refused", corvid_types::Type::Refused, &corvid_types::refused_fields())
}

/// The compiler-known `Failure` a `try ... else failure -> ...` fallback
/// reads, and its `FailureKind`, when the program writes either type
/// (failure values FV-3): a route that answers with a failure, a page and
/// an assistant see one shape, and a client renders a notice for each
/// kind exhaustively. A program's own type of either name resolves to
/// that type instead, so it is not counted.
fn builtin_failure(checked: &Checked) -> Vec<ContractType> {
    let used = |ty: corvid_types::Type| checked.type_refs.values().any(|found| found.mentions(&|inner| *inner == ty));
    if !used(corvid_types::Type::Failure) && !used(corvid_types::Type::FailureKind) {
        return Vec::new();
    }
    let record = ContractType {
        name: "Failure".to_string(),
        fields: corvid_types::failure_fields().iter().map(|(name, ty)| builtin_field(name, ty)).collect(),
        variants: Vec::new(),
    };
    let kind = ContractType {
        name: "FailureKind".to_string(),
        fields: Vec::new(),
        variants: corvid_ast::FailureKind::ALL
            .iter()
            .map(|kind| ContractVariant { name: kind.name().to_string(), fields: Vec::new(), status: None, ui: Default::default() })
            .collect(),
    };
    vec![record, kind]
}

/// One field of a compiler-known record, as the contract states it.
fn builtin_field(name: &str, ty: &corvid_types::Type) -> ContractField {
    ContractField {
        label: None,
        json_key: None,
        name: name.to_string(),
        type_name: ty.display_name(),
        bounds: ContractBounds::default(),
        ui: Default::default(),
        upload: None,
    }
}

/// A compiler-known record the program uses, as a contract type with the
/// fields the checker types it by.
fn builtin_record(checked: &Checked, name: &str, ty: corvid_types::Type, fields: &[(&str, corvid_types::Type)]) -> Option<ContractType> {
    let used = checked.type_refs.values().any(|found| found.mentions(&|inner| *inner == ty));
    used.then(|| ContractType {
        name: name.to_string(),
        fields: fields.iter().map(|(name, ty)| builtin_field(name, ty)).collect(),
        variants: Vec::new(),
    })
}

/// Each `model.Outputs` the program writes (Native model inference N6),
/// described as a record with a field per output, each a tensor, in the
/// file's order, so a page reads the shape a route returns.
fn model_outputs(checked: &Checked) -> Vec<ContractType> {
    let found = std::cell::RefCell::new(std::collections::BTreeMap::new());
    for ty in checked.type_refs.values() {
        ty.mentions(&|ty| {
            if let corvid_types::Type::ModelOutputs(outputs) = ty {
                found.borrow_mut().entry(outputs.type_name()).or_insert_with(|| outputs.clone());
            }
            false
        });
    }
    found
        .into_inner()
        .into_iter()
        .map(|(name, outputs)| ContractType {
            name,
            fields: outputs
                .fields
                .iter()
                .map(|(name, ty)| ContractField {
                    label: None,
                    json_key: None,
                    name: name.clone(),
                    type_name: ty.display_name(),
                    bounds: ContractBounds::default(),
                    ui: Default::default(),
                    upload: None,
                })
                .collect(),
            variants: Vec::new(),
        })
        .collect()
}

fn contract_type(t: &corvid_ast::TypeDecl, names: &ContractTypes<'_>) -> ContractType {
    ContractType {
        name: t.name.name.clone(),
        fields: public_fields(&t.fields, t.json_case, names),
        variants: t.variants.iter().map(|v| contract_variant(v, names)).collect(),
    }
}

fn public_fields(
    fields: &[corvid_ast::Field],
    case: Option<corvid_ast::JsonCase>,
    names: &ContractTypes<'_>,
) -> Vec<ContractField> {
    fields
        .iter()
        .filter(|field| !server_only(&field.ty, names.checked))
        .map(|field| contract_field(field, case, names))
        .collect()
}

/// Whether a written type never leaves the server: one holding a `Secret`,
/// as the checker found it, or an `Embedding`, whose numbers mean nothing
/// without its model (embeddings E1).
fn server_only(ty: &TypeRef, checked: &Checked) -> bool {
    checked.secret_type_refs.contains(&ty.span())
        || checked
            .type_refs
            .get(&ty.span())
            .is_some_and(|resolved| resolved.mentions_embedding())
}

/// Whether a signature holds a type that never leaves the server.
fn signature_holds_secret(params: &[corvid_ast::Param], return_ty: &TypeRef, checked: &Checked) -> bool {
    params.iter().map(|param| &param.ty).chain(std::iter::once(return_ty)).any(|ty| server_only(ty, checked))
}

fn contract_variant(v: &corvid_ast::SumVariant, names: &ContractTypes<'_>) -> ContractVariant {
    ContractVariant {
        name: v.name.name.clone(),
        // A variant's payload travels by position, so it has no keys.
        fields: public_fields(&v.fields, None, names),
        status: v.status,
        ui: ui_hints_map(&v.ui),
    }
}

/// The cases that name their own status, or nothing when none does, so a
/// contract with no `@status` keeps the bytes it had.
fn by_case(answered: Option<crate::action_status::ReturnedErrorStatus>) -> Option<std::collections::BTreeMap<String, u16>> {
    answered.map(|answered| answered.by_case).filter(|by_case| !by_case.is_empty())
}

/// Project a slice of `@ui` hints into a name → JSON-value map.
fn ui_hints_map(hints: &[corvid_ast::UiHint]) -> std::collections::BTreeMap<String, serde_json::Value> {
    let mut map = std::collections::BTreeMap::new();
    for hint in hints {
        let value = match &hint.value {
            corvid_ast::UiHintValue::Str(s) => serde_json::Value::String(s.clone()),
            corvid_ast::UiHintValue::Bool(b) => serde_json::Value::Bool(*b),
            corvid_ast::UiHintValue::Int(n) => serde_json::Value::from(*n),
        };
        map.insert(hint.key.name.clone(), value);
    }
    map
}

fn contract_field(f: &corvid_ast::Field, case: Option<corvid_ast::JsonCase>, names: &ContractTypes<'_>) -> ContractField {
    let key = corvid_ast::json_key(&f.name.name, f.json_key.as_deref(), case);
    let type_name = names.name(&f.ty);
    let field = ContractField {
        label: f.label.clone(),
        json_key: (key != f.name.name).then_some(key),
        name: f.name.name.clone(),
        bounds: ContractBounds::of(f.refinement.as_ref(), &type_name),
        type_name,
        ui: ui_hints_map(&f.ui),
        upload: names.upload(&f.ty, f.upload.as_ref()),
    };
    field
}

/// The upload surface of a field, when its type is `Upload<Format>`.
/// The format tag supplies default accepted MIME, which an explicit
/// `@upload(mime:)` overrides; size/retention come from `@upload`.
fn contract_upload(
    ty: &TypeRef,
    spec: Option<&corvid_ast::UploadSpec>,
) -> Option<ContractUpload> {
    let format = upload_format_tag(ty)?;
    let accepted_mime =
        resolved_mime_for_upload(&format, spec.map_or(&[], |upload| upload.mime.as_slice()));
    Some(ContractUpload {
        format,
        accepted_mime,
        max_bytes: spec.and_then(|s| s.max_bytes),
        retention_days: spec.and_then(|s| s.retention_days),
    })
}

/// Resolve the accepted MIME set for an upload policy. This is shared
/// by contract emission and the live multipart boundary so an explicit
/// override and a format default cannot drift between those layers.
pub fn resolved_mime_for_upload(format: &str, explicit: &[String]) -> Vec<String> {
    if explicit.is_empty() {
        default_mime_for_format(format)
    } else {
        explicit.to_vec()
    }
}

/// The `Format` in `Upload<Format>`, or `None` if the type is not an
/// upload.
fn upload_format_tag(ty: &TypeRef) -> Option<String> {
    match ty {
        TypeRef::Generic { name, args, .. } if name.name == "Upload" && args.len() == 1 => {
            Some(type_ref_name(&args[0]))
        }
        _ => None,
    }
}

/// Default accepted MIME types for a well-known upload format tag. An
/// unknown tag falls back to `application/octet-stream` so the surface
/// stays usable without special-casing every format.
///
/// This is the SINGLE SOURCE OF TRUTH for the format→MIME mapping: the
/// Application Contract advertises it (frontend pickers constrain to
/// it) AND `corvid serve` enforces it on the multipart upload boundary
/// (slice 52c-2), so the runtime can never accept a media type the
/// contract did not promise.
pub fn default_mime_for_format(format: &str) -> Vec<String> {
    let mimes: &[&str] = match format {
        "Pdf" => &["application/pdf"],
        "Image" => &["image/png", "image/jpeg", "image/gif", "image/webp"],
        "Csv" => &["text/csv"],
        "Json" => &["application/json"],
        "Text" => &["text/plain"],
        // The formats a speech model's `transcribe` decodes: MP3, WAV,
        // Ogg Vorbis and FLAC.
        "Audio" => &["audio/mpeg", "audio/wav", "audio/ogg", "audio/flac"],
        "Video" => &["video/mp4", "video/webm"],
        _ => &["application/octet-stream"],
    };
    mimes.iter().map(|m| m.to_string()).collect()
}

fn contract_route(server: &corvid_ast::ServerDecl, r: &corvid_ast::HttpRouteDecl, names: &ContractTypes<'_>) -> ContractRoute {
    let error_status = matches!(r.response.kind, corvid_ast::RouteResponseKind::Json)
        .then(|| names.returned_error_status(&r.response.ty))
        .flatten();
    ContractRoute {
        method: r.method.as_str().to_string(),
        path: r.path.clone(),
        path_params: contract_path_params(r, names),
        query_type: r.query_ty.as_ref().map(|ty| names.name(ty)),
        body_type: r.body_ty.as_ref().map(|ty| names.name(ty)),
        request_media_type: if r.form_encoded {
            Some("application/x-www-form-urlencoded".into())
        } else if is_raw_bytes_body(r) {
            Some(RAW_BODY_MEDIA_TYPE.into())
        } else {
            None
        },
        upload: r
            .body_ty
            .as_ref()
            .and_then(|ty| names.upload(ty, r.upload.as_ref())),
        approval: r.approval.as_ref().map(ContractApprovalPolicy::of),
        response_type: names.name(&r.response.ty),
        returned_error_status: error_status.as_ref().map(|answered| answered.status),
        returned_error_status_by_case: by_case(error_status),
        response_media_type: match r.response.kind {
            corvid_ast::RouteResponseKind::Html => Some("text/html".into()),
            corvid_ast::RouteResponseKind::Json if names.is_stream(&r.response.ty) => Some("text/event-stream".into()),
            corvid_ast::RouteResponseKind::Json | corvid_ast::RouteResponseKind::Live => None,
            // The exact media type, as frontend asked (review item 21).
            corvid_ast::RouteResponseKind::Media(media) => Some(media.format().media_type.into()),
        },
        page_statuses: Vec::new(),
        // A route inherits the permission surface of its effect row;
        // 51h wires named permissions. For 51a we surface the effect
        // names that require approval.
        requires: r
            .effect_row
            .effects
            .iter()
            .map(|e| e.name.name.clone())
            .collect(),
        pagination: names.pagination(&r.response.ty),
        policy: route_policy(r),
        verified: r.verified.as_ref().and_then(ContractWebhook::of),
        timeout_secs: corvid_ast::RequestLimit::for_route(server.timeout.as_ref(), r.timeout.as_ref()).seconds(),
    }
}

/// The media type a `body Bytes` route is documented with: the body is
/// the bytes as sent, whatever their type.
pub const RAW_BODY_MEDIA_TYPE: &str = "application/octet-stream";

/// Whether the route takes its body as the raw bytes sent (`body
/// Bytes`), which `corvid serve` hands over unchanged instead of
/// decoding them as JSON.
pub fn is_raw_bytes_body(r: &corvid_ast::HttpRouteDecl) -> bool {
    !r.form_encoded && matches!(&r.body_ty, Some(corvid_ast::TypeRef::Named { name, .. }) if name.name == "Bytes")
}

fn contract_path_params(r: &corvid_ast::HttpRouteDecl, names: &ContractTypes<'_>) -> Vec<ContractParam> {
    r.path_params.iter().map(|p| ContractParam {
        name: p.name.name.clone(),
        type_name: names.name(&p.ty),
        // A route's path segments take no refinement.
        bounds: ContractBounds::default(),
    }).collect()
}

fn route_policy(r: &corvid_ast::HttpRouteDecl) -> Option<ContractRoutePolicy> {
    r.policy.as_ref().and_then(contract_policy)
}

/// A `requires` clause as the contract carries it: `None` when it names
/// no authority (`requires anyone`).
fn contract_policy(policy: &corvid_ast::RoutePolicy) -> Option<ContractRoutePolicy> {
    policy.requires_auth().then(|| ContractRoutePolicy {
        authenticated: true,
        roles: policy.roles.clone(),
        permissions: policy.permissions.clone(),
    })
}

/// Collect the file's effect declarations to build the registry the
/// contract analysis composes against.
pub fn effect_decls_of(file: &File) -> Vec<EffectDecl> {
    file.decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Effect(e) => Some(e.clone()),
            _ => None,
        })
        .collect()
}

fn contract_callable(
    name: &str,
    params: &[corvid_ast::Param],
    return_ty: &TypeRef,
    effect_row: &corvid_ast::EffectRow,
    registry: &EffectRegistry,
    names: &ContractTypes<'_>,
) -> ContractCallable {
    let inputs = params
        .iter()
        .map(|p| (p, names.name(&p.ty)))
        .map(|(p, type_name)| ContractParam {
            name: p.name.name.clone(),
            bounds: ContractBounds::of(p.refinement.as_ref(), &type_name),
            type_name,
        })
        .collect::<Vec<_>>();

    let tainted_input = params.iter().any(|p| names.is_tainted(&p.ty));

    let composed = registry.compose(
        &effect_row
            .effects
            .iter()
            .map(|e| e.name.name.as_str())
            .collect::<Vec<_>>(),
    );
    let latency_class = match composed.dimensions.get("latency") {
        Some(DimensionValue::Name(class)) => Some(class.clone()),
        _ => None,
    };
    // Only advertise a confidence floor when there is a REAL gate;
    // 1.0 is the "fully confident / no floor declared" default and
    // would mislead a frontend into showing a strict gate.
    let confidence_min = match composed.dimensions.get("confidence") {
        Some(DimensionValue::Number(v)) if *v < 1.0 => Some(*v),
        _ => None,
    };
    // The cost bound and the budget are filled by `fill_costs`, from the
    // cost analysis, not this callable's own effect row.
    let approvals_possible = corvid_types::effects::effect_row_trust_requires_approval(
        effect_row, registry,
    )
    .is_some();

    ContractCallable {
        name: name.to_string(),
        inputs,
        output_type: names.name(return_ty),
        capabilities: Capabilities {
            streaming: names.is_stream(return_ty),
            grounded: names.is_grounded(return_ty),
            tainted_input,
            approvals_possible,
            confidence_min,
            cost: None,
            budget_usd: None,
            latency_class,
            pagination: names.pagination(return_ty),
        },
    }
}

/// A type reference named as written. [`ContractTypes::name`] expands
/// aliases first.
fn type_ref_name(ty: &TypeRef) -> String {
    type_ref_name_in(ty, None)
}

/// [`type_ref_name`], with the checker's resolved types when there are
/// any: a qualified name is an imported module's type, named as the
/// module declares it, unless it is a model's outputs record, which is
/// named `detector.Outputs` (Native model inference N6).
fn type_ref_name_in(ty: &TypeRef, checked: Option<&Checked>) -> String {
    match ty {
        TypeRef::Named { name, .. } => name.name.clone(),
        TypeRef::Generic { name, args, .. } => {
            let inner = args.iter().map(|arg| type_ref_name_in(arg, checked)).collect::<Vec<_>>().join(", ");
            format!("{}<{}>", name.name, inner)
        }
        TypeRef::Qualified { name, span, .. } => match checked.and_then(|checked| checked.type_refs.get(span)) {
            Some(corvid_types::Type::ModelOutputs(outputs)) => outputs.type_name(),
            _ => name.name.clone(),
        },
        TypeRef::Weak { inner, .. } => format!("Weak<{}>", type_ref_name_in(inner, checked)),
        // `Tensor<Float32, [batch, 8]>`, by the one writer of a written type.
        TypeRef::Tensor { .. } => ty.source_text(),
        // Function types don't appear on the public exchange surface.
        TypeRef::Function { .. } => ty.source_text(),
    }
}

/// Names the contract's types, with every alias expanded to the type it
/// stands for: a field typed `orders: Orders` with `type Orders =
/// List<Order>` is advertised as `List<Order>`, which every client and
/// SDK declares, never as `Orders`, which none does. Streaming,
/// grounding, tainted inputs and pagination are read from the expanded
/// type too, so an alias of a `Stream` streams.
///
/// The expansion walks the contract file's own declarations rather than
/// reading the checker's table of resolved types, because the driver
/// first copies the records a contract exchanges in from other modules
/// and gives each its contract name (`Customer_2` when two modules both
/// declare `Customer`). Those copies keep their own module's source
/// positions, which the checker's table, keyed by position in the root
/// file, cannot tell apart from the root's. The test
/// `contract_names_agree_with_the_checker` holds the two in step.
struct ContractTypes<'a> {
    checked: &'a Checked,
    /// Each alias the file declares and the type it stands for. A
    /// declaration the driver copied in is later in the file and
    /// carries the contract names, so a later one wins.
    aliases: std::collections::HashMap<&'a str, &'a TypeRef>,
    /// Each sum type the file declares: its cases, each with the status
    /// it names with `@status(code)`, if any.
    cases: std::collections::HashMap<corvid_resolve::DefId, Vec<(String, Option<u16>)>>,
}

impl<'a> ContractTypes<'a> {
    fn new(file: &'a File, resolved: &Resolved, checked: &'a Checked) -> Self {
        let aliases = file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Type(t) => t.alias.as_ref().map(|target| (t.name.name.as_str(), target)),
                _ => None,
            })
            .collect();
        // Each sum type's cases and the status each names, for the rule
        // that says what a returned error is answered with.
        let cases = file
            .decls
            .iter()
            .filter_map(|decl| match decl {
                Decl::Type(t) if !t.variants.is_empty() => Some(t),
                _ => None,
            })
            .filter_map(|t| {
                let id = resolved.symbols.lookup_def(&t.name.name)?;
                (resolved.symbols.get(id).span == t.span).then(|| {
                    let cases = t
                        .variants
                        .iter()
                        .map(|v| (v.name.name.clone(), v.status.and_then(|status| u16::try_from(status).ok())))
                        .collect();
                    (id, cases)
                })
            })
            .collect();
        Self { checked, aliases, cases }
    }

    /// `ty` with every alias replaced by the type it stands for. The
    /// checker refuses an alias cycle, so the depth bound is only a
    /// guard.
    fn expand(&self, ty: &TypeRef) -> TypeRef {
        self.expand_within(ty, 0)
    }

    fn expand_within(&self, ty: &TypeRef, depth: usize) -> TypeRef {
        match ty {
            TypeRef::Named { name, .. } if depth < 32 => match self.aliases.get(name.name.as_str()) {
                Some(target) => self.expand_within(target, depth + 1),
                None => ty.clone(),
            },
            TypeRef::Generic { name, args, span } => TypeRef::Generic {
                name: name.clone(),
                args: args.iter().map(|arg| self.expand_within(arg, depth)).collect(),
                span: *span,
            },
            TypeRef::Weak { inner, effects, span } => TypeRef::Weak {
                inner: Box::new(self.expand_within(inner, depth)),
                effects: *effects,
                span: *span,
            },
            other => other.clone(),
        }
    }

    /// The frontend-facing name of a type reference.
    fn name(&self, ty: &TypeRef) -> String {
        type_ref_name_in(&self.expand(ty), Some(self.checked))
    }

    fn is_stream(&self, ty: &TypeRef) -> bool {
        type_ref_head_is(&self.expand(ty), "Stream")
    }

    fn is_grounded(&self, ty: &TypeRef) -> bool {
        type_ref_head_is(&self.expand(ty), "Grounded")
    }

    /// Whether the type carries untrusted text: a `Tainted` anywhere in
    /// it, or a transcript's `Segment`, whose words are. The type the
    /// checker resolved is read first, so a program's own record named
    /// `Segment` is not mistaken for the built-in.
    fn is_tainted(&self, ty: &TypeRef) -> bool {
        match self.checked.type_refs.get(&ty.span()) {
            Some(resolved) => resolved.mentions(&|ty| matches!(ty, corvid_types::Type::Tainted(_) | corvid_types::Type::Segment)),
            None => type_ref_is_tainted(&self.expand(ty)),
        }
    }

    /// The status a returned `Err` of this declared return is answered
    /// with, read from the type the checker resolved by the rule both
    /// servers answer from, so the contract cannot say another status.
    ///
    /// A returned `Refused` is not listed: it is answered as a refused
    /// input is (`ReturnedErrorStatus::refusal`), with the body every
    /// client already reads for a `400`, and never as a typed `Err` for a
    /// client to read from the body.
    fn returned_error_status(&self, ty: &TypeRef) -> Option<crate::action_status::ReturnedErrorStatus> {
        let resolved = self.checked.type_refs.get(&ty.span())?;
        crate::action_status::of_returned_error(resolved, &|id| self.cases.get(&id).cloned().unwrap_or_default()).filter(|answered| !answered.refusal)
    }

    fn pagination(&self, ty: &TypeRef) -> Option<Pagination> {
        pagination_for(&self.expand(ty))
    }

    fn upload(&self, ty: &TypeRef, spec: Option<&corvid_ast::UploadSpec>) -> Option<ContractUpload> {
        contract_upload(&self.expand(ty), spec)
    }
}

fn type_ref_head_is(ty: &TypeRef, head: &str) -> bool {
    matches!(ty, TypeRef::Generic { name, .. } if name.name == head)
}

fn type_ref_is_tainted(ty: &TypeRef) -> bool {
    match ty {
        TypeRef::Generic { name, .. } if name.name == "Tainted" => true,
        TypeRef::Generic { args, .. } => args.iter().any(type_ref_is_tainted),
        _ => false,
    }
}

/// Pagination surface for a callable/route output type: `Page<Item>`
/// is cursor pagination; `Stream<Item>` is stream pagination.
fn pagination_for(ty: &TypeRef) -> Option<Pagination> {
    match ty {
        TypeRef::Generic { name, args, .. } if name.name == "Page" && args.len() == 1 => Some(Pagination {
            style: PaginationStyle::Cursor,
            item_type: type_ref_name(&args[0]),
            cursor_param: Some("cursor".to_string()),
        }),
        TypeRef::Generic { name, args, .. } if name.name == "Stream" && args.len() == 1 => Some(Pagination {
            style: PaginationStyle::Stream,
            item_type: type_ref_name(&args[0]),
            cursor_param: None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract_for(src: &str) -> ApplicationContract {
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        assert!(resolved.errors.is_empty(), "resolve: {:?}", resolved.errors);
        let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
        emit_application_contract(
            &file,
            &resolved,
            &checked,
            &registry,
            &ContractOptions {
                source_path: "app.cor",
                compiler_version: "test",
                generated_at: "now",
                pricing: None,
                cost_imports: None,
            },
        )
    }

    /// A tensor is named as source writes it, never as the parser's
    /// debug form, which the contract wrote before 2026-11-29.
    /// Schedules in the contract SC-1: each schedule, in source order, with
    /// the graph's id, the action it runs when it runs one, its policy in
    /// the source's words and its effects; never its arguments.
    #[test]
    fn the_contract_lists_each_schedule_with_its_policy() {
        let contract = contract_for("effect billing:\n    cost: $0.01\n\naction close_books() -> Int requires anyone:\n    return 1\n\nagent rollup() -> Int:\n    return 2\n\nschedule \"0 2 * * *\" zone \"America/New_York\" -> close_books() uses billing:\n    missed: run each, up to 7\n    retries: 2\n\nschedule \"0 3 * * *\" zone \"UTC\" -> rollup():\n    missed: skip\n    retries: 0\n\nschedule \"0 4 * * *\" zone \"UTC\" -> rollup():\n    missed: run once\n    retries: 3\n");
        let listed: Vec<_> = contract
            .schedules
            .iter()
            .map(|s| (s.id.as_str(), s.action.as_deref(), s.missed.as_deref(), s.retries, s.effects.clone()))
            .collect();
        assert_eq!(
            listed,
            vec![
                ("schedule:close_books", Some("close_books"), Some("run each, up to 7"), Some(2), vec!["billing".to_string()]),
                ("schedule:rollup", None, Some("skip"), Some(0), Vec::new()),
                ("schedule:rollup#2", None, Some("run once"), Some(3), Vec::new()),
            ]
        );
        let json = serde_json::to_value(&contract).unwrap();
        assert_eq!(json["schedules"][0]["zone"], "America/New_York");
        assert_eq!(json["schedules"][1]["action"], serde_json::Value::Null, "a null action, not a missing one");
        let older: ApplicationContract = serde_json::from_value({
            let mut older = json.clone();
            older.as_object_mut().unwrap().remove("schedules");
            older
        })
        .expect("a contract without schedules still reads");
        assert!(older.schedules.is_empty());
    }

    #[test]
    fn a_tensor_is_named_as_source_writes_it() {
        let contract = contract_for(
            "public type Reading:\n    values: Tensor<Float32, [batch, 8]>\n\npublic agent ids(n: Int) -> List<Tensor<Int64, [n]>>:\n    return []\n",
        );
        let reading = contract.types.iter().find(|ty| ty.name == "Reading").unwrap();
        assert_eq!(reading.fields[0].type_name, "Tensor<Float32, [batch, 8]>");
        assert_eq!(contract.agents[0].output_type, "List<Tensor<Int64, [n]>>");
    }

    #[test]
    fn a_connector_surfaces_its_modes_and_operations_in_the_contract() {
        // Slice 52g-3d: the contract advertises the connector integration
        // surface — the ALLOWED modes and the operations — but never a
        // credential (only a `secret(...)` reference name would ever be
        // knowable, and even that is omitted).
        let contract = contract_for(
            "\
effect http_read:
    cost: 1.0

type Repo:
    name: String

type GithubError:
    | NotFound

connector github:
    timeout: 10s
    redirects: same_host
    published: yes
    base_url: \"https://api.github.com\"
    auth: bearer(secret(\"GITHUB_TOKEN\"))
    modes: [mock, replay, real]
    operation get_repo(owner: String, repo: String) -> Result<Repo, GithubError> uses http_read:
        GET \"/repos/{owner}/{repo}\"
        on status 404 -> NotFound
        mock: Ok(Repo(\"corvid\"))
    operation export(owner: String) -> Repo uses http_read:
        GET \"/export/{owner}\"
        timeout: 300s
        mock: Repo(\"export\")
",
        );
        let c = contract
            .connectors
            .iter()
            .find(|c| c.name == "github")
            .expect("github connector in contract");
        assert_eq!(c.base_url.as_deref(), Some("https://api.github.com"));
        assert_eq!(c.hosts, None);
        assert_eq!(c.modes, vec!["mock", "replay", "real"]);
        // The declared bounds are part of the advertised surface: where a
        // request may be redirected, and how long each operation may take.
        assert_eq!(c.redirects.as_deref(), Some("same_host"));
        assert_eq!(c.operations.len(), 2);
        assert_eq!(c.operations[0].timeout_secs, Some(10));
        assert_eq!(c.operations[1].timeout_secs, Some(300));
        let op = &c.operations[0];
        assert_eq!(op.name, "get_repo");
        assert_eq!(op.method, "GET");
        assert_eq!(op.path, "/repos/{owner}/{repo}");
        assert_eq!(op.effects, vec!["http_read"]);
        assert!(!op.dangerous);
        assert_eq!(op.error_map.len(), 1);
        assert_eq!(op.error_map[0].status, 404);
        assert_eq!(op.error_map[0].variant, "NotFound");

        // No credential material anywhere in the serialized contract.
        let json = serde_json::to_string(&contract).unwrap();
        assert!(!json.contains("GITHUB_TOKEN"), "no secret name in the contract");
        assert!(!json.contains("bearer"), "no auth scheme in the contract");
    }

    /// `published: no` keeps a connector out of the published contract:
    /// no name, URL, paths or protocol. The private wire description the
    /// backend's own checks read still carries it.
    #[test]
    fn an_unpublished_connector_is_absent_from_the_published_contract() {
        let src = |published: &str| {
            format!(
                "effect http_read:\n    cost: 0.0\n\ntype Repo:\n    name: String\n\nconnector vault:\n    timeout: 10s\n    redirects: never\n    published: {published}\n    base_url: \"https://vault.internal.example\"\n    modes: [real]\n    operation read(id: String) -> Repo uses http_read:\n        GET \"/secrets/{{id}}\"\n"
            )
        };
        let hidden = contract_for(&src("no"));
        assert!(hidden.connectors.is_empty(), "an unpublished connector is not listed");
        let json = serde_json::to_string(&hidden).expect("contract serializes");
        assert!(!json.contains("vault"), "no trace of the connector in the published JSON: {json}");
        assert!(!json.contains("/secrets/"), "no operation path in the published JSON");
        assert_eq!(hidden.connector_wire.operations[0].connector, "vault", "the backend still knows the connector");

        let listed = contract_for(&src("yes"));
        assert_eq!(listed.connectors.len(), 1);
        assert_eq!(listed.connectors[0].name, "vault");
    }

    #[test]
    fn a_verified_provider_protocol_is_frontend_consumable_contract_data() {
        let contract = contract_for(r#"connector video:
    timeout: 10s
    redirects: never
    published: yes
    base_url: "https://video.example.com"
    modes: [real]
    operation generate(input: String) -> String dangerous:
        POST "/generations" body input
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: adaptive
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#);
        let protocol = contract.connectors[0].operations[0].protocol.as_ref().expect("protocol");
        assert_eq!(protocol.initial, "queued");
        assert_eq!(protocol.terminal, vec!["completed", "failed"]);
        assert_eq!(protocol.deadline_secs, 600);
        assert_eq!(protocol.interval.mode, "adaptive");
        assert_eq!(protocol.states[0].transitions.len(), 3);
    }

    #[test]
    fn public_agent_capabilities_reflect_return_type_and_effects() {
        let contract = contract_for(
            "\
effect ask:
    cost: $0.05
    latency: fast

public type Answer:
    text: String
    score: Int where between(0, 100)

tool look_up(question: String) -> String uses ask

public agent support(question: String) -> Answer uses ask:
    found = look_up(question)
    return Answer(\"hi\", 90)
",
        );
        assert_eq!(contract.contract_version, CONTRACT_VERSION);
        let ty = contract.types.iter().find(|t| t.name == "Answer").unwrap();
        let score = ty.fields.iter().find(|f| f.name == "score").unwrap();
        assert_eq!(score.bounds.minimum, Some(0));
        assert_eq!(score.bounds.maximum, Some(100));

        let agent = contract.agents.iter().find(|a| a.name == "support").unwrap();
        assert!(!agent.capabilities.streaming);
        assert_eq!(agent.capabilities.latency_class.as_deref(), Some("fast"));
        let cost = agent.capabilities.cost.as_ref().expect("an agent has a cost bound");
        assert_eq!(cost.bound_usd.as_deref(), Some("0.05"), "the $0.05 tool it calls, exactly: {cost:?}");
    }

    /// A parameter's refinement is published as a field's is (parameter
    /// refinements PR-3), so a form, a client and an assistant's tool
    /// schema validate from the one declaration.
    #[test]
    fn an_actions_parameter_refinements_are_published_as_bounds() {
        let contract = contract_for(
            "\
action search(query: String where len_between(1, 200), limit: Int where between(1, 50)) -> List<String> requires anyone:
    return [query]
",
        );
        let action = contract.actions.iter().find(|a| a.callable.name == "search").expect("action");
        let bounds: Vec<(&str, ContractBounds)> =
            action.callable.inputs.iter().map(|p| (p.name.as_str(), p.bounds.clone())).collect();
        assert_eq!(
            bounds,
            vec![
                ("query", ContractBounds { min_length: Some(1), max_length: Some(200), ..ContractBounds::default() }),
                ("limit", ContractBounds { minimum: Some(1), maximum: Some(50), ..ContractBounds::default() }),
            ]
        );
        let json = serde_json::to_value(&action.callable.inputs[1]).expect("json");
        assert_eq!(json, serde_json::json!({"name": "limit", "type": "Int", "minimum": 1, "maximum": 50}));
        let schema = crate::openapi::action_input_schema(action, &crate::openapi::request_forms(&contract.types));
        assert_eq!(schema["properties"]["limit"]["maximum"], 50);
        assert_eq!(schema["properties"]["query"]["minLength"], 1);
    }

    /// A range on a `Decimal` is published with each bound as its exact
    /// text and in words, and never as `minimum`/`maximum`: a `Decimal`
    /// travels as a string, which those do not apply to, and a JSON
    /// number would not be the exact bound. Whole bounds on a `Decimal`,
    /// through an alias too, are published the same way.
    #[test]
    fn a_decimal_range_is_published_as_exact_text_and_never_as_a_numeric_bound() {
        let contract = contract_for(
            "\
type Money = Decimal

public type Invoice:
    amount: Decimal where between(0.01, 100000.00)
    tip: Money where between(0, 50)

action pay(amount: Decimal where between(0.30, 999.99), copies: Int where between(1, 9)) -> Decimal requires anyone:
    return amount
",
        );
        let invoice = contract.types.iter().find(|t| t.name == "Invoice").expect("type");
        let amount = &invoice.fields[0];
        assert_eq!(
            amount.bounds,
            ContractBounds { decimal_minimum: Some("0.01".into()), decimal_maximum: Some("100000.00".into()), ..ContractBounds::default() }
        );
        assert_eq!(
            serde_json::to_value(amount).expect("json"),
            serde_json::json!({"name": "amount", "type": "Decimal", "decimal_minimum": "0.01", "decimal_maximum": "100000.00"})
        );
        let tip = &invoice.fields[1];
        assert_eq!(tip.type_name, "Decimal");
        assert_eq!(tip.bounds, ContractBounds { decimal_minimum: Some("0".into()), decimal_maximum: Some("50".into()), ..ContractBounds::default() });

        let action = contract.actions.iter().find(|a| a.callable.name == "pay").expect("action");
        let schema = crate::openapi::action_input_schema(action, &crate::openapi::request_forms(&contract.types));
        let amount = &schema["properties"]["amount"];
        assert_eq!(amount["type"], "string");
        assert_eq!(amount["x-corvid-minimum"], "0.30");
        assert_eq!(amount["x-corvid-maximum"], "999.99");
        assert_eq!(amount["description"], "an exact decimal number written as a string, such as \"19.99\"; a number between 0.30 and 999.99");
        assert!(amount.get("minimum").is_none() && amount.get("maximum").is_none(), "{amount}");
        assert!(amount["pattern"].is_string(), "the shape of a decimal is still published: {amount}");
        // The `Int` beside it keeps its numeric bounds.
        assert_eq!(schema["properties"]["copies"]["minimum"], 1);
        assert!(schema["properties"]["copies"].get("x-corvid-minimum").is_none());
    }

    /// A bound on a `Decimal`'s places is published as the number, as the
    /// anchored pattern a JSON Schema validator checks (the one a form's
    /// field carries), and in the server's words; a range joined to it is
    /// published as a range alone is.
    #[test]
    fn decimal_places_are_published_as_a_number_a_pattern_and_in_words() {
        let contract = contract_for(
            "\
public type Invoice:
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    units: Decimal where at_most_places(0)

action pay(amount: Decimal where at_most_places(2) and between(0.30, 999.99), weight: Decimal where at_most_places(3)) -> Decimal requires anyone:
    return amount
",
        );
        let invoice = contract.types.iter().find(|t| t.name == "Invoice").expect("type");
        let amount = &invoice.fields[0];
        assert_eq!(
            serde_json::to_value(amount).expect("json"),
            serde_json::json!({
                "name": "amount", "type": "Decimal", "pattern": "^[+\\-]?[0-9]+(\\.[0-9]{1,2})?$", "max_decimal_places": 2,
                "decimal_minimum": "0.01", "decimal_maximum": "100000",
            })
        );
        assert_eq!(
            invoice.fields[1].bounds,
            ContractBounds { max_decimal_places: Some(0), pattern: Some("^[+\\-]?[0-9]+$".into()), ..ContractBounds::default() }
        );
        assert_eq!(amount.bounds.decimal_rule().map(|rule| rule.describe()).as_deref(), Some("between(0.01, 100000) and at_most_places(2)"));
        assert_eq!(ContractBounds::default().decimal_rule(), None);

        let action = contract.actions.iter().find(|a| a.callable.name == "pay").expect("action");
        let schema = crate::openapi::action_input_schema(action, &crate::openapi::request_forms(&contract.types));
        let amount = &schema["properties"]["amount"];
        assert_eq!(amount["type"], "string");
        assert_eq!(amount["pattern"], "^[+\\-]?[0-9]+(\\.[0-9]{1,2})?$");
        assert_eq!(amount["x-corvid-max-decimal-places"], 2);
        assert_eq!((&amount["x-corvid-minimum"], &amount["x-corvid-maximum"]), (&serde_json::json!("0.30"), &serde_json::json!("999.99")));
        assert_eq!(
            amount["description"],
            "an exact decimal number written as a string, such as \"19.99\"; a number between 0.30 and 999.99 with at most 2 decimal places"
        );
        let weight = &schema["properties"]["weight"];
        assert_eq!(weight["pattern"], "^[+\\-]?[0-9]+(\\.[0-9]{1,3})?$");
        assert_eq!(weight["x-corvid-max-decimal-places"], 3);
        assert_eq!(weight["description"], "an exact decimal number written as a string, such as \"19.99\"; an amount with at most 3 decimal places");
        assert!(weight.get("x-corvid-minimum").is_none() && weight.get("minimum").is_none(), "{weight}");
    }

    /// What the starter reads: the rule a slot was declared with.
    #[test]
    fn a_rule_is_read_back_from_its_bounds() {
        let decimal = |text| corvid_decimal::Decimal::parse(text).unwrap();
        let words = || Some("As we ask".to_string());
        for (ty, rule) in [
            ("Int", Refinement::Between { min: 1, max: 9, message: words() }),
            ("Option<Int>", Refinement::Between { min: 1, max: 9, message: None }),
            ("String", Refinement::LenBetween { min: 0, max: 5, message: None }),
            ("String", Refinement::NotBlank { length: None, message: words() }),
            ("String", Refinement::NotBlank { length: Some((2, 5)), message: None }),
            ("Decimal", Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("5"), message: words() }),
            ("Decimal", Refinement::AtMostPlaces { places: 2, range: None, message: None }),
        ] {
            assert_eq!(ContractBounds::of(Some(&rule), ty).rule(), Some(rule), "{ty}");
        }
        assert_eq!(ContractBounds::default().rule(), None);
    }

    /// A built-in rule's own words are published where the rule is said
    /// in words: as `rule_message` in the contract and as the description
    /// in the schema, on a field of any type. The keys a validator reads
    /// are unchanged.
    #[test]
    fn a_built_in_rules_own_words_are_published_beside_its_bounds() {
        let contract = contract_for(
            "\
public type Order:
    quantity: Int where between(1, 99) else \"Order between 1 and 99\"
    total: Decimal where between(0.01, 1000) and at_most_places(2) else \"Write a total to the cent\"
    plain: Int where between(1, 9)

action order(quantity: Int where between(1, 99) else \"Order between 1 and 99\", total: Decimal where at_most_places(2) else \"Write a total to the cent\") -> Int requires anyone:
    return quantity
",
        );
        let order = contract.types.iter().find(|t| t.name == "Order").expect("type");
        assert_eq!(
            serde_json::to_value(&order.fields[0]).expect("json"),
            serde_json::json!({ "name": "quantity", "type": "Int", "minimum": 1, "maximum": 99, "rule_message": "Order between 1 and 99" })
        );
        assert_eq!(order.fields[1].bounds.rule_message.as_deref(), Some("Write a total to the cent"));
        assert_eq!(order.fields[1].bounds.max_decimal_places, Some(2));
        assert_eq!(order.fields[2].bounds.rule_message, None);

        let action = contract.actions.iter().find(|a| a.callable.name == "order").expect("action");
        let schema = crate::openapi::action_input_schema(action, &crate::openapi::request_forms(&contract.types));
        let quantity = &schema["properties"]["quantity"];
        assert_eq!((&quantity["minimum"], &quantity["maximum"], &quantity["description"]), (&serde_json::json!(1), &serde_json::json!(99), &serde_json::json!("Order between 1 and 99")));
        let total = &schema["properties"]["total"];
        assert_eq!(total["x-corvid-max-decimal-places"], 2);
        assert_eq!(total["description"], "an exact decimal number written as a string, such as \"19.99\"; Write a total to the cent");
    }

    /// The example a `Decimal`'s schema shows is one its rule takes: an
    /// assistant copies it. `19.99` was shown whatever the rule.
    #[test]
    fn a_decimals_example_is_an_amount_its_rule_takes() {
        let contract = contract_for(
            "action pay(large: Decimal where between(100, 500), whole: Decimal where at_most_places(0), small: Option<Decimal> where between(0.01, 1), usual: Decimal where between(1, 100)) -> Int requires anyone:
    return 1
",
        );
        let schema = crate::openapi::action_input_schema(&contract.actions[0], &crate::openapi::request_forms(&contract.types));
        let example = |name: &str| {
            let said = schema["properties"][name]["description"].as_str().unwrap_or_else(|| panic!("{schema}")).to_string();
            said.split("such as \"").nth(1).map(|rest| rest.split('"').next().unwrap().to_string())
        };
        assert_eq!(example("large").as_deref(), Some("100"));
        assert_eq!(example("whole").as_deref(), Some("12"));
        assert_eq!(example("small").as_deref(), Some("0.50"));
        assert_eq!(example("usual").as_deref(), Some("19.99"), "the usual one stays where it is taken");
    }

    /// A field's label is its schema's `title`, which is what JSON Schema
    /// has a title for, and the description still says the rule in words:
    /// a labelled field is described exactly as the same field unlabelled.
    /// A label with no rule is a title alone; the author's own words for a
    /// rule are the description, as they are the refusal.
    #[test]
    fn a_labelled_field_keeps_its_rule_in_its_schema() {
        let contract = contract_for(
            "\
public type Payment:
    amount: Decimal shown as \"Amount\" where between(0.01, 100000)
    tip: Decimal where between(0.01, 100000)
    note: String shown as \"Note\"
    seats: Int shown as \"Seats\" where between(1, 6) else \"Book 1 to 6 seats\"
    copies: Int where between(1, 9)

action pay(payment: Payment) -> Decimal requires anyone:
    return payment.amount
",
        );
        let schemas = crate::openapi::component_schemas(&contract.types);
        let properties = &schemas["Payment"]["properties"];
        let annotations = |name: &str| (properties[name].get("title").cloned(), properties[name].get("description").cloned());
        let rule = serde_json::json!("an exact decimal number written as a string, such as \"19.99\"; a number between 0.01 and 100000");
        assert_eq!(annotations("amount"), (Some(serde_json::json!("Amount")), Some(rule.clone())), "{properties}");
        assert_eq!(annotations("tip"), (None, Some(rule)), "{properties}");
        assert_eq!(annotations("note"), (Some(serde_json::json!("Note")), None), "{properties}");
        assert_eq!(annotations("seats"), (Some(serde_json::json!("Seats")), Some(serde_json::json!("Book 1 to 6 seats"))), "{properties}");
        assert_eq!(annotations("copies"), (None, None), "{properties}");
        // The keys a validator reads are unchanged by the label.
        assert_eq!((&properties["seats"]["minimum"], &properties["seats"]["maximum"]), (&serde_json::json!(1), &serde_json::json!(6)));
        assert_eq!(properties["amount"]["x-corvid-minimum"], properties["tip"]["x-corvid-minimum"]);
        // The published contract carries the same schemas.
        let openapi = crate::openapi::emit_openapi(&contract);
        assert_eq!(&openapi["components"]["schemas"]["Payment"]["properties"], properties);
    }

    #[test]
    fn a_secret_never_appears_in_the_contract() {
        let contract = contract_for(
            "\
public type Credentials:
    user: String
    password: Secret

public type Account:
    name: String
    credentials: Credentials

tool check(credentials: Credentials) -> Bool

public agent log_in(credentials: Credentials) -> Bool:
    return check(credentials)

public agent greet(name: String) -> String:
    return name
",
        );
        let credentials = contract.types.iter().find(|t| t.name == "Credentials").unwrap();
        let names: Vec<&str> = credentials.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["user"], "the secret field is server-only");
        let account = contract.types.iter().find(|t| t.name == "Account").unwrap();
        let names: Vec<&str> = account.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["name"], "a field holding a record with a secret is server-only too");
        let agents: Vec<&str> = contract.agents.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(agents, ["greet"], "an agent taking a secret is server-only");
        let json = serde_json::to_string(&contract).unwrap();
        assert!(!json.contains("Secret") && !json.contains("password"), "{json}");
    }

    #[test]
    fn streaming_and_grounded_capabilities_are_detected() {
        let contract = contract_for(
            "\
effect retrieval:
    data: grounded

public agent chat(message: String) -> Stream<String>:
    return stream_answer(message)

tool stream_answer(m: String) -> Stream<String>

public agent lookup(q: String) -> Grounded<String> uses retrieval:
    return fetch(q)

tool fetch(q: String) -> Grounded<String> uses retrieval
",
        );
        let chat = contract.agents.iter().find(|a| a.name == "chat").unwrap();
        assert!(chat.capabilities.streaming);
        let lookup = contract.agents.iter().find(|a| a.name == "lookup").unwrap();
        assert!(lookup.capabilities.grounded);
    }

    #[test]
    fn confidence_floor_appears_only_when_gated() {
        let contract = contract_for(
            "effect judged:
    confidence: 0.85

public agent classify(text: String) -> String uses judged:
    return text

public agent plain(text: String) -> String:
    return text
",
        );
        let classify = contract.agents.iter().find(|a| a.name == "classify").unwrap();
        assert_eq!(classify.capabilities.confidence_min, Some(0.85));
        let plain = contract.agents.iter().find(|a| a.name == "plain").unwrap();
        assert_eq!(plain.capabilities.confidence_min, None);
    }

    #[test]
    fn error_enum_variants_carry_status_ui_and_payload() {
        let contract = contract_for(
            "public type RefundError:
    @status(404)
    @ui(message: \"Not found.\")
    | PaymentNotFound
    | ApprovalDenied(reason: String)

public agent submit(x: String) -> RefundError:
    return PaymentNotFound
",
        );
        let e = contract.types.iter().find(|t| t.name == "RefundError").unwrap();
        assert_eq!(e.variants.len(), 2);
        let not_found = &e.variants[0];
        assert_eq!(not_found.name, "PaymentNotFound");
        assert_eq!(not_found.status, Some(404));
        assert_eq!(not_found.ui.get("message").unwrap(), "Not found.");
        let denied = &e.variants[1];
        assert_eq!(denied.fields.len(), 1);
        assert_eq!(denied.fields[0].name, "reason");
    }

    #[test]
    fn upload_field_surfaces_mime_size_and_retention() {
        let contract = contract_for(
            "public type DocSubmission:
    @upload(max_mb: 10, retention_days: 7)
    file: Upload<Pdf>
    note: String

public agent ingest(doc: DocSubmission) -> String:
    return doc.note
",
        );
        let ty = contract.types.iter().find(|t| t.name == "DocSubmission").unwrap();
        let file = ty.fields.iter().find(|f| f.name == "file").unwrap();
        let upload = file.upload.as_ref().expect("upload surface present");
        assert_eq!(upload.format, "Pdf");
        assert_eq!(upload.accepted_mime, vec!["application/pdf".to_string()]);
        assert_eq!(upload.max_bytes, Some(10 * 1024 * 1024));
        assert_eq!(upload.retention_days, Some(7));
        // A non-upload field carries no upload surface.
        let note = ty.fields.iter().find(|f| f.name == "note").unwrap();
        assert!(note.upload.is_none());
    }

    #[test]
    fn direct_upload_route_surfaces_the_enforced_boundary_policy() {
        let contract = contract_for(
            "traces: none\n\nserver imports:
    @upload(max_bytes: 32, mime: \"text/csv\")
    route POST \"/imports\" body Upload<Csv> -> json Int:
        return body.size()
",
        );
        let upload = contract.routes[0]
            .upload
            .as_ref()
            .expect("route upload policy");
        assert_eq!(upload.format, "Csv");
        assert_eq!(upload.accepted_mime, vec!["text/csv".to_string()]);
        assert_eq!(upload.max_bytes, Some(32));
    }

    #[test]
    fn approval_route_surfaces_its_complete_runtime_policy() {
        let contract = contract_for(
            r#"identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        finance_reviewer: "approvals.decide"

agent submit_payment(body: String) -> String:
    approve SubmitPayment(body)
    return body

traces: none

server payments:
    @approval(role: "finance_reviewer", risk: "financial_transfer", data: "financial", expires_ms: 600000, max_cost_usd: $2500.0, irreversible: true)
    route POST "/payments" body String -> json String requires authenticated:
        return submit_payment(body)
"#,
        );
        let policy = contract.routes[0]
            .approval
            .as_ref()
            .expect("approval policy");
        assert_eq!(policy.role, "finance_reviewer");
        assert_eq!(policy.risk, "financial_transfer");
        assert_eq!(policy.data, "financial");
        assert_eq!(policy.expires_ms, 600_000);
        assert_eq!(policy.max_cost_usd, corvid_decimal::Decimal::parse("2500.0").unwrap());
        assert!(policy.irreversible);
        let json = serde_json::to_value(&contract).expect("serialize application contract");
        assert_eq!(
            json["routes"][0]["approval"]["role"],
            serde_json::json!("finance_reviewer")
        );
    }

    #[test]
    fn explicit_upload_mime_overrides_format_default() {
        let contract = contract_for(
            "public type Avatar:
    @upload(mime: \"image/png, image/jpeg\")
    picture: Upload<Image>

public agent set_avatar(a: Avatar) -> String:
    return \"ok\"
",
        );
        let ty = contract.types.iter().find(|t| t.name == "Avatar").unwrap();
        let pic = ty.fields.iter().find(|f| f.name == "picture").unwrap();
        let upload = pic.upload.as_ref().unwrap();
        assert_eq!(
            upload.accepted_mime,
            vec!["image/png".to_string(), "image/jpeg".to_string()]
        );
        assert!(upload.max_bytes.is_none());
    }

    #[test]
    fn page_return_advertises_cursor_pagination() {
        let contract = contract_for(
            "public type Item:
    id: String

tool fetch_page(cursor: String) -> Page<Item>

public agent list_items(cursor: String) -> Page<Item>:
    return fetch_page(cursor)
",
        );
        let agent = contract.agents.iter().find(|a| a.name == "list_items").unwrap();
        let pg = agent.capabilities.pagination.as_ref().expect("pagination present");
        assert_eq!(pg.style, PaginationStyle::Cursor);
        assert_eq!(pg.item_type, "Item");
        assert_eq!(pg.cursor_param.as_deref(), Some("cursor"));
    }

    #[test]
    fn stream_return_advertises_stream_pagination() {
        let contract = contract_for(
            "public agent chat(message: String) -> Stream<String>:
    return stream_answer(message)

tool stream_answer(m: String) -> Stream<String>
",
        );
        let agent = contract.agents.iter().find(|a| a.name == "chat").unwrap();
        let pg = agent.capabilities.pagination.as_ref().expect("pagination present");
        assert_eq!(pg.style, PaginationStyle::Stream);
        assert_eq!(pg.item_type, "String");
        assert!(pg.cursor_param.is_none());
        assert!(agent.capabilities.streaming);
    }

    /// An alias is advertised as the type it stands for, at every depth
    /// and in every position, so no client meets a name it cannot find;
    /// the alias itself is not a contract type.
    #[test]
    fn a_type_written_through_an_alias_is_named_as_the_type_it_stands_for() {
        let contract = contract_for(
            "public type Order:
    id: String

public type Orders = List<Order>
public type Answers = Stream<Order>
public type Label = String

public type Shelf:
    orders: Orders
    maybe: Option<Orders>
    label: Label

tool stream_orders(label: Label) -> Answers

public agent watch(label: Label) -> Answers:
    return stream_orders(label)
",
        );
        assert!(contract.types.iter().all(|t| !["Orders", "Answers", "Label"].contains(&t.name.as_str())));
        let shelf = contract.types.iter().find(|t| t.name == "Shelf").expect("Shelf");
        let named: Vec<(&str, &str)> = shelf.fields.iter().map(|f| (f.name.as_str(), f.type_name.as_str())).collect();
        assert_eq!(named, [("orders", "List<Order>"), ("maybe", "Option<List<Order>>"), ("label", "String")]);
        let agent = contract.agents.iter().find(|a| a.name == "watch").unwrap();
        assert_eq!(agent.inputs[0].type_name, "String");
        assert_eq!(agent.output_type, "Stream<Order>");
        assert!(agent.capabilities.streaming, "an alias of a stream still streams");
        assert_eq!(agent.capabilities.pagination.as_ref().map(|p| p.item_type.as_str()), Some("Order"));
    }

    /// The contract expands aliases over its own declarations
    /// ([`ContractTypes`] says why); the checker resolves every type
    /// reference too. The two must name every field the same way.
    #[test]
    fn contract_names_agree_with_the_checker() {
        let src = "public type Order:
    id: String
    total: Decimal

public type Orders = List<Order>
public type Ledger = Map<String, Orders>
public type Label = String

public type Shelf:
    orders: Orders
    ledger: Ledger
    maybe: Option<Orders>
    outcome: Result<Label, String>
    sealed: Grounded<Order>
    label: Label
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
        let names = ContractTypes::new(&file, &resolved, &checked);
        let symbols = &resolved.symbols;
        let mut compared = 0;
        for decl in &file.decls {
            let Decl::Type(t) = decl else { continue };
            for field in &t.fields {
                let resolved_type = &checked.type_refs[&field.ty.span()];
                let from_checker = resolved_type.display_name_with(&|id| Some(symbols.get(id).name.clone()));
                assert_eq!(names.name(&field.ty), from_checker, "field `{}.{}`", t.name.name, field.name.name);
                compared += 1;
            }
        }
        assert_eq!(compared, 8);
    }

    #[test]
    fn identity_surface_lists_providers_and_session_posture() {
        let contract = contract_for(
            "identity app_users:
    provider google
    provider github
    provider oidc \"https://issuer.example.com/.well-known/openid-configuration\" as corp
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    session:
        lifetime: 24h
        same_site: strict
",
        );
        assert_eq!(contract.identities.len(), 1);
        let id = &contract.identities[0];
        assert_eq!(id.name, "app_users");
        assert_eq!(id.providers.len(), 3);
        assert_eq!(id.providers[0].kind, "google");
        let oidc = id.providers.iter().find(|p| p.kind == "oidc").unwrap();
        assert_eq!(oidc.name, "corp");
        assert!(oidc.discovery_url.as_deref().unwrap().starts_with("https://"));
        // Safe defaults hold, and lifetime parsed from `24h`.
        assert_eq!(id.session.lifetime_secs, Some(24 * 3600));
        assert_eq!(id.session.same_site, "strict");
        assert!(id.session.cookie_secure);
        assert!(id.session.cookie_http_only);
        assert!(id.session.rotate_on_privilege_change);
    }

    #[test]
    fn identity_unsafe_cookie_without_opt_out_is_rejected() {
        let src = "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    session:
        secure: false
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(
            checked.errors.iter().any(|e| matches!(
                e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { .. }
            )),
            "expected an IdentityConfigInvalid error, got {:?}",
            checked.errors
        );
    }

    #[test]
    fn identity_unsafe_cookie_with_opt_out_warns_but_compiles() {
        let src = "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    session:
        secure: false
        insecure_opt_out: true
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(checked.errors.is_empty(), "unexpected errors: {:?}", checked.errors);
        assert!(
            checked.warnings.iter().any(|w| matches!(
                w.kind,
                corvid_types::TypeWarningKind::IdentityInsecureSession { .. }
            )),
            "expected an insecure-session warning"
        );
    }

    #[test]
    fn identity_auto_exposes_auth_routes_with_safeguards() {
        let contract = contract_for(
            "identity app_users:
    provider google
    provider github
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
",
        );
        let id = &contract.identities[0];
        // login + callback per provider (2×2), plus logout + session,
        // plus a link-start per provider (2) and one link-confirm.
        assert_eq!(id.auth_routes.len(), 2 * 2 + 2 + 2 + 1);
        assert!(id
            .auth_routes
            .iter()
            .any(|r| r.path == "/auth/google/login" && r.purpose == "login"));
        assert!(id
            .auth_routes
            .iter()
            .any(|r| r.path == "/auth/github/callback" && r.purpose == "callback"));
        assert!(id.auth_routes.iter().any(|r| r.path == "/auth/logout"));
        assert!(id.auth_routes.iter().any(|r| r.path == "/auth/session"));
        // The mandatory safe-defaults are named in the contract.
        for required in [
            "authorization_code_with_pkce",
            "jwks_signature_verification",
            "secure_http_only_cookies",
            "refresh_token_rotation",
        ] {
            assert!(id.safeguards.iter().any(|s| s == required), "missing {required}");
        }
    }

    #[test]
    fn route_requires_policy_surfaces_and_binds_typed_actor() {
        let contract = contract_for(
            "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    roles:
        admin: \"user:read, user:write\"

traces: none

server admin_api:
    route GET \"/admin\" -> json String requires role(\"admin\"):
        return actor.id
",
        );
        let route = contract.routes.iter().find(|r| r.path == "/admin").unwrap();
        let policy = route.policy.as_ref().expect("policy present");
        assert!(policy.authenticated);
        assert_eq!(policy.roles, vec!["admin".to_string()]);
    }

    #[test]
    fn linking_defaults_to_never_and_exposes_link_routes() {
        let contract = contract_for(
            "identity app_users:
    provider google
    provider github
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
",
        );
        let id = &contract.identities[0];
        // Defaults: confirmation always required, email-match never.
        assert!(id.linking.confirmation_required);
        assert_eq!(id.linking.email_match, "never");
        // A link-start route per provider, plus one shared confirm.
        assert!(id
            .auth_routes
            .iter()
            .any(|r| r.path == "/auth/link/google/start" && r.purpose == "link_start"));
        assert!(id
            .auth_routes
            .iter()
            .any(|r| r.path == "/auth/link/confirm" && r.purpose == "link_confirm"));
        // The never-silent-merge guarantees are named in the contract.
        for g in ["explicit_link_confirmation", "no_silent_email_merge", "link_audit_trail"] {
            assert!(id.safeguards.iter().any(|s| s == g), "missing {g}");
        }
    }

    #[test]
    fn linking_verified_domain_surfaces_domains() {
        let contract = contract_for(
            "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    linking:
        email_match: verified_domain
        verified_domains: \"example.com, corp.example.com\"
",
        );
        let linking = &contract.identities[0].linking;
        assert_eq!(linking.email_match, "verified_domain");
        assert_eq!(
            linking.verified_domains,
            vec!["example.com".to_string(), "corp.example.com".to_string()]
        );
    }

    #[test]
    fn linking_verified_domain_without_domains_is_rejected() {
        let src = "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    linking:
        email_match: verified_domain
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(
            checked.errors.iter().any(|e| matches!(
                e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { .. }
            )),
            "expected IdentityConfigInvalid, got {:?}",
            checked.errors
        );
    }

    #[test]
    fn linking_malformed_verified_domain_is_rejected() {
        let src = "identity app_users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
    linking:
        email_match: verified_domain
        verified_domains: \"https://example.com/path\"
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(
            checked.errors.iter().any(|e| matches!(
                e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { .. }
            )),
            "expected IdentityConfigInvalid for malformed domain, got {:?}",
            checked.errors
        );
    }

    #[test]
    fn route_requires_without_identity_is_rejected() {
        let src = "server admin_api:
    route GET \"/admin\" -> json String requires authenticated:
        return \"ok\"
";
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        let checked = corvid_types::typecheck(&file, &resolved);
        assert!(
            checked.errors.iter().any(|e| matches!(
                e.kind,
                corvid_types::TypeErrorKind::RoutePolicyWithoutIdentity { .. }
            )),
            "expected RoutePolicyWithoutIdentity, got {:?}",
            checked.errors
        );
    }

    /// Run the front-half of the pipeline and return the checker errors,
    /// asserting the source lexes/parses/resolves cleanly first.
    fn check_errors_of(src: &str) -> Vec<corvid_types::TypeError> {
        let tokens = corvid_syntax::lex(src).expect("lex");
        let (file, perr) = corvid_syntax::parse_file(&tokens);
        assert!(perr.is_empty(), "parse: {perr:?}");
        let resolved = corvid_resolve::resolve(&file);
        corvid_types::typecheck(&file, &resolved).errors
    }

    #[test]
    fn identity_with_oauth_provider_but_no_provisioning_is_rejected() {
        // The whole point of slice 52e: an OAuth block must state its
        // first-login posture — omission is a compile error, never a
        // silent open-registration default.
        let errors = check_errors_of("identity users:\n    provider google\n");
        assert!(
            errors.iter().any(|e| matches!(
                e.kind,
                corvid_types::TypeErrorKind::FirstLoginPolicyRequired { .. }
            )),
            "expected FirstLoginPolicyRequired, got {errors:?}"
        );
    }

    #[test]
    fn identity_provisioning_open_with_fixed_tenant_compiles() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n",
        );
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    #[test]
    fn identity_provisioning_invited_from_invitation_compiles() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: invited\n        tenant: from_invitation\n",
        );
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    #[test]
    fn identity_provisioning_approval_required_is_rejected_until_supported() {
        // `approval_required` parses so the checker can name it, but the
        // runtime cannot execute durable approval yet — reject rather
        // than silently degrade to a weaker posture.
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: approval_required\n        tenant: fixed(\"public\")\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("approval_required")
            )),
            "expected an approval_required rejection, got {errors:?}"
        );
    }

    #[test]
    fn identity_provisioning_from_invitation_requires_invited_mode() {
        // A tenant read from an invitation makes no sense without an
        // invitation gate.
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: from_invitation\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("from_invitation")
            )),
            "expected a from_invitation/invited mismatch, got {errors:?}"
        );
    }

    #[test]
    fn identity_provisioning_claim_mapping_empty_allowlist_is_rejected() {
        // An empty allowlist would trust any claim value.
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: from_claim(\"org_id\") allow \"\"\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("allow")
            )),
            "expected an empty-allowlist rejection, got {errors:?}"
        );
    }

    #[test]
    fn provisioning_without_a_provider_is_rejected() {
        // A provisioning policy with nothing to provision can never
        // fire; flag it rather than let it read as if in force. (Also
        // trips the no-providers error — both are IdentityConfigInvalid.)
        let errors = check_errors_of(
            "identity users:\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("provisioning")
            )),
            "expected a provisioning-without-provider rejection, got {errors:?}"
        );
    }

    #[test]
    fn a_declared_role_and_permission_referenced_by_a_route_compiles() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        admin: \"refund:write, user:read\"\n\ntraces: none\n\nserver api:\n    route GET \"/admin\" -> json String requires role(\"admin\") and permission(\"refund:write\"):\n        return actor.id\n",
        );
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    #[test]
    fn requires_an_undeclared_role_is_rejected() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        admin: \"user:read\"\n\ntraces: none\n\nserver api:\n    route GET \"/x\" -> json String requires role(\"superadmin\"):\n        return actor.id\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::RoutePolicyUndeclaredAuthority { kind, name, .. }
                    if *kind == "role" && name == "superadmin"
            )),
            "expected an undeclared-role rejection, got {errors:?}"
        );
    }

    #[test]
    fn requires_an_undeclared_permission_is_rejected() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        admin: \"user:read\"\n\ntraces: none\n\nserver api:\n    route GET \"/x\" -> json String requires permission(\"refund:write\"):\n        return actor.id\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::RoutePolicyUndeclaredAuthority { kind, name, .. }
                    if *kind == "permission" && name == "refund:write"
            )),
            "expected an undeclared-permission rejection, got {errors:?}"
        );
    }

    #[test]
    fn default_role_must_reference_a_declared_role() {
        let errors = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n        default_role: member\n    roles:\n        admin: \"user:read\"\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("default_role")
            )),
            "expected a default_role rejection, got {errors:?}"
        );
    }

    #[test]
    fn a_duplicate_role_and_an_empty_role_are_rejected() {
        let dup = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        admin: \"user:read\"\n        admin: \"user:write\"\n",
        );
        assert!(
            dup.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("duplicate role")
            )),
            "expected a duplicate-role rejection, got {dup:?}"
        );
        let empty = check_errors_of(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        ghost: \"\"\n",
        );
        assert!(
            empty.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::IdentityConfigInvalid { message, .. }
                    if message.contains("grants no permissions")
            )),
            "expected an empty-role rejection, got {empty:?}"
        );
    }

    #[test]
    fn a_valid_connector_compiles() {
        let errors = check_errors_of(
            "connector github:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"https://api.github.com\"\n    auth: bearer(secret(\"GITHUB_TOKEN\"))\n    retry: 3\n    modes: [real]\n    operation get_repo(owner: String, repo: String) -> String uses http_read:\n        GET \"/repos/{owner}/{repo}\"\n",
        );
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    #[test]
    fn connector_non_absolute_base_url_is_rejected() {
        let errors = check_errors_of(
            "connector svc:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"api.example.com\"\n    operation ping() -> String:\n        GET \"/ping\"\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::ConnectorConfigInvalid { message, .. }
                    if message.contains("base_url")
            )),
            "expected a base_url rejection, got {errors:?}"
        );
    }

    #[test]
    fn connector_path_placeholder_must_reference_a_parameter() {
        let errors = check_errors_of(
            "connector svc:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"https://svc.example.com\"\n    operation get(id: String) -> String:\n        GET \"/items/{itemId}\"\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::ConnectorConfigInvalid { message, .. }
                    if message.contains("itemId")
            )),
            "expected an unknown-placeholder rejection, got {errors:?}"
        );
    }

    #[test]
    fn connector_duplicate_operation_and_zero_retry_rejected() {
        let dup = check_errors_of(
            "connector svc:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"https://svc.example.com\"\n    operation ping() -> String:\n        GET \"/ping\"\n    operation ping() -> String:\n        GET \"/ping2\"\n",
        );
        assert!(
            dup.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::ConnectorConfigInvalid { message, .. }
                    if message.contains("duplicate operation")
            )),
            "expected a duplicate-operation rejection, got {dup:?}"
        );
        let retry = check_errors_of(
            "connector svc:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"https://svc.example.com\"\n    retry: 0\n    operation ping() -> String:\n        GET \"/ping\"\n",
        );
        assert!(
            retry.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::ConnectorConfigInvalid { message, .. }
                    if message.contains("retry: 0")
            )),
            "expected a zero-retry rejection, got {retry:?}"
        );
    }

    #[test]
    fn connector_body_must_reference_a_parameter() {
        let errors = check_errors_of(
            "connector svc:\n    timeout: 10s\n    redirects: never\n    published: no\n    base_url: \"https://svc.example.com\"\n    operation post(id: String) -> String uses http_write:\n        POST \"/items\" body payload\n",
        );
        assert!(
            errors.iter().any(|e| matches!(
                &e.kind,
                corvid_types::TypeErrorKind::ConnectorConfigInvalid { message, .. }
                    if message.contains("payload")
            )),
            "expected a body-param rejection, got {errors:?}"
        );
    }

    /// An `Upload<Audio>` accepts every format `transcribe` decodes, so a
    /// recording a speech model can hear is never refused at the upload.
    #[test]
    fn an_audio_upload_accepts_every_format_transcribe_decodes() {
        let accepted = default_mime_for_format("Audio");
        for format in ["audio/mpeg", "audio/wav", "audio/ogg", "audio/flac"] {
            assert!(accepted.iter().any(|mime| mime == format), "{format} is accepted: {accepted:?}");
        }
    }

    #[test]
    fn private_agents_are_not_in_the_contract() {
        let contract = contract_for(
            "\
agent internal_helper(x: String) -> String:
    return x
",
        );
        assert!(contract.agents.is_empty(), "private agents must not leak");
    }

    /// Each action says whether it takes a retry key: one that needs a
    /// sign-in and answers once does; one that answers a stream, or needs
    /// no sign-in, does not, and neither does any action of a program that
    /// declares no `retries answered for:`.
    #[test]
    fn each_action_says_whether_it_takes_a_retry_key() {
        let program = |server: &str| {
            format!("identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n\naction move_card(card: Int) -> String requires authenticated:\n    return \"moved\"\n\naction count(from: Int) -> Stream<Int> requires authenticated:\n    yield from\n\naction ping() -> String requires anyone:\n    return \"pong\"\n{server}")
        };
        let keys = |contract: &ApplicationContract| {
            contract.actions.iter().map(|action| (action.callable.name.clone(), action.retry_key.clone())).collect::<Vec<_>>()
        };
        let declared = contract_for(&program("\ntraces: none\n\nserver app:\n    retries answered for: 24 hours\n"));
        assert_eq!(
            keys(&declared),
            vec![("move_card".to_string(), Some("Idempotency-Key".to_string())), ("count".to_string(), None), ("ping".to_string(), None)]
        );
        let json = serde_json::to_value(&declared).unwrap();
        assert_eq!(json["actions"][0]["retry_key"], "Idempotency-Key");
        assert!(json["actions"][1].get("retry_key").is_none(), "a streamed action lists no key: {}", json["actions"][1]);
        let undeclared = contract_for(&program(""));
        assert!(keys(&undeclared).iter().all(|(_, key)| key.is_none()), "{:?}", keys(&undeclared));
    }
}
