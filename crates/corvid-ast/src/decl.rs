//! Top-level declarations — what appears at the root of a `.cor` file.

use crate::effect::{BackpressurePolicy, Effect, EffectConstraint, EffectDecl, EffectRow};
use crate::expr::{BinaryOp, Expr};
use crate::span::{Ident, Span};
use crate::stmt::Block;
use crate::ty::{Field, OwnershipAnnotation, Param, TypeRef, UploadSpec};
use serde::{Deserialize, Serialize};

/// A full `.cor` source file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct File {
    pub decls: Vec<Decl>,
    pub span: Span,
}

/// Any top-level declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Decl {
    Import(ImportDecl),
    Type(TypeDecl),
    Store(StoreDecl),
    /// `table Name:` stored record type (B09).
    Table(TableDecl),
    /// `database name:` engine, location and tables (B09).
    Database(DatabaseDecl),
    Tool(ToolDecl),
    Prompt(PromptDecl),
    Agent(AgentDecl),
    /// `fn name(params) -> Ty:` — pure function (slice 45r). The
    /// fourth callable kind: statically EFFECT-FREE (the checker
    /// rejects tool/prompt/agent calls and effectful builtins in
    /// the body), synchronous in semantics, callable from
    /// `@deterministic` contexts and everywhere agents can call.
    Fn(FnDecl),
    Eval(EvalDecl),
    Test(TestDecl),
    Fixture(FixtureDecl),
    Mock(MockDecl),
    /// `extend T:` block attaching methods to a user type.
    Extend(ExtendDecl),
    /// `effect Name:` dimensional effect declaration.
    Effect(EffectDecl),
    /// `model Name:` typed-model-substrate declaration (Phase 20h).
    /// A catalog entry for an LLM the project can dispatch to.
    Model(ModelDecl),
    /// `server Name:` backend route declaration.
    Server(ServerDecl),
    /// `schedule "cron" zone "Area/City" -> job(args)` durable cron trigger.
    Schedule(ScheduleDecl),
    /// `identity Name:` authenticated-user surface (slice 51g).
    Identity(IdentityDecl),
    /// `connector Name:` protocol-typed integration surface (slice 52g).
    Connector(ConnectorDecl),
    /// `traces: none`, or a `traces:` block saying where a served
    /// program keeps its run traces and for how long (lineage L3).
    Traces(TracesDecl),
}

impl Decl {
    pub fn span(&self) -> Span {
        match self {
            Decl::Import(d) => d.span,
            Decl::Type(d) => d.span,
            Decl::Store(d) => d.span,
            Decl::Table(d) => d.record.span,
            Decl::Database(d) => d.span,
            Decl::Traces(d) => d.span,
            Decl::Tool(d) => d.span,
            Decl::Prompt(d) => d.span,
            Decl::Agent(d) => d.span,
            Decl::Fn(d) => d.span,
            Decl::Eval(d) => d.span,
            Decl::Test(d) => d.span,
            Decl::Fixture(d) => d.span,
            Decl::Mock(d) => d.span,
            Decl::Extend(d) => d.span,
            Decl::Effect(d) => d.span,
            Decl::Model(d) => d.span,
            Decl::Server(d) => d.span,
            Decl::Schedule(d) => d.span,
            Decl::Identity(d) => d.span,
            Decl::Connector(d) => d.span,
        }
    }
}

/// The authenticated-user surface (slice 51g):
///
/// ```text
/// identity app_users:
///     provider google
///     provider github
///     provider oidc "https://issuer.example.com" as corp_sso
///     session:
///         lifetime: 24h
///         same_site: strict
///         rotate_on_privilege_change: true
/// ```
///
/// The declaration names the identity providers a program accepts and
/// configures the login session. Every OAuth safe-default is the
/// default and mandatory: Authorization Code + PKCE, signed/expiring
/// state, OIDC nonce, JWKS verification, secure http-only cookies,
/// rotation on privilege change. Making a cookie insecure or
/// `same_site: none` requires a loud explicit opt-out; the checker
/// rejects it otherwise. The login session (identity) is deliberately
/// separate from connector workspace tokens (slice 51j).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentityDecl {
    pub name: Ident,
    pub providers: Vec<IdentityProvider>,
    #[serde(default)]
    pub session: Option<SessionConfig>,
    /// Account-linking policy (slice 51i). `None` = the mandatory
    /// defaults: explicit-confirmation linking, and email-match NEVER
    /// silently merges accounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linking: Option<LinkingConfig>,
    /// First-login provisioning policy (slice 52e). REQUIRED when the
    /// block declares OAuth providers — there is NO silent default. When
    /// providers are present and this is `None`, the checker raises
    /// `E5210 First-login policy required`, so a program cannot back into
    /// open-registration by omission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provisioning: Option<ProvisioningPolicy>,
    /// Role → permission declarations (slice 52f). Each names a role and
    /// the permissions it grants; `requires role("...")` /
    /// `requires permission("...")` on a route must reference a name
    /// declared here, and an actor's effective permissions are the union
    /// of its roles' permission sets. `None`/empty when the app gates
    /// only on `authenticated`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<RoleDecl>,
    /// How long a person may grant an assistant authority (B11). `None`:
    /// no grant can be issued, and assistants act only inside the
    /// person's session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delegation: Option<DelegationPolicy>,
    /// `encryption: key(secret("NAME"))`, with `previous:` while rotating
    /// (user credentials C3a): the key a kept provider token is sealed
    /// under in the server's store. Required when any provider declares
    /// `keep_token:`, the same form a `database` block uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<DatabaseEncryption>,
    pub span: Span,
}

/// One `name: "perm, perm"` entry in an identity block's `roles:`
/// declaration (slice 52f).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleDecl {
    pub name: String,
    pub permissions: Vec<String>,
    pub span: Span,
}

impl IdentityDecl {
    /// Each declared role and the permissions it grants, the mapping every
    /// Corvid server reads an actor's effective permissions by.
    pub fn role_permissions(&self) -> std::collections::BTreeMap<String, Vec<String>> {
        self.roles.iter().map(|role| (role.name.clone(), role.permissions.clone())).collect()
    }
}

/// First-login provisioning policy (slice 52e). How an unknown verified
/// OAuth subject becomes an actor, and how its tenant is assigned. Both
/// are explicit — no consequential default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProvisioningPolicy {
    pub first_login: FirstLoginPolicy,
    pub tenant: TenantAssignment,
    /// The role a newly provisioned actor receives when no other source
    /// assigns one (slice 52f). `None` = least privilege: an open signup
    /// gets NO role and can reach only `authenticated` routes until
    /// granted one. Granting authority is never silent — a default role
    /// must be named explicitly. Must reference a declared role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_role: Option<String>,
    pub span: Span,
}

/// What happens when a first-time OAuth login presents a verified
/// subject that is not yet linked to any actor (slice 52e).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FirstLoginPolicy {
    /// `open` — public signup: the unknown verified subject is
    /// auto-provisioned into a new actor.
    Open,
    /// `invited` — the unknown subject is provisioned ONLY if it matches
    /// a pre-existing invitation; otherwise the login is refused.
    Invited,
    /// `approval_required` — provisioning waits on durable approval
    /// (slice 52f). Parsed so the checker can name it, but REJECTED
    /// until 52f: the runtime cannot yet execute it, and a policy is
    /// never silently degraded to a weaker one.
    ApprovalRequired,
}

/// How a newly provisioned actor's tenant is assigned (slice 52e). Never
/// a bare, caller-controlled ID-token claim.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TenantAssignment {
    /// `tenant: fixed("<id>")` — a constant from application config.
    Fixed(String),
    /// `tenant: from_invitation` — the tenant recorded on the verified
    /// invitation (only valid with `first_login: invited`).
    FromInvitation,
    /// `tenant: from_claim("<claim>") allow "<a>, <b>"` — an explicitly
    /// configured issuer claim, constrained to a mandatory allowlist; an
    /// unlisted claim value is refused.
    ClaimMapping { claim: String, allowlist: Vec<String> },
}

/// Account-linking configuration (slice 51i). Linking two providers to
/// one account ALWAYS runs the explicit-confirmation flow (sign in →
/// start link → authenticate the new provider → confirm ownership →
/// approve → audit) — that is structural and cannot be turned off. The
/// only knob is how email matches across providers are treated, which
/// defaults to `never` (no automatic association at all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkingConfig {
    pub email_match: EmailMatchPolicy,
    /// Verified domains the operator controls, for
    /// `email_match: verified_domain`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verified_domains: Vec<String>,
    pub span: Span,
}

impl Default for LinkingConfig {
    fn default() -> Self {
        Self {
            email_match: EmailMatchPolicy::Never,
            verified_domains: Vec::new(),
            span: Span::new(0, 0),
        }
    }
}

/// How a same-email account on a different provider is treated when a
/// user signs in (slice 51i). Neither value ever performs a silent
/// merge: `Never` ignores the match entirely; `VerifiedDomain` may
/// only OFFER a link within an operator-verified domain, and the
/// explicit-confirmation flow still runs before anything is linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmailMatchPolicy {
    Never,
    VerifiedDomain,
}

impl EmailMatchPolicy {
    pub fn wire_name(&self) -> &'static str {
        match self {
            EmailMatchPolicy::Never => "never",
            EmailMatchPolicy::VerifiedDomain => "verified_domain",
        }
    }
}

/// One configured identity provider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdentityProvider {
    pub kind: ProviderKind,
    /// `keep_token: scopes("repo", ...)` under the provider (user
    /// credentials C2): sign-in asks for these scopes and keeps the access
    /// token the provider returns, for `by.token("<provider>")`. `None`:
    /// sign-in keeps nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_token: Option<KeepToken>,
    pub span: Span,
}

/// The scopes a provider's kept token is asked for (user credentials C2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeepToken {
    pub scopes: Vec<String>,
    /// `, refreshed` (user credentials C3b): sign-in asks for offline
    /// access and keeps the refresh token too, so an expired token is
    /// renewed when it is read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refreshed: bool,
    pub span: Span,
}

/// The environment variable a provider's OAuth client id is read from,
/// by the provider's wire name: `CORVID_OAUTH_<NAME>_CLIENT_ID`.
pub fn oauth_client_id_var(provider_name: &str) -> String {
    format!("CORVID_OAUTH_{}_CLIENT_ID", oauth_env_key(provider_name))
}

/// The environment variable a provider's OAuth client secret is read
/// from: `CORVID_OAUTH_<NAME>_CLIENT_SECRET`.
pub fn oauth_client_secret_var(provider_name: &str) -> String {
    format!("CORVID_OAUTH_{}_CLIENT_SECRET", oauth_env_key(provider_name))
}

fn oauth_env_key(provider_name: &str) -> String {
    provider_name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
        .collect()
}

/// The provider kind. The named set is fixed (and complete — no
/// narrowing); `Oidc` covers every other standards-compliant issuer
/// via its discovery URL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ProviderKind {
    Google,
    Github,
    Microsoft,
    Apple,
    Discord,
    Slack,
    /// `provider oidc "<discovery-url>" as <alias>` — a generic OIDC
    /// issuer identified by its discovery document and a local alias.
    Oidc { discovery_url: String, alias: Ident },
}

impl ProviderKind {
    /// The stable wire name a route path and the runtime use.
    pub fn wire_name(&self) -> String {
        match self {
            ProviderKind::Google => "google".into(),
            ProviderKind::Github => "github".into(),
            ProviderKind::Microsoft => "microsoft".into(),
            ProviderKind::Apple => "apple".into(),
            ProviderKind::Discord => "discord".into(),
            ProviderKind::Slack => "slack".into(),
            ProviderKind::Oidc { alias, .. } => alias.name.clone(),
        }
    }

    /// The environment variable this provider's OAuth client id is read
    /// from. The one naming rule: `corvid serve` reads it, and a deploy
    /// lists it.
    pub fn client_id_var(&self) -> String {
        oauth_client_id_var(&self.wire_name())
    }

    /// The environment variable this provider's OAuth client secret is
    /// read from.
    pub fn client_secret_var(&self) -> String {
        oauth_client_secret_var(&self.wire_name())
    }

    /// The named provider for a bare `provider <name>`, or `None` when
    /// the name is not a known built-in (the parser then expects the
    /// `oidc "url" as alias` form).
    pub fn from_builtin_name(name: &str) -> Option<ProviderKind> {
        Some(match name {
            "google" => ProviderKind::Google,
            "github" => ProviderKind::Github,
            "microsoft" => ProviderKind::Microsoft,
            "apple" => ProviderKind::Apple,
            "discord" => ProviderKind::Discord,
            "slack" => ProviderKind::Slack,
            _ => return None,
        })
    }
}

/// Login-session configuration for an identity block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionConfig {
    /// Session lifetime in seconds. `None` = the runtime default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetime_secs: Option<u64>,
    pub cookie: CookieConfig,
    /// Rotate the session on any privilege change. Defaults to `true`
    /// and turning it off requires the loud opt-out.
    pub rotate_on_privilege_change: bool,
    pub span: Span,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            lifetime_secs: None,
            cookie: CookieConfig::default(),
            rotate_on_privilege_change: true,
            span: Span::new(0, 0),
        }
    }
}

/// Session-cookie flags. The safe defaults (`secure`, `http_only`,
/// `same_site: lax`) hold unless a loud opt-out flips them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookieConfig {
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    /// The user set an UNSAFE cookie option and acknowledged it with
    /// the explicit `insecure_opt_out: true` key. Without this, the
    /// checker rejects any unsafe cookie choice.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub insecure_opt_out: bool,
}

impl Default for CookieConfig {
    fn default() -> Self {
        Self {
            secure: true,
            http_only: true,
            same_site: SameSite::Lax,
            insecure_opt_out: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameSite {
    Strict,
    Lax,
    None,
}

impl SameSite {
    pub fn wire_name(&self) -> &'static str {
        match self {
            SameSite::Strict => "strict",
            SameSite::Lax => "lax",
            SameSite::None => "none",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduleDecl {
    pub cron: String,
    pub zone: String,
    pub target: Ident,
    pub args: Vec<Expr>,
    #[serde(default)]
    pub effect_row: EffectRow,
    /// `missed:` (schedule policy SP-1): what happens to the runs missed
    /// while the scheduler was down. Required; a schedule without it is
    /// `E0283`, since the source must choose.
    #[serde(default)]
    pub missed: Option<MissedRuns>,
    /// `retries:` (SP-1): how many times a failed run is retried before it
    /// is dead-lettered, `0` included. Required, as `missed:` is.
    #[serde(default)]
    pub retries: Option<u32>,
    pub span: Span,
}

impl ScheduleDecl {
    /// The call each run of the schedule makes, `target(args)`, as if it
    /// were written in the file: the target's name keeps its own span, where
    /// the resolver binds it. An analysis that follows calls (into this file
    /// or into a module it imports) follows a schedule through this, so a
    /// schedule reaches exactly what the same call written in code reaches.
    pub fn target_call(&self) -> Expr {
        Expr::Call { callee: Box::new(self.target_callee()), args: self.args.clone(), span: self.span }
    }

    /// The callee of [`Self::target_call`]: the target's name, as written.
    pub fn target_callee(&self) -> Expr {
        Expr::Ident { name: self.target.clone(), span: self.target.span }
    }
}

/// What a schedule does with the runs it missed (schedule policy SP-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissedRuns {
    /// `missed: skip`: the missed runs never happen.
    Skip,
    /// `missed: run once`: one run stands for all that were missed.
    RunOnce,
    /// `missed: run each, up to N`: each missed run fires, the most recent
    /// `up_to` of them, so a long outage never floods the queue.
    RunEach { up_to: u32 },
}

/// Each schedule's id, in source order: `schedule:<agent>`, with `#2` for
/// a second schedule of one agent. The one rule `corvid graph` and the
/// application contract both name schedules by, so a page links a contract
/// schedule to the same one in the graph.
pub fn schedule_ids<'a>(schedules: impl IntoIterator<Item = &'a ScheduleDecl>) -> Vec<String> {
    let mut per_agent: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    schedules
        .into_iter()
        .map(|schedule| {
            let count = per_agent.entry(schedule.target.name.as_str()).or_insert(0);
            *count += 1;
            match *count {
                1 => format!("schedule:{}", schedule.target.name),
                n => format!("schedule:{}#{n}", schedule.target.name),
            }
        })
        .collect()
}

impl MissedRuns {
    /// The policy as the source writes it after `missed:`, the one wording
    /// every reader shows (`corvid graph`, its document, the console).
    pub fn describe(self) -> String {
        match self {
            Self::Skip => "skip".into(),
            Self::RunOnce => "run once".into(),
            Self::RunEach { up_to } => format!("run each, up to {up_to}"),
        }
    }
}

/// A backend server surface:
///
/// ```text
/// server refund_api:
///     route GET "/orders/{id}" -> json Order:
///         return get_order(path.id)
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerDecl {
    pub name: Ident,
    pub routes: Vec<HttpRouteDecl>,
    /// `runs kept: 168 hours` (durable action runs DR-1): how long a finished
    /// durable run's result stays readable. Declared, never assumed, because
    /// the result can hold a person's data.
    #[serde(default)]
    pub runs_kept: Option<RunRetention>,
    /// `runs at once: 4` (durable run concurrency DC-1): how many durable
    /// runs may be busy at once. Declared, never assumed, because it is a
    /// load and cost choice.
    #[serde(default)]
    pub runs_at_once: Option<RunsAtOnce>,
    /// `retries answered for: 24 hours` (retried action calls RA-1): how
    /// long a call's answer is kept for a retry with the same
    /// `Idempotency-Key`. Declared, because a kept answer is a copy of a
    /// person's data.
    #[serde(default)]
    pub retries_answered: Option<RunRetention>,
    /// `page language: "fr"`: the language the server's pages are written
    /// in, a BCP 47 tag the checker reads as a `Locale` is read. A page
    /// the server sends with no `lang` of its own is given this one.
    /// Declared, never guessed: a guessed language is wrong for every
    /// program not written in it.
    #[serde(default)]
    pub page_language: Option<PageLanguage>,
    /// `timeout: 30s` or `timeout: none`: how long each of the server's
    /// requests may run, from once it is read until its answer starts.
    /// Declared, because too short a limit fails a slow model call and no
    /// limit lets a stuck one hold a runner for ever. A route's or an
    /// action's own `timeout:` replaces it for that one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<RequestTimeout>,
    pub span: Span,
}

/// `timeout: 30s` or `timeout: none` on a server, a route or an action, as
/// written. `seconds` is `None` for `none`, a request with no limit. The
/// checker holds a number of seconds to 1 through 3600, as a connector's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestTimeout {
    pub seconds: Option<u64>,
    pub span: Span,
}

/// How long one request may run, as the source says it: the one rule for
/// which `timeout:` applies, which the checker, the Application Contract
/// and both servers read (`corvid_runtime::request_limit` keeps the clock
/// and the answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RequestLimit {
    /// No server says. The checker warns, and until the warning becomes an
    /// error each server keeps what it did before: `corvid serve` sets no
    /// limit, and a built server reads `CORVID_HANDLER_TIMEOUT_MS`.
    Undeclared,
    /// `timeout: none`: no limit, written where a reader sees it.
    NoLimit,
    /// `timeout: 30s`.
    Seconds(u64),
}

impl RequestLimit {
    /// The limit a `timeout:` line declares, or [`RequestLimit::Undeclared`]
    /// when there is none.
    pub fn declared(line: Option<&RequestTimeout>) -> Self {
        match line {
            None => Self::Undeclared,
            Some(RequestTimeout { seconds: None, .. }) => Self::NoLimit,
            Some(RequestTimeout { seconds: Some(seconds), .. }) => Self::Seconds(*seconds),
        }
    }

    /// The limit a route runs under: its own `timeout:` line when it
    /// declares one, otherwise its server's. It takes the two lines, not
    /// the declarations, so a server holding the parsed program and one
    /// holding the lowered one ask the same rule.
    pub fn for_route(server: Option<&RequestTimeout>, own: Option<&RequestTimeout>) -> Self {
        Self::declared(own.or(server))
    }

    /// The limit an action runs under: its own `timeout:` when it declares
    /// one, otherwise the one the program's servers declare, since every
    /// server answers the action. `None` when the servers declare different
    /// limits and the action declares none of its own, which the checker
    /// refuses.
    pub fn for_action<'a>(servers: impl IntoIterator<Item = Option<&'a RequestTimeout>>, own: Option<&RequestTimeout>) -> Option<Self> {
        if own.is_some() {
            return Some(Self::declared(own));
        }
        let mut limits = servers.into_iter().map(Self::declared);
        let Some(first) = limits.next() else {
            return Some(Self::Undeclared);
        };
        limits.all(|other| other == first).then_some(first)
    }

    /// The longest of `limits` that one request may run under when it
    /// could be any of them: no limit before any number of seconds, and
    /// [`RequestLimit::Undeclared`] only when none of them is declared. A
    /// request the server cannot tie to one route (a person's approval,
    /// which resumes whichever request it decides) is never cut shorter
    /// than the route it resumes declared.
    pub fn longest(limits: impl IntoIterator<Item = Self>) -> Self {
        limits.into_iter().fold(Self::Undeclared, |longest, limit| match (longest, limit) {
            (Self::NoLimit, _) | (_, Self::NoLimit) => Self::NoLimit,
            (Self::Seconds(a), Self::Seconds(b)) => Self::Seconds(a.max(b)),
            (Self::Undeclared, other) | (other, Self::Undeclared) => other,
        })
    }

    /// The seconds of a declared limit; `None` for no limit or none said.
    pub fn seconds(self) -> Option<u64> {
        match self {
            Self::Seconds(seconds) => Some(seconds),
            Self::Undeclared | Self::NoLimit => None,
        }
    }
}

/// `page language: "fr"`, as written: the tag and where it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageLanguage {
    pub tag: String,
    pub span: Span,
}

/// How many durable runs may be busy at once: `runs at once: 4`, as
/// written. The checker holds it to 1 through 256, as `parallel for`'s
/// `at most` is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunsAtOnce {
    pub count: i64,
    pub span: Span,
}

/// How long a finished durable run stays readable: `runs kept: 168 hours`,
/// a duration literal as written, read by `corvid_types::run_retention`, the
/// one rule the checker and the lowering share.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRetention {
    pub count: String,
    pub unit: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HttpRouteDecl {
    pub method: HttpMethod,
    pub path: String,
    pub path_params: Vec<RoutePathParam>,
    #[serde(default)]
    pub query_ty: Option<TypeRef>,
    #[serde(default)]
    pub body_ty: Option<TypeRef>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub form_encoded: bool,
    /// Explicit multipart boundary policy for a direct
    /// `body Upload<Format>` route. Upload routes must declare this
    /// policy; the runtime never invents a hidden size limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload: Option<UploadSpec>,
    /// Complete source-declared policy for any `approve` boundary
    /// reachable from this route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<crate::ty::ApprovalSpec>,
    pub response: RouteResponse,
    #[serde(default)]
    pub effect_row: EffectRow,
    /// Authentication/authorization policy (slice 51h): `requires
    /// authenticated`, `requires role("admin")`, `requires
    /// permission("refund:write")`. `None` = a public route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<RoutePolicy>,
    /// `verified stripe(secret: "...", within: 5 minutes)` (verified
    /// webhooks, B16): the request is a provider's signed call, checked
    /// before the body is decoded. `None` = an ordinary route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<WebhookVerification>,
    /// `timeout:` as the route's first line: replaces the server's limit
    /// for this route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<RequestTimeout>,
    pub body: Block,
    pub span: Span,
}

/// A route's `verified <scheme>(secret: "<NAME>", within: <duration>)`
/// clause, or `replays: accepted` for a scheme that signs no time. The
/// checker validates the scheme, the window and the pairing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebhookVerification {
    /// The signing scheme, as written (`stripe`).
    pub scheme: Ident,
    /// The name the signing secret is read by at startup.
    pub secret: String,
    /// How replays are handled; `None` when the source said neither.
    pub replay: Option<WebhookReplay>,
    pub span: Span,
}

/// How a verified route treats a recorded request sent again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebhookReplay {
    /// `within: 5 minutes`: the signed time must be this close to the
    /// clock. The number and unit as written.
    Within { count: String, unit: String, span: Span },
    /// `replays: accepted`: the scheme signs no time, and the source
    /// takes on that a recorded request can be sent again.
    Accepted { span: Span },
}

/// A route's auth policy (slice 51h). Any of the three may be present;
/// naming a role or permission implies `authenticated`. The checker
/// requires an `identity` block to be in scope for any non-empty
/// policy, and binds a typed `actor` local in the route body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct RoutePolicy {
    /// `requires authenticated` — a valid login session must be present.
    pub authenticated: bool,
    /// `requires role("...")` — the actor must hold every listed role.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
    /// `requires permission("...")` — the actor must hold every listed
    /// permission.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    pub span: Span,
}

impl RoutePolicy {
    /// Any auth requirement at all — a role/permission implies auth.
    pub fn requires_auth(&self) -> bool {
        self.authenticated || !self.roles.is_empty() || !self.permissions.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    /// A connector operation that reads a resource's status and headers
    /// without its body. A route never declares it: `corvid serve`
    /// answers `HEAD` from the route's `GET`.
    Head,
    /// A connector operation that asks what a resource allows. A route
    /// never declares it: the server answers `OPTIONS` from its routes
    /// and CORS policy.
    Options,
}

/// A protocol-typed connector (slice 52g): a declarative, zero-glue
/// integration with an external HTTP API. The connector declares its
/// base URL, authentication (via `secret(...)` references — never a
/// literal), and reliability posture; each `operation` inside it is a
/// tool with a declarative HTTP body, so effects, budgets, approval,
/// replay, and injection-taint all compose through the ordinary
/// machinery. Lowers onto the Phase 41 connector runtime.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorDecl {
    pub name: Ident,
    /// `base_url: "https://api.example.com"` — the API root every
    /// operation path is joined to. `None` when the connector declares
    /// `hosts: allowed_hosts` instead: each operation then takes its URL
    /// as a parameter, and any host the project's `[http] allow` permits
    /// may be called. The parser requires exactly one of the two.
    pub base_url: Option<String>,
    /// `auth: ...` — how each request authenticates. `None` = an
    /// unauthenticated (public) API.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<ConnectorAuth>,
    /// `retry: N` — retry a failed idempotent operation up to N times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<u64>,
    /// `rate_limit: N per <window>` — client-side rate limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit: Option<RateLimitConfig>,
    /// `circuit_breaker: N` — trip after N consecutive failures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circuit_breaker: Option<u64>,
    /// `timeout: <n>s` — how long one request may take, from connecting
    /// to the last byte of the response. Required: there is no default
    /// timeout, so omitting it is a compile error. An operation may
    /// override it with its own `timeout:`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    /// `redirects: never | same_host | allowed_hosts` — which redirects
    /// a request follows. Required, like `timeout`: where a request may
    /// be sent next is a security decision, never a default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirects: Option<RedirectPolicy>,
    /// `published: yes | no` — whether the published Application
    /// Contract (`/.well-known/corvid`) lists this connector: its name,
    /// URL, paths and protocol. Required: which outside services an app
    /// calls, and where, is a security decision, never a default.
    /// `None` only while the checker reports the missing line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<bool>,
    /// `modes: [mock, replay, real]` — the execution modes this
    /// connector is ALLOWED to run in (slice 52g-3b). There is no
    /// default: a connector must declare its allowed modes, and the
    /// deployment selects exactly one from this set at start
    /// (`corvid dev --mode mock`). Whether an operation reaches a real
    /// external provider is a consequential choice, so it is never a
    /// silent default — omitting `modes` is a compile error.
    pub modes: Vec<ConnectorMode>,
    pub operations: Vec<OperationDecl>,
    #[serde(default)]
    pub visibility: Visibility,
    pub span: Span,
}

impl ConnectorDecl {
    /// The timeout one of this connector's operations runs under: the
    /// operation's own `timeout:` when it declares one, otherwise the
    /// connector's. The one place the rule lives; IR lowering and the
    /// Application Contract both call it.
    pub fn operation_timeout_secs(&self, operation: &OperationDecl) -> Option<u64> {
        operation.timeout_secs.or(self.timeout_secs)
    }
}

/// How a streamed connector response frames its events.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreamFormat {
    /// `text/event-stream`: each event's `data:` lines are one JSON value.
    ServerSentEvents,
    /// One JSON value per line (NDJSON).
    JsonLines,
}

impl StreamFormat {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ServerSentEvents => "server_sent_events",
            Self::JsonLines => "json_lines",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::ServerSentEvents, Self::JsonLines].into_iter().find(|f| f.as_str() == name)
    }
}

/// Which redirects a connector's requests follow. Every policy keeps the
/// SSRF block, never sends the credential to another origin, and stops
/// after a fixed number of hops.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedirectPolicy {
    /// A 3xx response is the provider's answer; nothing is followed.
    Never,
    /// Follow a redirect only to the request's own scheme, host and port.
    SameHost,
    /// Follow a redirect to any host the project's `[http] allow` permits.
    AllowedHosts,
}

impl RedirectPolicy {
    pub const ALL: [RedirectPolicy; 3] = [Self::Never, Self::SameHost, Self::AllowedHosts];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::SameHost => "same_host",
            Self::AllowedHosts => "allowed_hosts",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|policy| policy.as_str() == name)
    }
}

/// An execution mode a connector is allowed to run in (slice 52g-3b).
/// The allowed set is declared in source (`modes: [...]`); the
/// deployment selects one. `mock` serves declared `mock` payloads;
/// `replay` serves a recorded cassette; `real` reaches the external
/// provider (and additionally requires explicit credentials + policy
/// approval at deploy time).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorMode {
    Mock,
    Replay,
    Real,
}

impl ConnectorMode {
    /// The mode a `--mode` flag or `CORVID_CONNECTOR_MODE` names.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Mock, Self::Replay, Self::Real].into_iter().find(|m| m.as_str() == name)
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mock => "mock",
            Self::Replay => "replay",
            Self::Real => "real",
        }
    }
}

/// How a connector authenticates its requests (slice 52g). Every
/// credential is a [`SecretRef`], resolved from the secret surface at
/// runtime and never written into a trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorAuth {
    /// `auth: bearer(secret("TOKEN"))` — `Authorization: Bearer <token>`.
    Bearer(SecretRef),
    /// `auth: header("X-Api-Key", secret("KEY"))` — a custom header.
    Header { name: String, value: SecretRef },
    /// `auth: basic(secret("USER"), secret("PASS"))` — HTTP Basic.
    Basic { username: SecretRef, password: SecretRef },
}

impl ConnectorAuth {
    /// The names of the secrets this auth reads, in order: what the checker
    /// validates and what startup must find in the secret store. The lowered
    /// form answers the same (`IrConnectorAuth::secret_names`); a test
    /// holds the two equal for every form.
    pub fn secret_names(&self) -> Vec<&str> {
        match self {
            Self::Bearer(secret) => vec![&secret.name],
            Self::Header { value, .. } => vec![&value.name],
            Self::Basic { username, password } => vec![&username.name, &password.name],
        }
    }
}

/// An operation's own credential, taken from one of its parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationAuth {
    /// `auth: bearer(token)` — `Authorization: Bearer <token>`, where
    /// `token` is a `Secret` parameter of the operation.
    Bearer(Ident),
}

impl OperationAuth {
    /// The parameter the credential comes from.
    pub fn param(&self) -> &Ident {
        match self {
            OperationAuth::Bearer(param) => param,
        }
    }
}

/// A `secret("NAME")` reference (slice 52g) — the name of a secret the
/// runtime resolves from its configured secret store. The value is never
/// a literal in source and never enters a trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretRef {
    pub name: String,
    pub span: Span,
}

/// A client-side rate limit: `rate_limit: <limit> per <window_secs>s`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitConfig {
    pub limit: u64,
    pub window_secs: u64,
}

/// One `operation` inside a connector (slice 52g): a tool whose body is a
/// declarative HTTP request. Its effect row (`uses ...`) makes budgets /
/// approval / replay / taint compose; its response is mapped to a typed
/// return or a typed error per status.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    pub effect: Effect,
    #[serde(default)]
    pub effect_row: EffectRow,
    pub method: HttpMethod,
    /// The request path, joined to the connector `base_url`. May contain
    /// `{param}` placeholders bound from the operation's parameters.
    /// Empty when the request line names a URL parameter instead.
    pub path: String,
    /// `GET url` — the `String` parameter holding the whole URL, on a
    /// connector that declares `hosts: allowed_hosts`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_param: Option<Ident>,
    /// `response: text` — read the response body as text rather than
    /// JSON, for pages and other non-JSON answers; the body type is
    /// `String`.
    #[serde(default)]
    pub response_text: bool,
    /// `streams: server_sent_events | json_lines` — how a `Stream<T>`
    /// operation's response arrives, one event at a time. Required when
    /// the operation returns a `Stream`, refused otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streams: Option<StreamFormat>,
    /// `streams: server_sent_events until "[DONE]"` — the event data that
    /// ends the stream cleanly, for providers that close with a sentinel
    /// that is not JSON.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stream_until: Option<String>,
    /// `body <param>` (JSON) or `form <param>` (form-encoded) — the
    /// parameter carrying the request body, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<OperationBody>,
    /// `query <param>` — a record parameter whose fields become the
    /// request's query parameters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<Ident>,
    /// `header "Name": value` lines, in source order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<OperationHeader>,
    /// `on status <code> -> Variant` — map a response status to a typed
    /// error variant instead of the success return.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub error_map: Vec<StatusErrorMapping>,
    /// `on failure -> Variant` — every way the call can fail without an
    /// answer the operation maps (a refused URL, a timeout, a network
    /// error, an unmapped status, a response that does not match the
    /// declared type) becomes this variant of the `Result`'s error type,
    /// carrying the reason when the variant has one `String` field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_failure: Option<Ident>,
    /// `auth: bearer(token)` on the operation — this call's own
    /// credential, from one of its `Secret` parameters, in place of the
    /// connector's `auth:`: a call made as the signed-in person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<OperationAuth>,
    /// `timeout: <n>s` on the operation — overrides the connector's
    /// timeout for this operation only (a slow upload, a long report).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
    /// `mock: <expr>` — the payload this operation returns in `mock`
    /// mode (slice 52g-3b). The expression must produce the operation's
    /// return type. When `mock` is one of the connector's allowed
    /// modes, every operation must declare one, so mock mode is fully
    /// serveable without a recorded cassette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mock: Option<Expr>,
    /// A finite, checked long-running provider protocol. The first
    /// request above submits work; this declares how Corvid observes it
    /// until an explicit terminal state or deadline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<ProviderProtocolDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderProtocolDecl {
    pub statuses: Vec<Ident>,
    pub initial: Ident,
    pub terminal: Vec<Ident>,
    pub deadline_secs: u64,
    pub deadline_target: Ident,
    pub idempotency: ProtocolIdempotency,
    pub poll: ProtocolPoll,
    /// `cancel <METHOD> "<path>"` — the provider's own cancellation
    /// endpoint (slice 52h-3). OPTIONAL, and its absence is meaningful:
    /// without it Corvid cannot un-create a submitted provider job, so
    /// cancelling a submitted intent DETACHES (records and stops
    /// awaiting) instead of compensating. Declaring it is what makes
    /// real compensation possible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancel: Option<ProtocolCancel>,
    pub interval: ProtocolPollInterval,
    /// What happens to an IN-FLIGHT intent when this declaration changes
    /// under it. A submitted intent means a real provider
    /// job exists that Corvid cannot un-create, so this is a consequential
    /// decision the source must make: omitting it is a compile error, not
    /// a default.
    pub on_protocol_change: ProtocolChangePolicy,
    pub states: Vec<ProtocolStateDecl>,
    pub span: Span,
}

/// The declared resume posture for an intent whose protocol changed
/// under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtocolChangePolicy {
    /// Do not resume across a change. The intent stays checkpointed,
    /// nothing is re-submitted or re-walked, and a human decides what the
    /// provider job should become.
    Refuse,
    /// Resume under the new declaration — but only when the recorded state
    /// still exists in it. A resume that cannot find its own state is not
    /// a resume, so it refuses anyway rather than guessing a starting
    /// point for a job that is already running.
    Resume,
}

impl ProtocolChangePolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refuse => "refuse",
            Self::Resume => "resume",
        }
    }
}

/// The name and revision of the protocol canonical encoding.
///
/// It is versioned because the encoding is DURABLE: it is written into
/// job checkpoints that outlive the process and are read back by a later
/// build. If the encoding ever has to change, old checkpoints must be
/// recognisable as "encoded differently" rather than silently mistaken
/// for a changed protocol — the version line is what makes that
/// distinguishable instead of ambiguous.
/// `v2` adds the idempotency TRANSPORT. Where the intent key travels
/// changes what the provider will recognise, so it is part of the graph —
/// and an intent checkpointed under `v1` cannot be compared field-for-
/// field against a `v2` encoding, which is exactly what the version line
/// makes visible instead of mysterious.
pub const PROTOCOL_CANONICAL_ENCODING: &str = "corvid.protocol.canonical.v2";

/// The hash used to condense a canonical encoding into a fingerprint.
/// Named in the fingerprint itself (`sha256:<hex>`) so a stored value is
/// self-describing rather than an anonymous hex blob.
pub const PROTOCOL_FINGERPRINT_ALGORITHM: &str = "sha256";

/// Which canonical keys differ between two encodings, as human-readable
/// `key: before -> after` lines.
///
/// Two fingerprints can only say *that* something changed. Recovering an
/// in-flight intent requires knowing *what* — whether a terminal state
/// vanished or the deadline moved by a minute are very different
/// situations for the operator holding a live provider job.
pub fn protocol_canonical_differences(before: &str, after: &str) -> Vec<String> {
    fn keyed(encoding: &str) -> Vec<(&str, &str)> {
        encoding
            .lines()
            .filter_map(|line| match line.split_once('=') {
                Some((k, v)) => Some((k, v)),
                // `state X: ...` lines key on the state name.
                None => line.split_once(':').map(|(k, v)| (k, v.trim_start())),
            })
            .collect()
    }
    let before_keys = keyed(before);
    let after_keys = keyed(after);
    let mut changes = Vec::new();
    for (key, before_value) in &before_keys {
        match after_keys.iter().find(|(k, _)| k == key) {
            Some((_, after_value)) if after_value != before_value => {
                changes.push(format!("{key}: {before_value} -> {after_value}"));
            }
            Some(_) => {}
            None => changes.push(format!("{key}: removed")),
        }
    }
    for (key, after_value) in &after_keys {
        if !before_keys.iter().any(|(k, _)| k == key) {
            changes.push(format!("{key}: added ({after_value})"));
        }
    }
    changes
}

impl ProviderProtocolDecl {
    /// The canonical encoding of the protocol GRAPH: the exact text whose
    /// hash is the fingerprint, and the thing a later build diffs against
    /// to explain what changed.
    ///
    /// Change detection is derived, never hand-maintained. A version
    /// integer an author has to remember to bump is a guarantee that
    /// silently lapses the first time someone forgets; an encoding of the
    /// declaration cannot.
    ///
    /// **Included** — everything that changes what the protocol MEANS:
    /// the status universe, the initial state, terminality, deadline
    /// duration and its target, the idempotency strategy, the poll and
    /// cancel bindings (their path templates are also the response-field
    /// interpretation, since the placeholders name the response fields
    /// the engine binds from), the cadence, and every state with its
    /// transition table.
    ///
    /// **Excluded** — everything whose change would strand a live
    /// provider job for no semantic reason:
    ///
    /// - **Spans and source layout.** Moving a declaration down a file,
    ///   re-indenting it, or editing a comment is not drift.
    /// - **Declaration order.** Re-ordering statuses, terminals, states,
    ///   or transitions produces the same graph, and the checker already
    ///   treats it that way, so the encoding sorts to agree.
    /// - **`on_protocol_change` itself.** It is the policy ABOUT change,
    ///   not part of the graph. Including it would make deciding to be
    ///   MORE permissive the very act that strands you.
    pub fn canonical_encoding(&self) -> String {
        fn sorted(idents: &[Ident]) -> Vec<&str> {
            let mut v: Vec<&str> = idents.iter().map(|i| i.name.as_str()).collect();
            v.sort_unstable();
            v
        }
        let mut canon = String::new();
        canon.push_str("encoding=");
        canon.push_str(PROTOCOL_CANONICAL_ENCODING);
        canon.push('\n');
        canon.push_str("statuses=");
        canon.push_str(&sorted(&self.statuses).join(","));
        canon.push_str("\ninitial=");
        canon.push_str(&self.initial.name);
        canon.push_str("\nterminal=");
        canon.push_str(&sorted(&self.terminal).join(","));
        canon.push_str("\ndeadline=");
        canon.push_str(&self.deadline_secs.to_string());
        canon.push_str("\ndeadline_target=");
        canon.push_str(&self.deadline_target.name);
        canon.push_str("\nidempotency=");
        canon.push_str(match self.idempotency.strategy {
            ProtocolIdempotencyStrategy::Intent => "intent",
        });
        // The transport is part of the graph: changing where the key
        // travels changes what the provider will recognise, which is a
        // real change to how a submit behaves.
        canon.push(' ');
        canon.push_str(&self.idempotency.transport.describe());
        canon.push_str("\npoll=");
        canon.push_str(self.poll.method.as_str());
        canon.push(' ');
        canon.push_str(&self.poll.path);
        canon.push_str("\ncancel=");
        match &self.cancel {
            Some(c) => {
                canon.push_str(c.method.as_str());
                canon.push(' ');
                canon.push_str(&c.path);
            }
            None => canon.push_str("<none>"),
        }
        canon.push_str("\nevery=");
        match self.interval {
            ProtocolPollInterval::FixedSeconds(s) => {
                canon.push_str("fixed:");
                canon.push_str(&s.to_string());
            }
            ProtocolPollInterval::Adaptive => canon.push_str("adaptive"),
        }
        let mut states: Vec<&ProtocolStateDecl> = self.states.iter().collect();
        states.sort_unstable_by(|a, b| a.name.name.cmp(&b.name.name));
        for state in states {
            canon.push_str("\nstate ");
            canon.push_str(&state.name.name);
            canon.push(':');
            let mut transitions: Vec<(&str, &str)> = state
                .transitions
                .iter()
                .map(|t| (t.status.name.as_str(), t.target.name.as_str()))
                .collect();
            transitions.sort_unstable();
            for (status, target) in transitions {
                canon.push(' ');
                canon.push_str(status);
                canon.push_str("->");
                canon.push_str(target);
            }
        }
        canon
    }

    /// The most observations this protocol can make before its declared
    /// deadline forces a terminal state.
    ///
    /// This is the bound the budget analysis charges for and the bound the
    /// counterfactual simulator reports, deliberately from ONE definition:
    /// a simulator that predicted a different worst case than the compiler
    /// charged for would be worse than no simulator.
    ///
    /// Adaptive cadence is treated conservatively as one second — it backs
    /// off from a floor, so assuming the floor can only over-count.
    pub fn worst_case_poll_count(&self) -> u64 {
        let per_poll_secs = match self.interval {
            ProtocolPollInterval::FixedSeconds(secs) => secs.max(1),
            ProtocolPollInterval::Adaptive => 1,
        };
        // Ceiling division, and always at least one observation: a protocol
        // that never polls could never reach a terminal state.
        self.deadline_secs.div_ceil(per_poll_secs).max(1)
    }

    /// `sha256:<hex>` over the canonical encoding — self-describing, so a
    /// value read back from a durable checkpoint names the algorithm that
    /// produced it instead of being an anonymous hex blob.
    ///
    /// Deterministic across machines and clean rebuilds: the input is the
    /// canonical encoding (sorted, span-free, layout-free) and the hash is
    /// a fixed published algorithm — no `DefaultHasher`, no address, no
    /// iteration order, no locale.
    pub fn fingerprint(&self) -> String {
        Self::fingerprint_of(&self.canonical_encoding())
    }

    /// The fingerprint of an encoding recovered from a checkpoint, which
    /// may have been produced by an earlier build.
    pub fn fingerprint_of(canonical_encoding: &str) -> String {
        let digest = <sha2::Sha256 as sha2::Digest>::digest(canonical_encoding.as_bytes());
        let hex = corvid_hex::encode(&digest);
        format!("{PROTOCOL_FINGERPRINT_ALGORITHM}:{hex}")
    }
}

/// The provider's cancellation endpoint (slice 52h-3). Unlike `poll`,
/// this one is expected to MUTATE — cancelling is an action — so it is
/// not restricted to GET.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolCancel {
    pub method: HttpMethod,
    pub path: String,
    pub span: Span,
}

/// How a submitted intent is made recognisable TO THE PROVIDER.
///
/// A durable intent key that never leaves the process is only half an
/// idempotency story: it stops Corvid from re-submitting work it knows it
/// already submitted, but a crash between the provider accepting a submit
/// and Corvid recording that fact leaves Corvid believing nothing was
/// sent. Only the provider can break that tie, and only if it was given
/// something to recognise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolIdempotency {
    pub strategy: ProtocolIdempotencyStrategy,
    pub transport: ProtocolIdempotencyTransport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolIdempotencyStrategy {
    /// The durable pre-submit intent IS the identity.
    Intent,
}

/// Where the intent key travels on the submit request.
///
/// Only the header form ships: attaching a header is something the
/// request builder can always do. Injecting a field into the body would
/// require the body to be a JSON object, which the operation's declared
/// body encoding does not guarantee — offering a value the runtime can
/// only sometimes execute is exactly what the "no declared-but-degraded
/// values" rule forbids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolIdempotencyTransport {
    Header(String),
}

impl ProtocolIdempotencyTransport {
    pub fn describe(&self) -> String {
        match self {
            Self::Header(name) => format!("header {name}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolPoll {
    pub method: HttpMethod,
    pub path: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProtocolPollInterval {
    FixedSeconds(u64),
    Adaptive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolStateDecl {
    pub name: Ident,
    pub transitions: Vec<ProtocolTransition>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolTransition {
    pub status: Ident,
    pub target: Ident,
    pub span: Span,
}

/// The request-body binding of an operation (slice 52g).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationBody {
    pub param: Ident,
    pub encoding: BodyEncoding,
}

/// One `header "Name": value` line on an operation: a request header
/// whose value is a parameter or a fixed string.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationHeader {
    pub name: String,
    pub value: OperationHeaderValue,
    pub span: Span,
}

/// Where an operation header's value comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationHeaderValue {
    /// `header "Idempotency-Key": key` — a `String` or `Secret` parameter.
    Param(Ident),
    /// `header "Accept": "application/json"` — the same text on every call.
    Literal(String),
}

/// How an operation encodes its request body (slice 52g).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BodyEncoding {
    /// `body <param>` — JSON.
    Json,
    /// `form <param>` — `application/x-www-form-urlencoded`.
    Form,
    /// `multipart <param>` — `multipart/form-data`: a record whose
    /// fields become parts, `Upload` and `Bytes` fields as file parts.
    Multipart,
}

/// `on status <code> -> Variant` (slice 52g) — a response-status →
/// typed-error mapping.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusErrorMapping {
    pub status: u16,
    pub variant: Ident,
    pub span: Span,
}

impl HttpMethod {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutePathParam {
    pub name: Ident,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteResponse {
    pub kind: RouteResponseKind,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RouteResponseKind {
    Json,
    Html,
    /// A `live` declaration (B14): `live "/boards/{board}/cards" -> Card`.
    /// Its body returns one table query; a subscriber receives the
    /// matching rows, then each committed change. The response type is
    /// `List<Row>`, the snapshot, so the body is checked as a route's
    /// is, and [`RouteResponse::live_row`] gives the declared `Row`.
    Live,
    /// `-> audio mp3` or `-> image png` (routes with media MR-1): the body
    /// returns `Bytes`, answered raw with the format's media type.
    Media(crate::MediaName),
}

impl RouteResponse {
    /// The row type a `live` declaration delivers: `Card` in `-> Card`.
    pub fn live_row(&self) -> Option<&TypeRef> {
        match (&self.kind, &self.ty) {
            (RouteResponseKind::Live, TypeRef::Generic { args, .. }) => args.first(),
            _ => None,
        }
    }
}

impl HttpRouteDecl {
    pub fn is_live(&self) -> bool {
        self.response.kind == RouteResponseKind::Live
    }

    /// The name a `live` declaration is reached by, from the client and
    /// the contract: its path's last fixed segment, `cards` in
    /// `/boards/{board}/cards`.
    pub fn live_name(&self) -> Option<&str> {
        if !self.is_live() {
            return None;
        }
        self.path.split('/').rev().find(|segment| !segment.is_empty() && !segment.starts_with('{'))
    }
}

/// Visibility modifier on a method declared inside an `extend` block.
/// Defaults to `Private` (file-scoped). `Public` is callable anywhere
/// the type is visible, and `PublicPackage` is reserved for a future
/// package-level visibility boundary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    /// Default. Only visible inside the declaring file.
    #[default]
    Private,
    /// `public` — visible wherever the declaring file is imported.
    Public,
    /// `public(package)` — visible within the declaring package once
    /// package-level visibility is wired up.
    PublicPackage,
}

impl Visibility {
    pub fn is_callable_from_outside_file(&self) -> bool {
        !matches!(self, Visibility::Private)
    }
}

/// `extend T:` block. Attaches methods to an existing
/// user-declared type. The inner decls can be any of tool / prompt /
/// agent — the receiver is the first parameter of each, whose type
/// must match the extended type. The block's visibility modifiers
/// travel with each inner decl via the parallel `visibilities` vec
/// (kept parallel rather than embedded so the existing `ToolDecl` /
/// `PromptDecl` / `AgentDecl` structs don't need new fields).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtendDecl {
    /// Name of the type being extended.
    pub type_name: Ident,
    /// Methods declared in the block. Each entry is an ordinary
    /// tool / prompt / agent decl (reusing existing AST structures);
    /// the surrounding `ExtendDecl` is the only thing that marks
    /// them as methods rather than free-standing declarations.
    pub methods: Vec<ExtendMethod>,
    pub span: Span,
}

/// One method inside an `extend` block. The kind-specific decl lives
/// alongside its visibility modifier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtendMethod {
    pub visibility: Visibility,
    pub kind: ExtendMethodKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ExtendMethodKind {
    Tool(ToolDecl),
    Prompt(PromptDecl),
    Agent(AgentDecl),
}

impl ExtendMethod {
    pub fn name(&self) -> &Ident {
        match &self.kind {
            ExtendMethodKind::Tool(d) => &d.name,
            ExtendMethodKind::Prompt(d) => &d.name,
            ExtendMethodKind::Agent(d) => &d.name,
        }
    }

    pub fn span(&self) -> Span {
        match &self.kind {
            ExtendMethodKind::Tool(d) => d.span,
            ExtendMethodKind::Prompt(d) => d.span,
            ExtendMethodKind::Agent(d) => d.span,
        }
    }

    pub fn params(&self) -> &[Param] {
        match &self.kind {
            ExtendMethodKind::Tool(d) => &d.params,
            ExtendMethodKind::Prompt(d) => &d.params,
            ExtendMethodKind::Agent(d) => &d.params,
        }
    }

    pub fn return_ty(&self) -> &TypeRef {
        match &self.kind {
            ExtendMethodKind::Tool(d) => &d.return_ty,
            ExtendMethodKind::Prompt(d) => &d.return_ty,
            ExtendMethodKind::Agent(d) => &d.return_ty,
        }
    }
}

/// Which external ecosystem an import pulls from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportSource {
    /// `import python "anthropic" as anthropic` — Python module via FFI.
    Python,
    /// `import "./path" as alias` — another `.cor` source file, relative
    /// to the importing file. Resolver builds a module graph, detects
    /// cycles, and makes the imported file's `pub` declarations visible
    /// through qualified access (`alias.Name`). The string in the
    /// [`ImportDecl::module`] field is the relative path *without* the
    /// `.cor` extension (extension is implicit).
    Corvid,
    /// `import "https://example.com/policy.cor" hash:sha256:... as p`
    /// — remote Corvid source fetched over HTTP(S). A content hash is
    /// mandatory; unhashed remote code is not a valid import boundary.
    RemoteCorvid,
    /// `import "corvid://@scope/name/v1.2" as p` — package import
    /// resolved through `Corvid.lock`. The source does not carry an
    /// inline hash; the lockfile supplies the immutable URL + digest.
    PackageCorvid,
    /// `import model "models/sentiment.onnx" as sentiment` (B51): a model
    /// file run in-process. Its format comes from the file's name, its
    /// typed signature from the file, and a `hash:sha256:` pin makes a
    /// changed file a compile error. An import alone publishes nothing.
    Model,
    // JavaScript, C, MCP — added in later versions.
}

/// An import statement:
///
/// ```text
/// import python "anthropic" as anthropic    # external Python module
/// import "./default_policy" as p            # local Corvid file
/// import "./policy" use Review, Receipt as ReviewReceipt
/// ```
///
/// `module` holds either the external module identifier (Python imports)
/// or the relative filesystem path (Corvid imports). The distinction is
/// carried by [`source`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportDecl {
    pub source: ImportSource,
    pub module: String,
    #[serde(default)]
    pub content_hash: Option<ImportContentHash>,
    #[serde(default)]
    pub required_attributes: Vec<AgentAttribute>,
    #[serde(default)]
    pub required_constraints: Vec<EffectConstraint>,
    #[serde(default)]
    pub effect_row: EffectRow,
    pub alias: Option<Ident>,
    #[serde(default)]
    pub use_items: Vec<ImportUseItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub python_functions: Vec<PythonFunctionSignature>,
    /// A model import's `output "<name in the file>" as <name>` lines,
    /// which name outputs whose file names are not Corvid names (model
    /// output names OM-1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub model_outputs: Vec<ModelOutputName>,
    pub span: Span,
}

/// `output "onnx::Gemm_12" as boxes` under a model import: the output the
/// file calls `file_name` is the field `name` of the model's `Outputs`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelOutputName {
    pub file_name: String,
    pub name: Ident,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PythonFunctionSignature {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
}

/// Content pin attached to a Corvid import:
///
/// ```text
/// import "./policy" hash:sha256:abc123... as policy
/// ```
///
/// The parser currently accepts only `sha256`; the string field keeps
/// the AST forward-compatible with future hash algorithms without
/// forcing a new enum migration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportContentHash {
    pub algorithm: String,
    pub hex: String,
    pub span: Span,
}

/// One explicitly lifted public symbol from a Corvid import:
///
/// ```text
/// import "./policy" use Review, Receipt as ReviewReceipt
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportUseItem {
    pub name: Ident,
    pub alias: Option<Ident>,
    pub span: Span,
}

/// A user-defined struct-like type:
///
/// ```text
/// type Ticket:
///     order_id: String
///     user_id: String
/// ```
///
/// v0.1 supports struct-like types only. Enum/union types arrive in v0.2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeDecl {
    pub name: Ident,
    pub fields: Vec<Field>,
    /// Sum-type variants (slice 45h): `| Pending` /
    /// `| Approved(approver: String)`. A type declaration is a
    /// record (fields, no variants) XOR a sum (variants, no
    /// fields) — the parser rejects mixing. Variant payload fields
    /// are stored positionally at runtime; the declared names are
    /// metadata for diagnostics and 45i pattern destructuring.
    #[serde(default)]
    pub variants: Vec<SumVariant>,
    /// Type alias (slice 45n): `type CustomerId = String`. An alias
    /// is TRANSPARENT — the checker expands it to the target type
    /// everywhere, so `CustomerId` and `String` are the same type
    /// (no newtype semantics). A declaration is a record XOR a sum
    /// XOR an alias.
    #[serde(default)]
    pub alias: Option<crate::ty::TypeRef>,
    /// `@json(case: camel)` (B01): how the fields' JSON keys derive
    /// from their names. `None` keeps each field's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub json_case: Option<crate::ty::JsonCase>,
    /// Where the declaration says `type` with `|` options, the spelling
    /// before `choice`: accepted with a warning for the period
    /// `docs/stability.md` gives. `None` for a record, an alias and `choice`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated_type: Option<Span>,
    /// Module-level visibility. Defaults to [`Visibility::Private`]
    /// (file-scoped). Marked `public` to be visible to importers
    /// once cross-file `.cor` imports land in `lang-cor-imports-basic`.
    /// Existing single-file programs behave identically regardless of
    /// the field's value.
    #[serde(default)]
    pub visibility: Visibility,
    pub span: Span,
}

/// One variant of a sum type (slice 45h).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SumVariant {
    pub name: Ident,
    /// Payload fields: `(name, type)` pairs; empty for unit
    /// variants like `| Pending`.
    pub fields: Vec<Field>,
    /// Optional `@status(code)`: the status a route or an action that
    /// returns this case as its error is answered with
    /// (`corvid_abi::action_status`). The checker refuses one a returned
    /// error cannot have (E0749).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u64>,
    /// Where `@status(code)` is written, so the checker can point at it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_span: Option<Span>,
    /// Optional `@ui(...)` presentation defaults for this variant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui: Vec<crate::ty::UiHint>,
    pub span: Span,
}

/// A typed state declaration.
///
/// `session Name:` declares per-conversation state; `memory Name:`
/// declares durable state. Both use the same field grammar as `type`
/// declarations so later runtime accessors can expose typed `get` /
/// `set` APIs without re-parsing schema metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoreDecl {
    pub kind: StoreKind,
    pub name: Ident,
    pub fields: Vec<Field>,
    #[serde(default)]
    pub policies: Vec<StorePolicy>,
    #[serde(default)]
    pub visibility: Visibility,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorePolicy {
    pub name: Ident,
    pub value: crate::effect::DimensionValue,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoreKind {
    Session,
    Memory,
}

impl StoreKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Memory => "memory",
        }
    }

    pub fn read_effect(&self) -> &'static str {
        match self {
            Self::Session => "reads_session",
            Self::Memory => "reads_memory",
        }
    }

    pub fn write_effect(&self) -> &'static str {
        match self {
            Self::Session => "writes_session",
            Self::Memory => "writes_memory",
        }
    }
}

/// A stored record type (B09):
///
/// ```text
/// table Shelf:
///     key shelf: Int
///     title: String
/// ```
///
/// The table is also the record type `Shelf`: `record` holds the
/// declared fields followed by the database-maintained `revision:
/// Int`, so every record mechanism applies to rows unchanged. `key`
/// marks a field of the primary key: one field, or several whose values
/// identify a row together (B09 P7b). A table without one is a checker
/// error, because rows could not be saved with a revision check.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableDecl {
    pub record: TypeDecl,
    /// `table Shelf in library:`: the database that holds its rows. Left
    /// out, the table lives in its module's one `database` block (B09
    /// P11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub database: Option<Ident>,
    /// The fields marked `key`, in declaration order.
    pub keys: Vec<Ident>,
    /// `title: String renamed from name`: columns whose stored name
    /// was different. The migration planner renames the stored column
    /// instead of dropping it and adding a new one (B09 P3).
    pub renamed: Vec<TableRename>,
    /// `retired legacy_note`: stored columns the table no longer has.
    /// Dropping a column loses its data, so the planner drops only the
    /// columns named here (B09 P3).
    pub retired: Vec<Ident>,
    /// `unique email` or `unique tenant, slug`: columns no two rows may
    /// share, alone or together (B09 P10). Each line is one rule.
    pub unique: Vec<Vec<Ident>>,
    /// `meaning: Embedding<m> searched approximately` (embeddings E3b-3):
    /// the embedding columns `nearest` may search through an approximate
    /// index, which is faster on a large table and can return different
    /// rows from an exact search at the margin.
    #[serde(default)]
    pub approximate: Vec<Ident>,
    /// `table Chunk grounded:` (embeddings E4c-1): the table holds
    /// retrieved knowledge, so each `nearest` result is `Grounded`, with
    /// the row's table and key as its source. Declared, never inferred.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grounded: bool,
    /// `key id: Int numbered`: the fields marked `numbered`, which the
    /// table gives each new row the next number for (a key the table
    /// numbers; `docs/proposals/a-key-the-table-numbers.md`). The checker
    /// holds this to one field, the table's only key, of type `Int`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub numbered: Vec<Ident>,
}

/// One `renamed from` clause: the declared field and the name its
/// column was stored under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableRename {
    pub field: Ident,
    pub from: Ident,
}

impl TableDecl {
    /// The name of the field every row carries for revision checks.
    pub const REVISION_FIELD: &'static str = "revision";

    pub fn name(&self) -> &Ident {
        &self.record.name
    }

    /// The fields the source declares, without `revision`.
    pub fn declared_fields(&self) -> &[Field] {
        let fields = &self.record.fields;
        &fields[..fields.len().saturating_sub(1)]
    }

    /// The key the table numbers, when it has one and the declaration is
    /// one the checker accepts: a single `Int` key marked `numbered`.
    pub fn numbered_key(&self) -> Option<&Ident> {
        match (self.keys.as_slice(), self.numbered.as_slice()) {
            ([key], [numbered]) if key.name == numbered.name => Some(key),
            _ => None,
        }
    }

    /// The fields `Table.add(...)` takes, in the order declared: every
    /// declared field but the numbered key.
    pub fn added_fields(&self) -> Vec<&Field> {
        let numbered = self.numbered_key().map(|key| key.name.as_str());
        self.declared_fields().iter().filter(|field| Some(field.name.name.as_str()) != numbered).collect()
    }
}

/// Where tables live (B09):
///
/// ```text
/// database library:
///     engine: sqlite
///     location: env("LIBRARY_DATABASE")
///     tables: Shelf, Book
/// ```
///
/// Each setting is consequential (which engine, where the data is), so
/// none has a default: the checker reports each missing one by name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatabaseDecl {
    pub name: Ident,
    pub engine: Option<Ident>,
    pub location: Option<DatabaseLocation>,
    /// `tls: required` or `tls: disabled`: whether a networked engine's
    /// connection is encrypted. Required for Postgres, refused for
    /// SQLite (B09 P4).
    pub tls: Option<Ident>,
    /// `connections: 10`: how many connections a networked engine's pool
    /// holds at most, with the span of the count. Required for Postgres,
    /// refused for SQLite.
    pub connections: Option<(i64, Span)>,
    /// `public database library:` lets other modules import it and put
    /// their tables in it with `table Shelf in library:` (B09 P11).
    #[serde(default)]
    pub visibility: Visibility,
    /// `encryption: key(secret("NAME"))` (encryption at rest K2): the
    /// database's data key, read from the secret store. A `Secret` column
    /// is legal only under it, and is stored sealed to its row. `None` =
    /// nothing is encrypted and a `Secret` column is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<DatabaseEncryption>,
    pub span: Span,
}

/// A program's `traces:` declaration (lineage L3). A program with a
/// `server` block must declare one, because keeping what people sent on
/// disk is a privacy and cost choice, never a default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TracesDecl {
    /// `None` for `traces: none`, which records nothing.
    pub recording: Option<TraceRecording>,
    pub span: Span,
}

/// Where a served program keeps its run traces, and for how long.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TraceRecording {
    /// `location:`, a path or `env("NAME")`, as for a database.
    pub location: Option<DatabaseLocation>,
    /// `keep:`, how long a trace file is kept: the number and unit as
    /// written, with the span of the duration.
    pub keep: Option<(String, String, Span)>,
    /// `export: otlp(env("NAME"))` (lineage L4): each finished run's
    /// redacted lineage is sent to the OTLP/HTTP collector whose address
    /// the variable holds. `None` exports nothing.
    #[serde(default)]
    pub export: Option<TraceExport>,
    pub span: Span,
}

/// Where a `traces:` block sends each finished run's lineage: an
/// OTLP/HTTP collector at the address an environment variable holds, so a
/// deployment points it at its own collector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraceExport {
    /// The variable holding the collector's base URL, as
    /// `OTEL_EXPORTER_OTLP_ENDPOINT` does by convention.
    pub endpoint_env: String,
    /// `auth: header("x-honeycomb-team", secret("KEY"))` and the other
    /// connector forms (collector credentials CC-1): the credential sent
    /// with each export, its value read from the secret store at startup.
    /// `None` sends none, for a collector on the program's own network.
    #[serde(default)]
    pub auth: Option<ConnectorAuth>,
    pub span: Span,
}

/// A database's `encryption: key(secret("NAME"))` item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseEncryption {
    /// The name the data key is read by from the secret store.
    pub secret: String,
    /// `previous: secret("NAME")` (encryption at rest K4): the key being
    /// rotated away from, which still opens rows sealed under it.
    #[serde(default)]
    pub previous: Option<String>,
    pub span: Span,
}

/// Where a database is: a path, or the environment variable that holds
/// one, so a deployment can choose it without editing source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DatabaseLocation {
    /// `location: "library.sqlite"`
    Path(String),
    /// `location: env("LIBRARY_DATABASE")`
    Env(String),
}

/// A tool declaration:
///
/// ```text
/// tool get_order(id: String) -> Order
/// tool issue_refund(id: String, amount: Float) -> Receipt dangerous
/// ```
///
/// Tools have no body — they are externally implemented and registered
/// with the runtime. The `dangerous` keyword is optional; when absent the
/// effect is `Effect::Safe`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    #[serde(default)]
    pub return_ownership: Option<OwnershipAnnotation>,
    /// Circuit breaker (slice 50k): `breaker N` — after N
    /// CONSECUTIVE failures of this tool within a run, further
    /// calls short-circuit to an error naming the breaker until a
    /// success resets the count. Run-scoped by design: wall-clock
    /// cooldowns would break replay determinism.
    #[serde(default)]
    pub breaker: Option<u64>,
    pub effect: Effect,
    /// Dimensional effect row: `uses transfer_money, audit_log`.
    #[serde(default)]
    pub effect_row: EffectRow,
    /// Module-level visibility. Defaults to [`Visibility::Private`]
    /// (file-scoped). Marked `public` to be visible to importers.
    #[serde(default)]
    pub visibility: Visibility,
    /// `@retired("…")` (retired declarations RD-1): the declaration still
    /// works, and each call is a warning naming it and the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<Retirement>,
    pub span: Span,
}

/// `@retired("reason")` on a tool, prompt, agent or action (retired
/// declarations RD-1): why it is retired and what to use instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Retirement {
    pub reason: String,
    pub span: Span,
}

/// A judged output guard (slice 50l) on a prompt declaration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JudgedGuard {
    pub criteria: String,
    pub min: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PromptStreamSettings {
    #[serde(default)]
    pub min_confidence: Option<f64>,
    #[serde(default)]
    pub max_tokens: Option<u64>,
    /// Judged output guard (slice 50l): `with judged "criteria" min
    /// 0.9` — an LLM judge scores every output against the criteria;
    /// below-threshold outputs fail the call (and feed `with repair`
    /// when present, so outputs heal until they pass the judge).
    #[serde(default)]
    pub judged: Option<JudgedGuard>,
    /// Sampling override (slice 46a): `with temperature 0.2`.
    /// Beats the model declaration's `temperature:` field.
    #[serde(default)]
    pub temperature: Option<f64>,
    /// Sampling override (slice 46a): `with top_p 0.9`.
    #[serde(default)]
    pub top_p: Option<f64>,
    /// Structured-output auto-repair (slice 46h): `with repair N`.
    /// When the response fails typed decode, re-ask with the
    /// schema-violation feedback appended, up to N extra attempts.
    /// Each attempt is a fully traced LLM call, so replay
    /// reproduces the exact repair sequence; failed attempts still
    /// cost and the accumulated cost lands on the final result.
    #[serde(default)]
    pub repair: Option<u64>,
    #[serde(default)]
    pub backpressure: Option<BackpressurePolicy>,
    #[serde(default)]
    pub escalate_to: Option<Ident>,
    /// `with provider_cache` (AI breadth B6b): the provider may keep the
    /// prompt's fixed text, its system messages or the template before
    /// its first placeholder, in its prompt cache, which is cheaper and
    /// faster on the next call. Declared, never assumed, because it
    /// changes what the provider retains.
    #[serde(default)]
    pub provider_cache: Option<Span>,
    /// `with batch` (batch requests BR-3): the prompt is sent to the
    /// provider's batch API, which answers within hours at a lower price.
    /// It runs only in a durable job, which waits for the answer without
    /// holding a worker.
    #[serde(default)]
    pub batch: Option<Span>,
}

/// A prompt declaration:
///
/// ```text
/// prompt classify(t: Ticket) -> Category:
///     "Classify this ticket into one category."
/// ```
///
/// The body is a string template the compiler turns into an LLM call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// One role block of a multi-message prompt (slice 46b):
/// `system: "You are terse."`. Roles are `system` / `user` /
/// `assistant`, validated at parse. Templates interpolate
/// `{param}` exactly like the single-template form.
pub struct PromptMessage {
    pub role: String,
    pub template: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PromptDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    #[serde(default)]
    pub return_ownership: Option<OwnershipAnnotation>,
    pub template: String,
    /// Where the single template's string is written, for an error about
    /// its text; with role blocks, each message carries its own span.
    #[serde(default)]
    pub template_span: Span,
    /// Multi-message role blocks (slice 46b). Empty means the
    /// single-`template` form; non-empty means `template` holds the
    /// role-labeled concatenation for display and the blocks carry
    /// the real structure.
    #[serde(default)]
    pub messages: Vec<PromptMessage>,
    /// Dimensional effect row: `uses llm_call, reads_context`.
    #[serde(default)]
    pub effect_row: EffectRow,
    /// `cites <param> strictly` — runtime verification that the LLM
    /// response references content from the named parameter.
    #[serde(default)]
    pub cites_strictly: Option<String>,
    /// Stream-only prompt modifiers such as `with min_confidence 0.80`.
    #[serde(default)]
    pub stream: PromptStreamSettings,
    /// `calibrated` — runtime records confidence-vs-accuracy samples
    /// when an adapter/eval supplies correctness observations.
    #[serde(default)]
    pub calibrated: bool,
    /// `cacheable: true` declares that the prompt is a pure function of
    /// its selected model, rendered input, arguments, and output schema.
    #[serde(default)]
    pub cacheable: bool,
    /// `requires: <capability>` — minimum model capability this prompt
    /// needs to execute. Composed via Max through the call graph. The
    /// runtime uses this to pick the cheapest model whose `capability`
    /// field satisfies the requirement. See Phase 20h slice B.
    #[serde(default)]
    pub capability_required: Option<Ident>,
    /// `output_format: strict_json` declares the required response
    /// shape for model routing. Named dispatch targets must advertise
    /// the same `output_format`; capability dispatch filters runtime
    /// catalog models by this value.
    #[serde(default)]
    pub output_format_required: Option<Ident>,
    /// `route:` clause — pattern-dispatched per-call model selection.
    /// Each arm pairs a guard expression (or the `_` wildcard) with
    /// a `model` reference. At runtime, arms are evaluated top-to-
    /// bottom and the first match's model executes the template.
    /// See Phase 20h slice C.
    #[serde(default)]
    pub route: Option<RouteTable>,
    /// `progressive:` clause — sequential dispatch with confidence
    /// escalation. Try the first model; if its output confidence is
    /// below the declared threshold, escalate to the next model; and
    /// so on. The final stage always runs (no threshold). Mutually
    /// exclusive with `route:`. See Phase 20h slice E.
    #[serde(default)]
    pub progressive: Option<ProgressiveChain>,
    /// `rollout N% <variant>, else <baseline>` — probabilistic
    /// A/B dispatch. A fraction of calls go to the variant model;
    /// the rest go to the baseline. Mutually exclusive with
    /// `route:` and `progressive:`. See Phase 20h slice I.
    #[serde(default)]
    pub rollout: Option<RolloutSpec>,
    /// `ensemble [m1, m2, m3] vote majority` — concurrent dispatch
    /// to every listed model; deterministic vote picks the winner.
    /// Mutually exclusive with `route:`, `progressive:`, and
    /// `rollout`. See Phase 20h slice F.
    #[serde(default)]
    pub ensemble: Option<EnsembleSpec>,
    /// `adversarial:` block — a three-stage propose / challenge /
    /// adjudicate pipeline. Each stage runs sequentially against a
    /// different model; the adjudicator's output is returned.
    /// Mutually exclusive with every other dispatch clause.
    /// See Phase 20h slice G.
    #[serde(default)]
    pub adversarial: Option<AdversarialSpec>,
    /// Module-level visibility. Defaults to [`Visibility::Private`]
    /// (file-scoped). Marked `public` to be visible to importers.
    #[serde(default)]
    pub visibility: Visibility,
    /// `@retired("…")` (retired declarations RD-1): the declaration still
    /// works, and each call is a warning naming it and the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<Retirement>,
    pub span: Span,
}

impl PromptDecl {
    /// Every model the prompt names: its route arms, staged fallbacks, a
    /// rollout's variant and baseline, ensemble members and their
    /// escalation, an adversarial pipeline's three models, and `escalate
    /// to`. The checker and cost analysis read a prompt's models through
    /// this one list.
    pub fn named_models(&self) -> Vec<&Ident> {
        let mut models: Vec<&Ident> = Vec::new();
        if let Some(route) = &self.route {
            models.extend(route.arms.iter().map(|arm| &arm.model));
        }
        if let Some(progressive) = &self.progressive {
            models.extend(progressive.stages.iter().map(|stage| &stage.model));
        }
        if let Some(rollout) = &self.rollout {
            models.extend([&rollout.variant, &rollout.baseline]);
        }
        if let Some(ensemble) = &self.ensemble {
            models.extend(ensemble.models.iter());
            models.extend(ensemble.disagreement_escalation.iter());
        }
        if let Some(adversarial) = &self.adversarial {
            models.extend([&adversarial.proposer, &adversarial.challenger, &adversarial.adjudicator]);
        }
        models.extend(self.stream.escalate_to.iter());
        models
    }
}

/// A three-stage adversarial validation pipeline.
///
/// At runtime the proposer produces a candidate, the challenger
/// inspects it for flaws, and the adjudicator returns the final
/// verdict given both prior outputs. Each stage dispatches to its
/// own model so the adjudicator is structurally distinct from the
/// proposer — the type system enforces three positional stages.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdversarialSpec {
    pub proposer: Ident,
    pub challenger: Ident,
    pub adjudicator: Ident,
    pub span: Span,
}

/// `ensemble` clause — concurrent voting dispatch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EnsembleSpec {
    /// Models to dispatch to concurrently. Must have ≥ 2 entries;
    /// ties are broken deterministically by the vote strategy.
    pub models: Vec<Ident>,
    /// Vote strategy. Currently only `Majority` is supported — see
    /// `VoteStrategy` for future extensions.
    pub vote: VoteStrategy,
    /// Optional vote weighting policy. `accuracy_history` weights each
    /// member by observed calibration accuracy for this prompt/model pair.
    pub weighting: Option<EnsembleWeighting>,
    /// Optional disagreement fallback. If ensemble members disagree,
    /// dispatch the same prompt to this model and return its answer.
    pub disagreement_escalation: Option<Ident>,
    pub span: Span,
}

/// Vote strategy for an ensemble. Reserved for future extension
/// (weighted, plurality, unanimity) — slice F ships only Majority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VoteStrategy {
    Majority,
}

impl VoteStrategy {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Majority => "majority",
        }
    }
}

/// `rollout N% <variant>, else <baseline>` — probabilistic A/B
/// variant dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnsembleWeighting {
    AccuracyHistory,
}

impl EnsembleWeighting {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AccuracyHistory => "accuracy_history",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RolloutSpec {
    /// Percentage of calls routed to the variant. Stored as the
    /// literal percentage (0.0 to 100.0) the user wrote, so error
    /// messages can surface the original number unchanged.
    pub variant_percent: f64,
    pub variant: Ident,
    pub baseline: Ident,
    pub span: Span,
}

/// A `progressive:` clause body — a linear chain of
/// (model, optional threshold) stages. The final stage has
/// `threshold: None` and acts as the terminal fallback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressiveChain {
    pub stages: Vec<ProgressiveStage>,
    pub span: Span,
}

/// One stage in a progressive chain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressiveStage {
    pub model: Ident,
    /// `below N` — escalate to the next stage when output confidence
    /// is strictly less than this value. `None` on the last stage,
    /// which is always run as the terminal fallback.
    pub threshold: Option<f64>,
    pub span: Span,
}

/// A `route:` clause body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteTable {
    pub arms: Vec<RouteArm>,
    pub span: Span,
}

/// One arm inside a `route:` clause. `pattern -> model`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteArm {
    pub pattern: RoutePattern,
    pub model: Ident,
    pub span: Span,
}

/// What an arm matches against.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RoutePattern {
    /// `_` — catches anything not matched by an earlier arm.
    Wildcard { span: Span },
    /// A boolean-valued expression evaluated against the prompt's
    /// inputs. The arm fires when the expression is `true` at the
    /// call site.
    Guard(Expr),
}

/// An agent declaration:
///
/// ```text
/// agent refund_bot(ticket: Ticket) -> Decision:
///     ...
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
/// A pure function declaration (slice 45r): `fn add(a: Int,
/// b: Int) -> Int:`. No effect row (the body is checked
/// effect-free), no annotations, no extern ABI. Lowered into the
/// agent IR with `pure_fn: true`, so every execution tier runs it
/// without new machinery.
pub struct FnDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    pub body: Block,
    #[serde(default)]
    pub visibility: Visibility,
    /// Where the declaration says `fn`, the spelling before `calc`:
    /// accepted with a warning for the period `docs/stability.md` gives. `None` for `calc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated_fn: Option<Span>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentDecl {
    pub name: Ident,
    #[serde(default)]
    pub extern_abi: Option<ExternAbi>,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    #[serde(default)]
    pub return_ownership: Option<OwnershipAnnotation>,
    pub body: Block,
    /// Declared effect row: `uses search_knowledge, transfer_money`.
    /// If empty, the typechecker infers the effect row from the body.
    #[serde(default)]
    pub effect_row: EffectRow,
    /// Constraints: `@budget($1.00)`, `@trust(autonomous)`, etc.
    ///
    /// Dimensional effect constraints that participate in cost
    /// analysis and compose through the call graph. Distinct from
    /// `attributes`, which carry compile-time guarantees that are
    /// not dimensional (e.g., `@replayable`).
    #[serde(default)]
    pub constraints: Vec<EffectConstraint>,
    /// Non-dimensional compile-time attributes on this agent.
    /// `@replayable` is the first; `@deterministic` ships in
    /// Phase 21 slice F. Attributes are invariants the compiler
    /// checks but that do not compose through the call graph
    /// the way effect constraints do.
    #[serde(default)]
    pub attributes: Vec<AgentAttribute>,
    /// Module-level visibility. Defaults to [`Visibility::Private`]
    /// (file-scoped). Marked `public` to be visible to importers.
    /// `pub extern "c"` agents are implicitly public regardless of
    /// any preceding `public` keyword — FFI export requires external
    /// visibility by definition.
    #[serde(default)]
    pub visibility: Visibility,
    /// `action name(...) -> T requires ...:` (B10): the operation a
    /// person, an assistant and the program share. An action is an agent
    /// in every other respect; this says who may call it from outside the
    /// program.
    #[serde(default)]
    pub action: Option<ActionSpec>,
    /// `@retired("…")` (retired declarations RD-1): the declaration still
    /// works, and each call is a warning naming it and the reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<Retirement>,
    pub span: Span,
}

/// What makes an agent an action (B10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionSpec {
    /// Who may call it from outside the program. Always written:
    /// `requires anyone` is an empty policy, and leaving `requires` out is
    /// a parse error, so an action is never open by accident.
    pub policy: RoutePolicy,
    /// `@approval(...)` before the action: who decides an `approve` its
    /// body reaches, and how long the request waits. Required when the
    /// body can reach one, as on a route.
    pub approval: Option<crate::ApprovalSpec>,
    /// The `assistants:` line: whether an authorized assistant is offered
    /// the action. Absent, it is not offered to any assistant.
    pub assistants: Option<AssistantExposure>,
    /// `runs at once: N` among the action's first lines (durable run
    /// concurrency DC-2): at most N of a durable action's runs are busy at
    /// once, within the server's own count. Absent, it shares the server's.
    #[serde(default)]
    pub runs_at_once: Option<RunsAtOnce>,
    /// `timeout:` among the action's first lines: replaces the server's
    /// limit for this action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout: Option<RequestTimeout>,
    pub span: Span,
}

/// An action's `assistants:` line (B10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantExposure {
    pub mode: AssistantMode,
    /// What an assistant reads to decide whether to call the action.
    pub description: String,
    pub span: Span,
}

/// How an assistant may call an action. `Allow` (no confirmation) arrives
/// with on-behalf-of authority (B11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AssistantMode {
    /// Each call waits for the person the assistant acts for to confirm.
    Confirm,
    /// The assistant may run the action without asking each time (B11),
    /// inside the person's own session or through a grant that names it
    /// with `allow`. An `approve` inside the action still applies.
    Allow,
}

impl AssistantMode {
    pub fn as_str(self) -> &'static str {
        match self {
            AssistantMode::Confirm => "confirm",
            AssistantMode::Allow => "allow",
        }
    }
}

/// `delegation: up_to 8 hours` in an identity block (B11): a signed-in
/// person may grant an assistant authority, for at most the cap. Without
/// the item no grant can be issued; there is no default lifetime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationPolicy {
    /// The cap's number, as written (`8`).
    pub count: String,
    /// The cap's unit, as written (`hours`).
    pub unit: String,
    pub span: Span,
}

/// ABI marker on an exported agent declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExternAbi {
    C,
}

impl ExternAbi {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::C => "c",
        }
    }
}

/// Compile-time attribute on an agent declaration. Distinct from
/// `EffectConstraint` because attributes do not name dimensions
/// or carry numeric bounds — they are pure declarative markers
/// that the type checker consumes to enforce guarantees like
/// replayability, pure determinism, or explicit wrapping arithmetic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentAttribute {
    /// `@replayable` — compile-time guarantee that every
    /// nondeterministic input in the agent's body is captured
    /// in the recorded trace, so a `corvid replay` reproduces
    /// the agent byte-identically. See Phase 21 slice
    /// `21-inv-A` and `docs/phases/phase-21-determinism-sources.md`.
    Replayable { span: Span },
    /// `@deterministic` — strictly stronger than `@replayable`.
    /// Given the same inputs, always produces the same outputs,
    /// trace or no trace. Forbids every LLM / tool / approve
    /// call and every catalog-registered nondeterministic
    /// builtin, plus calls to agents not themselves marked
    /// `@deterministic`. The agent is a pure function over
    /// its parameters. See Phase 21 slice `21-inv-F`.
    Deterministic { span: Span },
    /// `@wrapping` — opt out of integer overflow traps inside this
    /// agent. Integer add/sub/mul/neg wrap as i64 two's-complement;
    /// division and modulo by zero still trap.
    Wrapping { span: Span },
    /// `@grounded_pure` — Provenance Propagation moat (D6).
    /// Compile-time guarantee that the agent's body launders no
    /// `Grounded<T>` value into a non-grounded slot. The proof
    /// obligation (slice 9): no `IrExprKind::UnwrapGrounded` is
    /// reachable in the agent's IR body. The discard nodes are
    /// inserted by slice 7 at every silent `Grounded<T> -> T`
    /// coercion site, so a passing `@grounded_pure` agent is one
    /// whose every grounded value either reaches a grounded slot
    /// or is explicitly stripped via `.unwrap_discarding_sources()`.
    /// The attribute composes through the call graph the same way
    /// `@deterministic` does — a `@grounded_pure` agent may only
    /// call other `@grounded_pure` (or laundering-free built-in)
    /// agents.
    GroundedPure { span: Span },
    /// `@retry(max_attempts: 3)` or `@retry(max_attempts: 3,
    /// backoff: exponential 250)` (slice 45q). Declares the durable
    /// job runner's retry policy for jobs that execute this agent.
    /// Enqueue-time flag values take precedence; the annotation is
    /// the agent-side default.
    Retry {
        max_attempts: u64,
        backoff: Option<crate::expr::Backoff>,
        span: Span,
    },
    /// `@idempotency(key: order_id)` (slice 45q). Names the agent
    /// PARAMETER whose value derives the durable job's idempotency
    /// key. The checker verifies the name matches a declared
    /// parameter of String or Int type.
    Idempotency { key: Ident, span: Span },
}

impl AgentAttribute {
    /// Span of the `@name` annotation, used for diagnostics.
    pub fn span(&self) -> Span {
        match self {
            Self::Replayable { span } => *span,
            Self::Deterministic { span } => *span,
            Self::Wrapping { span } => *span,
            Self::GroundedPure { span } => *span,
            Self::Retry { span, .. } => *span,
            Self::Idempotency { span, .. } => *span,
        }
    }

    /// Stable name used in diagnostics and parser lookup.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Replayable { .. } => "replayable",
            Self::Deterministic { .. } => "deterministic",
            Self::Wrapping { .. } => "wrapping",
            Self::GroundedPure { .. } => "grounded_pure",
            Self::Retry { .. } => "retry",
            Self::Idempotency { .. } => "idempotency",
        }
    }

    /// `@deterministic` implies `@replayable`. An agent marked
    /// only `@deterministic` still satisfies every replayability
    /// invariant. Callers checking one attribute or the other
    /// use these helpers rather than pattern-matching directly.
    pub fn is_replayable(attrs: &[AgentAttribute]) -> bool {
        attrs
            .iter()
            .any(|a| matches!(a, Self::Replayable { .. } | Self::Deterministic { .. }))
    }

    pub fn is_deterministic(attrs: &[AgentAttribute]) -> bool {
        attrs
            .iter()
            .any(|a| matches!(a, Self::Deterministic { .. }))
    }

    pub fn is_wrapping(attrs: &[AgentAttribute]) -> bool {
        attrs.iter().any(|a| matches!(a, Self::Wrapping { .. }))
    }

    /// True when any of `attrs` carries `@grounded_pure`. Slice 9
    /// uses this to gate the IR reachability check.
    pub fn is_grounded_pure(attrs: &[AgentAttribute]) -> bool {
        attrs
            .iter()
            .any(|a| matches!(a, Self::GroundedPure { .. }))
    }
}

/// An eval declaration. The body executes setup code and the trailing
/// assertions validate either values or the execution trace shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalDecl {
    pub name: Ident,
    /// `approvals: approve all | deny all`, the body's first line.
    #[serde(default)]
    pub approvals: Option<CheckApprovals>,
    pub body: Block,
    pub assertions: Vec<EvalAssert>,
    pub span: Span,
}

/// What a `test` or an `eval` answers when its body reaches an `approve`:
/// the `approvals:` line. A check never asks a person, so one that
/// reaches an `approve` with no line fails and says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckApprovals {
    /// `approvals: approve all`
    ApproveAll,
    /// `approvals: deny all`
    DenyAll,
}

/// A `test` declaration. Tests are deterministic developer checks over
/// ordinary setup code plus assertions. They reuse eval assertion syntax so
/// value checks and trace/process checks share one assertion model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestDecl {
    pub name: Ident,
    #[serde(default)]
    pub trace_fixture: Option<String>,
    /// `approvals: approve all | deny all`, the body's first line.
    #[serde(default)]
    pub approvals: Option<CheckApprovals>,
    /// The `caller:` line: who calls the actions the test calls
    /// directly, as a server would see them
    /// (docs/proposals/a-test-calls-as-a-person.md).
    #[serde(default)]
    pub caller: Option<TestCaller>,
    pub body: Block,
    pub assertions: Vec<EvalAssert>,
    pub span: Span,
}

/// A test's `caller:` line: nobody signed in, or one signed-in person.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestCaller {
    pub who: TestCallerWho,
    /// The `caller` word.
    pub span: Span,
}

/// Who a test's `caller:` line says is calling.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TestCallerWho {
    /// `caller: signed_out`
    SignedOut,
    /// `caller:` with an indented `id`, `display_name`, `permissions` and,
    /// when the program uses them, `roles` and `tenant`.
    Person(TestPerson),
}

/// A signed-in person a test calls as. `permissions` are held directly;
/// `roles` grant more through the program's `identity` block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestPerson {
    pub id: String,
    pub display_name: String,
    pub permissions: Vec<String>,
    /// Each role as written, with where, so an undeclared one is named
    /// at its line.
    pub roles: Vec<Ident>,
    pub tenant: Option<String>,
}

/// Why `assert refused <call> because <reason>` expects the call refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusalReason {
    /// `because signed_out`: the action needs a signed-in person and
    /// nobody is signed in.
    SignedOut,
    /// `because forbidden`: the person lacks a role or permission the
    /// action's `requires` names.
    Forbidden,
}

impl RefusalReason {
    /// The word written after `because`.
    pub fn word(self) -> &'static str {
        match self {
            Self::SignedOut => "signed_out",
            Self::Forbidden => "forbidden",
        }
    }
}

/// A reusable test data factory. Fixtures are callable from `test` and `mock`
/// bodies, but they are not production agents and are not exposed through
/// normal package metadata as executable app entry points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FixtureDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    pub body: Block,
    pub span: Span,
}

/// A test-only override for a tool or a prompt. Mocks must match the
/// target's signature exactly, so tests cannot accidentally weaken the
/// contract they are standing in for.
///
/// The target is written the way a call to it is: `mock lookup(...)` for
/// a name declared in the file or imported with `use`, `mock ai.lookup(...)`
/// for a member of a module imported whole as `ai`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MockDecl {
    /// The module part of `mock ai.lookup(...)`: the import's alias.
    /// `None` for `mock lookup(...)`.
    #[serde(default)]
    pub module: Option<Ident>,
    /// The tool or prompt replaced: `lookup` in both spellings.
    pub target: Ident,
    pub params: Vec<Param>,
    pub return_ty: TypeRef,
    pub body: Block,
    #[serde(default)]
    pub effect_row: EffectRow,
    pub span: Span,
}

impl MockDecl {
    /// The target as written: `lookup` or `ai.lookup`.
    pub fn written_target(&self) -> String {
        match &self.module {
            Some(module) => format!("{}.{}", module.name, self.target.name),
            None => self.target.name.clone(),
        }
    }
}

/// An assertion inside an `eval` block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EvalAssert {
    /// `assert <expr>` or `assert <expr> with confidence P over N runs`
    Value {
        expr: Expr,
        confidence: Option<f64>,
        runs: Option<u64>,
        span: Span,
    },
    /// `assert_snapshot <expr>`
    Snapshot { expr: Expr, span: Span },
    /// `assert called <tool>`
    Called { tool: Ident, span: Span },
    /// `assert approved <label>`
    Approved { label: Ident, span: Span },
    /// `assert <call> stops at <label>`: the call asked for the approval
    /// `<label>`, was told no, and stopped there, so nothing after that
    /// `approve` line ran.
    StopsAt { call: Expr, label: Ident, span: Span },
    /// `assert refused <call> because signed_out | forbidden`: the call,
    /// a direct call to an action, was refused for the test's caller for
    /// that reason, before the action did anything.
    Refused { call: Expr, because: RefusalReason, span: Span },
    /// `assert cost < $0.50`
    Cost {
        op: BinaryOp,
        /// Exact, as written (exact money XM-3b).
        #[serde(with = "corvid_decimal::json_number")]
        bound: corvid_decimal::Decimal,
        span: Span,
    },
    /// `assert called <A> before <B>`
    Ordering {
        before: Ident,
        after: Ident,
        span: Span,
    },
    /// `assert similar <expr>, <expr> min <float>` (slice 46h) —
    /// deterministic word-set similarity between the two rendered
    /// values must reach `min` (0..=1). No LLM cost.
    Similar {
        expr: Expr,
        expected: Expr,
        min: f64,
        span: Span,
    },
    /// `assert judged <expr>, "criteria" min <float>` (slice 46h)
    /// — an LLM judge scores the value against the criteria; the
    /// score must reach `min` (0..=1). The judge call flows
    /// through the normal LLM path (traced, cost-accounted, so
    /// eval `--max-spend` sees it).
    Judged {
        expr: Expr,
        criteria: String,
        min: f64,
        span: Span,
    },
}

/// `model Name:` declaration — a catalog entry for an LLM.
///
/// Each model carries a map of property name → value describing
/// cost, capability, latency, jurisdiction, privacy tier, specialty,
/// and so on. The set of valid property names is *not* hardcoded:
/// any property that corresponds to a declared dimension (built-in
/// or custom via `corvid.toml`) is accepted. This mirrors Phase 20g
/// invention #6 — the effect system is user-extensible, and the
/// model catalog extends alongside it without compiler changes.
///
/// Example:
///
/// ```text
/// model haiku:
///     input_cost_per_million: $0.25
///     output_cost_per_million: $1.25
///     capability: basic
///     latency: fast
///     max_context: 200000
///     jurisdiction: us_hosted
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelDecl {
    pub name: Ident,
    pub fields: Vec<ModelField>,
    /// Module-level visibility (slice 45o): `public model x:`
    /// makes the model importable via `use`.
    #[serde(default)]
    pub visibility: Visibility,
    pub span: Span,
}

/// One property on a `model` block — a name and its value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelField {
    pub name: Ident,
    pub value: crate::effect::DimensionValue,
    pub span: Span,
}
