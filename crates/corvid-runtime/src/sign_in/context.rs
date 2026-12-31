//! The serve-time auth configuration (slice 52e): everything the login
//! routes need, resolved once at startup from the `identity` block.
//!
//! Translating the declared policy here — providers, first-login policy,
//! tenant source, cookie posture — means the handlers stay thin and the
//! consequential choices (which provider, open vs invited, where the
//! tenant comes from) are resolved and validated before the listener
//! binds. A provider whose credentials or discovery cannot be resolved
//! is a startup error, never a route that half-works.

use std::collections::HashMap;
use std::sync::Arc;

use corvid_ast::{
    FirstLoginPolicy as AstFirstLogin, IdentityDecl, SameSite, TenantAssignment,
};
use crate::jwt_verify::{JwksFetcher, ReqwestJwksFetcher};
use crate::{FirstLoginPolicy, SessionAuthRuntime, TenantSource};

use crate::sign_in::identity::ProviderGateway;
use super::net::HttpProviderGateway;
use super::provider::{
    resolve_provider, IdentityVerification, OAuthProviderConfig, ResolvedProvider,
};

/// The tenant recorded on a first-login OAuth state row. A login has no
/// real tenant until provisioning assigns one, so its state uses this
/// fixed sentinel; the callback presents the same sentinel, so the
/// single-use / expiry checks still apply.
pub const LOGIN_STATE_TENANT: &str = "__corvid_login__";

/// The session cookie posture, resolved from the identity block's
/// session config (or the safe defaults).
#[derive(Debug, Clone)]
pub struct CookieSettings {
    pub name: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: &'static str,
}

impl Default for CookieSettings {
    fn default() -> Self {
        Self {
            name: crate::route_policy::SESSION_COOKIE.to_string(),
            secure: true,
            http_only: true,
            same_site: "Strict",
        }
    }
}

/// The providers the development sign-in page of `corvid serve
/// --dev-sign-in` stands in for: the ones declared with no credentials in
/// the environment. Present on an `AuthContext` only when the flag was
/// given. The page itself is `corvid serve`'s.
#[derive(Debug, Clone, Default)]
pub struct DevSignIn {
    pub providers: std::collections::HashSet<String>,
    /// The file the users made on the page and their sessions are kept in
    /// (`route_policy::dev_sign_in_store_in`), or `None` when the server
    /// has no data directory and keeps them in memory. What the server
    /// tells a developer about where they are kept is read from here, so
    /// it cannot name a place the store was not opened at.
    pub store: Option<std::path::PathBuf>,
}

impl DevSignIn {
    /// Where the users made on the page and their sessions outlive the
    /// server: [`DevSignIn::store`], unless the server keeps nothing past
    /// its run (`CORVID_SERVE_STATE=memory`). A built server in that state
    /// still opens a file, in a directory it removes when it stops, so its
    /// processes share what the page makes; nothing of it is kept. The page
    /// and the warning a server starts with both say where from here.
    pub fn kept_after_stop(&self) -> Option<&std::path::Path> {
        self.store.as_deref().filter(|_| !crate::data_dir::keeps_nothing())
    }
}

/// Everything the auth routes read at request time.
pub struct AuthContext {
    pub auth: Arc<SessionAuthRuntime>,
    pub providers: HashMap<String, OAuthProviderConfig>,
    pub first_login: FirstLoginPolicy,
    pub tenant: TenantSource,
    pub tenant_claim_name: Option<String>,
    /// The role an `open` signup receives (`provisioning: default_role`),
    /// or `None` for least privilege (slice 52f).
    pub default_role: Option<String>,
    /// The identity block's role → permission mapping (slice 52f), used
    /// to resolve an actor's effective permissions when enforcing a
    /// route's `requires permission(...)`.
    pub role_permissions: HashMap<String, Vec<String>>,
    /// Per-serve secret for CSRF double-submit HMAC tokens (slice 52f).
    pub csrf_secret: Vec<u8>,
    pub cookie: CookieSettings,
    pub session_lifetime_secs: u64,
    pub gateway: Arc<dyn ProviderGateway + Send + Sync>,
    pub jwks_fetcher: Arc<dyn JwksFetcher>,
    /// The externally reachable base URL (`https://app.example.com`) used
    /// to build the provider `redirect_uri`. `None` falls back to the
    /// request's `Host` header.
    pub public_base_url: Option<String>,
    /// Where the callback sends the browser after a successful login.
    pub post_login_redirect: String,
    /// The longest a person may grant an assistant authority, in seconds
    /// (B11 `delegation: up_to`). `None`: no grant can be issued, and the
    /// grant routes are not served.
    pub delegation_cap_secs: Option<u64>,
    /// The providers declared with `keep_token:` (user credentials C2), by
    /// route name: sign-in keeps their access token, and no other.
    pub kept_providers: std::collections::HashSet<String>,
    /// The kept providers declared `refreshed` (user credentials C3b):
    /// sign-in keeps their refresh token too.
    pub refreshed_providers: std::collections::HashSet<String>,
    /// Where sign-in keeps those tokens; `corvid serve` gives the same store
    /// to its runtime, which `by.token(...)` reads.
    pub caller_tokens: crate::caller_tokens::CallerTokens,
    /// `corvid serve --dev-sign-in`: the local sign-in page is served, in
    /// place of the providers it names. `None` without the flag.
    pub dev_sign_in: Option<DevSignIn>,
}

const DEFAULT_SESSION_LIFETIME_SECS: u64 = 8 * 3600;

/// The auth store `corvid serve` keeps in its data directory: sessions,
/// actors, their roles and the auth audit log. `corvid auth grant` and its
/// siblings open this same file, so a grant is one serve reads.
pub fn auth_store_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    crate::route_policy::auth_store_in(data_dir)
}

impl AuthContext {
    /// The app's sign-in links: the `/auth/<provider>/login` route of each
    /// provider that has its credentials, by name in order. Under
    /// `--dev-sign-in` the providers without credentials are one link, to
    /// the development sign-in page itself: sending a person by way of
    /// `/auth/google/login` looked as if they were being sent to Google.
    /// Both servers offer these, so a signed-out browser is sent to the
    /// same place on either.
    pub fn sign_in_ways(&self) -> Vec<String> {
        let mut ways = crate::browser_answers::sign_in_ways(self.providers.keys());
        if self.dev_sign_in.as_ref().is_some_and(|dev| !dev.providers.is_empty()) {
            ways.push(crate::sign_in::dev::DEV_SIGN_IN_PATH.to_string());
        }
        ways
    }

    /// Build the auth context from a declared identity block, reading
    /// client credentials + configuration from the process environment.
    /// Uses the production HTTP gateway + JWKS fetcher. When `data_dir`
    /// is `Some`, the session + external-identity store persists there
    /// (`auth.sqlite`) and survives a restart; otherwise it is in-memory
    /// (slice 52f).
    ///
    /// With `dev_sign_in` the store is a file of its own in `data_dir`
    /// (`route_policy::dev_sign_in_store_in`), never `auth.sqlite`: a
    /// user made on the development sign-in page must never be in a store
    /// that a later run without the flag opens. Kept on disk so that a
    /// request held for approval and the person who asked both survive a
    /// restart on the developer's own computer.
    pub fn from_identity(
        identity: &IdentityDecl,
        data_dir: Option<&std::path::Path>,
        dev_sign_in: bool,
        trust: &crate::http_trust::HttpTrust,
    ) -> Result<Self, String> {
        // Every call to the identity provider (discovery, its signing
        // keys, the token and userinfo endpoints) trusts what `[http]
        // trust` names besides the built-in roots.
        let gateway: Arc<dyn ProviderGateway + Send + Sync> =
            Arc::new(HttpProviderGateway::new(trust)?);
        let jwks_fetcher: Arc<dyn JwksFetcher> =
            Arc::new(ReqwestJwksFetcher::new(trust).map_err(|e| format!("failed to build the signing-key client: {e}"))?);
        let dev_store = data_dir.filter(|_| dev_sign_in).map(|dir| crate::route_policy::sessions_store_in(dir, true));
        let auth = Arc::new(match (&dev_store, data_dir) {
            (Some(store), _) => SessionAuthRuntime::open(store)
                .map_err(|e| format!("failed to open the development sign-in store: {e}"))?,
            (None, Some(dir)) => SessionAuthRuntime::open(crate::route_policy::sessions_store_in(dir, false))
                .map_err(|e| format!("failed to open durable auth store: {e}"))?,
            (None, None) => SessionAuthRuntime::open_in_memory()
                .map_err(|e| format!("failed to open auth store: {e}"))?,
        });
        let mut context = Self::build(identity, auth, gateway, jwks_fetcher, &|key| {
            std::env::var(key).ok()
        }, dev_sign_in, trust)?;
        if let Some(dev) = context.dev_sign_in.as_mut() {
            dev.store = dev_store;
        }
        // A server that keeps its sessions keeps the secret their CSRF
        // tokens are signed with, so a restart does not refuse every
        // signed-in person's next write (readiness 192). A secret set in
        // the environment wins.
        if let (Some(dir), false) = (data_dir, csrf_secret_is_set()) {
            context.csrf_secret = kept_csrf_secret(dir)?;
        }
        Ok(context)
    }

    /// The testable core: policy translation + provider resolution with
    /// injected store, gateway, JWKS fetcher, and environment.
    pub fn build(
        identity: &IdentityDecl,
        auth: Arc<SessionAuthRuntime>,
        gateway: Arc<dyn ProviderGateway + Send + Sync>,
        jwks_fetcher: Arc<dyn JwksFetcher>,
        env: &dyn Fn(&str) -> Option<String>,
        dev_sign_in: bool,
        trust: &crate::http_trust::HttpTrust,
    ) -> Result<Self, String> {
        let provisioning = identity.provisioning.as_ref().ok_or_else(|| {
            // The checker (E5210) guarantees this is present; a serve that
            // reaches here without it refuses rather than guess a policy.
            "identity block has no provisioning policy (should have been a compile error)"
                .to_string()
        })?;
        let first_login = match provisioning.first_login {
            AstFirstLogin::Open => FirstLoginPolicy::Open,
            AstFirstLogin::Invited => FirstLoginPolicy::Invited,
            AstFirstLogin::ApprovalRequired => {
                return Err(
                    "`first_login: approval_required` is not executable yet (should have been a compile error)"
                        .to_string(),
                )
            }
        };
        let (tenant, tenant_claim_name) = match &provisioning.tenant {
            TenantAssignment::Fixed(id) => (TenantSource::Fixed(id.clone()), None),
            TenantAssignment::FromInvitation => (TenantSource::FromInvitation, None),
            TenantAssignment::ClaimMapping { claim, allowlist } => (
                TenantSource::Claim {
                    claim: claim.clone(),
                    allowlist: allowlist.clone(),
                },
                Some(claim.clone()),
            ),
        };

        let mut providers = HashMap::new();
        let mut dev = dev_sign_in.then(DevSignIn::default);
        for provider in &identity.providers {
            // With the flag, a provider with no credentials is not
            // resolved: the development sign-in page stands in for it.
            if let Some(dev) = dev.as_mut() {
                if !super::provider::has_credentials(provider, env) {
                    dev.providers.insert(provider.kind.wire_name());
                    continue;
                }
            }
            match resolve_provider(provider, env)? {
                ResolvedProvider::Ready(config) => {
                    providers.insert(config.provider_name.clone(), *config);
                }
                ResolvedProvider::NeedsDiscovery(needs) => {
                    let config = discover_oidc_provider(&needs, trust)?;
                    providers.insert(config.provider_name.clone(), config);
                }
            }
        }

        let cookie = cookie_settings(identity);
        let session_lifetime_secs = identity
            .session
            .as_ref()
            .and_then(|s| s.lifetime_secs)
            .unwrap_or(DEFAULT_SESSION_LIFETIME_SECS);

        let role_permissions = identity.role_permissions().into_iter().collect();

        Ok(Self {
            auth,
            providers,
            first_login,
            tenant,
            tenant_claim_name,
            default_role: provisioning.default_role.clone(),
            role_permissions,
            csrf_secret: random_csrf_secret(),
            cookie,
            session_lifetime_secs,
            gateway,
            jwks_fetcher,
            public_base_url: env("CORVID_PUBLIC_URL").filter(|v| !v.trim().is_empty()),
            post_login_redirect: env("CORVID_POST_LOGIN_REDIRECT")
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "/".to_string()),
            // The checker refused a cap outside the bounds, by the same rule.
            delegation_cap_secs: identity.delegation.as_ref().and_then(|policy| corvid_types::delegation::cap_seconds(policy).ok()),
            kept_providers: identity.providers.iter().filter(|p| p.keep_token.is_some()).map(|p| p.kind.wire_name()).collect(),
            refreshed_providers: identity
                .providers
                .iter()
                .filter(|p| p.keep_token.as_ref().is_some_and(|keep| keep.refreshed))
                .map(|p| p.kind.wire_name())
                .collect(),
            caller_tokens: crate::caller_tokens::CallerTokens::default(),
            dev_sign_in: dev,
        })
    }
}

/// The file a server with a data directory keeps its CSRF secret in.
pub fn csrf_secret_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("csrf-secret")
}

/// Whether `CORVID_CSRF_SECRET` names a secret.
fn csrf_secret_is_set() -> bool {
    std::env::var("CORVID_CSRF_SECRET").is_ok_and(|secret| !secret.trim().is_empty())
}

/// The CSRF secret a deployment checks tokens with, by the one rule both
/// servers follow: `CORVID_CSRF_SECRET` when it is set, else the one kept
/// in the data directory. With neither, the reason, naming both.
pub fn deployment_csrf_secret() -> Result<Vec<u8>, String> {
    if let Ok(secret) = std::env::var("CORVID_CSRF_SECRET") {
        if !secret.trim().is_empty() {
            return Ok(secret.into_bytes());
        }
    }
    match crate::data_dir::from_environment()? {
        Some(dir) => kept_csrf_secret(&dir),
        None => Err("CSRF tokens are checked with CORVID_CSRF_SECRET, or a secret kept under CORVID_SERVE_DATA_DIR, and neither is set".into()),
    }
}

/// The CSRF secret kept in `data_dir`: the one written there before, or a
/// new random one, written now and read back by every later start. The
/// file is the server's own user's alone, on Unix and on Windows
/// ([`crate::private_file`]); one other users can read is refused, with
/// how to replace it, as `corvid act` refuses a readable token file.
pub fn kept_csrf_secret(data_dir: &std::path::Path) -> Result<Vec<u8>, String> {
    let path = csrf_secret_in(data_dir);
    let show = path.display();
    match std::fs::read_to_string(&path) {
        Ok(kept) => {
            if kept.trim().is_empty() {
                return Err(format!("{show} is empty; delete it and the server makes a new one"));
            }
            let open = crate::private_file::others_can_read(&path)
                .map_err(|error| format!("could not check who may read the CSRF secret at {show}: {error}"))?;
            if open {
                return Err(format!(
                    "the CSRF secret at {show} can be read by other users of this computer, so any of them could make a form this server accepts; delete the file and start the server again: it makes a new secret only the server's user can read, and pages already open need a reload"
                ));
            }
            return Ok(kept.trim().as_bytes().to_vec());
        }
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("could not read the CSRF secret at {show}: {error}"))
        }
        Err(_) => {}
    }
    let mut bytes = [0u8; 32];
    corvid_crypto::fill_random(&mut bytes).map_err(|error| format!("could not make a CSRF secret: {error}"))?;
    let secret = corvid_hex::encode(&bytes);
    std::fs::create_dir_all(data_dir).map_err(|error| format!("could not create {}: {error}", data_dir.display()))?;
    let written = crate::private_file::write_private_new(&path, secret.as_bytes())
        .map_err(|error| format!("could not write the CSRF secret at {show}: {error}"))?;
    if written {
        Ok(secret.into_bytes())
    } else {
        // Another start wrote it first: use that one.
        kept_csrf_secret(data_dir)
    }
}

/// The CSRF HMAC secret for this serve process. An explicit
/// `CORVID_CSRF_SECRET` (recommended for a durable/replicated deployment
/// so tokens survive a restart and are consistent across replicas) is
/// used verbatim; otherwise a fresh random 32-byte secret is generated
/// per process.
fn random_csrf_secret() -> Vec<u8> {
    if let Ok(secret) = std::env::var("CORVID_CSRF_SECRET") {
        if !secret.trim().is_empty() {
            return secret.into_bytes();
        }
    }
    let mut secret = vec![0u8; 32];
    corvid_crypto::fill_random(&mut secret).expect("the operating system supplies entropy");
    secret
}

fn cookie_settings(identity: &IdentityDecl) -> CookieSettings {
    let mut settings = CookieSettings::default();
    if let Some(session) = &identity.session {
        settings.secure = session.cookie.secure;
        settings.http_only = session.cookie.http_only;
        settings.same_site = match session.cookie.same_site {
            SameSite::Strict => "Strict",
            SameSite::Lax => "Lax",
            SameSite::None => "None",
        };
    }
    settings
}

/// Resolve a generic `oidc` provider by fetching its discovery document
/// and pinning the endpoints + signing algorithm. Runs at startup, so a
/// discovery failure refuses to start rather than surfacing mid-login.
fn discover_oidc_provider(
    needs: &super::provider::DiscoveryNeeded,
    trust: &crate::http_trust::HttpTrust,
) -> Result<OAuthProviderConfig, String> {
    let client = trust
        .blocking_client_builder()
        .user_agent("corvid-serve")
        .build()
        .map_err(|e| format!("failed to build discovery client: {}", crate::library_error::message(&e)))?;
    let doc: serde_json::Value = client
        .get(&needs.discovery_url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| {
            format!(
                "OIDC discovery failed for `{}` ({}): {}",
                needs.provider_name, crate::http_redact::printable_address(&needs.discovery_url), crate::library_error::message(&e)
            )
        })?;
    let field = |key: &str| -> Result<String, String> {
        doc.get(key)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| {
                format!(
                    "OIDC discovery document for `{}` is missing `{key}`",
                    needs.provider_name
                )
            })
    };
    let issuer = field("issuer")?;
    let authorize_url = field("authorization_endpoint")?;
    let token_url = field("token_endpoint")?;
    let jwks_url = field("jwks_uri")?;
    let algorithm = doc
        .get("id_token_signing_alg_values_supported")
        .and_then(|v| v.as_array())
        .and_then(|algs| {
            // Prefer RS256, else the first advertised alg we support.
            let names: Vec<&str> = algs.iter().filter_map(|a| a.as_str()).collect();
            for preferred in ["RS256", "ES256", "EdDSA"] {
                if names.contains(&preferred) {
                    return Some(preferred.to_string());
                }
            }
            names.first().map(|s| s.to_string())
        })
        .unwrap_or_else(|| "RS256".to_string());
    Ok(OAuthProviderConfig {
        provider_name: needs.provider_name.clone(),
        authorize_url,
        token_url,
        scopes: needs.scopes.clone(),
        verification: IdentityVerification::Oidc {
            issuer,
            jwks_url,
            algorithm,
        },
        client_id: needs.client_id.clone(),
        client_secret: needs.client_secret.clone(),
    })
}

#[cfg(test)]
mod kept_secret_tests {
    use super::*;

    /// A server with a data directory makes its CSRF secret once and reads
    /// the same one back at every later start (readiness 192): a restart
    /// no longer refuses every signed-in person's next write.
    #[test]
    fn the_csrf_secret_is_made_once_and_kept_across_starts() {
        let dir = tempfile::tempdir().unwrap();
        let first = kept_csrf_secret(dir.path()).unwrap();
        assert_eq!(first.len(), 64, "32 random bytes, written as hex");
        assert_eq!(kept_csrf_secret(dir.path()).unwrap(), first, "a later start reads the same secret");
        assert_eq!(std::fs::read_to_string(csrf_secret_in(dir.path())).unwrap().as_bytes(), &first[..]);
        let other = tempfile::tempdir().unwrap();
        assert_ne!(kept_csrf_secret(other.path()).unwrap(), first, "each data directory has its own");
    }

    /// Runs on every system, Windows included, where the file's access
    /// list is what makes it private (readiness 276). Before, a Windows
    /// server's secret had whatever its folder's access list gave.
    #[test]
    fn a_new_csrf_secret_is_readable_by_the_servers_user_only() {
        let dir = tempfile::tempdir().unwrap();
        kept_csrf_secret(&dir.path().join("data")).unwrap();
        let file = csrf_secret_in(&dir.path().join("data"));
        assert!(!crate::private_file::others_can_read(&file).unwrap(), "only the server's own user may read it");
        let left: Vec<_> = std::fs::read_dir(dir.path().join("data")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, vec![std::ffi::OsString::from("csrf-secret")], "nothing but the secret is left");
    }

    /// A kept secret others can read is refused with how to replace it,
    /// and the refusal never shows the secret. Runs on Unix and Windows.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_csrf_secret_others_can_read_is_refused_with_the_fix() {
        let dir = tempfile::tempdir().unwrap();
        let secret = kept_csrf_secret(dir.path()).unwrap();
        let file = csrf_secret_in(dir.path());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        #[cfg(windows)]
        crate::private_windows::let_everyone_read(&file);
        assert!(crate::private_file::others_can_read(&file).unwrap());
        let refused = kept_csrf_secret(dir.path()).unwrap_err();
        assert!(refused.contains("can be read by other users") && refused.contains("delete the file"), "the refusal names the fix");
        assert!(!refused.contains(std::str::from_utf8(&secret).unwrap()), "the refusal shows the secret");
    }

    #[test]
    fn an_empty_secret_file_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(csrf_secret_in(dir.path()), "  \n").unwrap();
        let refused = kept_csrf_secret(dir.path()).unwrap_err();
        assert!(refused.contains("is empty") && refused.contains("csrf-secret"), "{refused}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sign_in::identity::{TokenExchange, TokenResponse};
    use corvid_ast::{
        CookieConfig, Ident, IdentityProvider, ProviderKind, ProvisioningPolicy, SessionConfig,
        Span,
    };

    struct NullGateway;
    impl ProviderGateway for NullGateway {
        fn exchange_code(
            &self,
            _c: &OAuthProviderConfig,
            _e: &TokenExchange<'_>,
        ) -> Result<TokenResponse, String> {
            Err("unused".to_string())
        }
        fn fetch_userinfo(&self, _u: &str, _a: &str) -> Result<serde_json::Value, String> {
            Err("unused".to_string())
        }

        fn refresh(&self, _c: &OAuthProviderConfig, _r: &str) -> Result<TokenResponse, crate::sign_in::identity::RefreshFailure> {
            Err(crate::sign_in::identity::RefreshFailure::Unavailable("unused".to_string()))
        }
    }

    fn identity(
        providers: Vec<ProviderKind>,
        first_login: AstFirstLogin,
        tenant: TenantAssignment,
        session: Option<SessionConfig>,
    ) -> IdentityDecl {
        IdentityDecl {
            name: Ident {
                name: "users".to_string(),
                span: Span::new(0, 0),
            },
            providers: providers
                .into_iter()
                .map(|kind| IdentityProvider {
                    kind,
                    keep_token: None,
                    span: Span::new(0, 0),
                })
                .collect(),
            session,
            linking: None,
            delegation: None,
            encryption: None,
            provisioning: Some(ProvisioningPolicy {
                first_login,
                tenant,
                default_role: None,
                span: Span::new(0, 0),
            }),
            roles: Vec::new(),
            span: Span::new(0, 0),
        }
    }

    fn build(id: &IdentityDecl, env: &[(&str, &str)]) -> Result<AuthContext, String> {
        let map: HashMap<String, String> =
            env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let reader = move |key: &str| map.get(key).cloned();
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let jwks = Arc::new(crate::jwt_verify::mock_idp::MockIdp::new("i", "a").fetcher());
        AuthContext::build(id, auth, Arc::new(NullGateway), jwks, &reader, false, &crate::http_trust::HttpTrust::built_in_only())
    }

    #[test]
    fn open_fixed_google_translates_and_resolves_the_provider() {
        let id = identity(
            vec![ProviderKind::Google],
            AstFirstLogin::Open,
            TenantAssignment::Fixed("public".to_string()),
            None,
        );
        let ctx = build(
            &id,
            &[
                ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "gid"),
                ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "gsecret"),
            ],
        )
        .unwrap();
        assert!(matches!(ctx.first_login, FirstLoginPolicy::Open));
        assert!(matches!(ctx.tenant, TenantSource::Fixed(ref t) if t == "public"));
        assert!(ctx.tenant_claim_name.is_none());
        assert!(ctx.providers.contains_key("google"));
        // Safe cookie defaults.
        assert!(ctx.cookie.secure && ctx.cookie.http_only);
        assert_eq!(ctx.cookie.same_site, "Strict");
    }

    #[test]
    fn invited_from_invitation_translates() {
        let id = identity(
            vec![ProviderKind::Github],
            AstFirstLogin::Invited,
            TenantAssignment::FromInvitation,
            None,
        );
        let ctx = build(
            &id,
            &[
                ("CORVID_OAUTH_GITHUB_CLIENT_ID", "id"),
                ("CORVID_OAUTH_GITHUB_CLIENT_SECRET", "secret"),
            ],
        )
        .unwrap();
        assert!(matches!(ctx.first_login, FirstLoginPolicy::Invited));
        assert!(matches!(ctx.tenant, TenantSource::FromInvitation));
        assert!(ctx.providers.contains_key("github"));
    }

    #[test]
    fn claim_mapping_sets_the_tenant_claim_name() {
        let id = identity(
            vec![ProviderKind::Google],
            AstFirstLogin::Open,
            TenantAssignment::ClaimMapping {
                claim: "org_id".to_string(),
                allowlist: vec!["acme".to_string()],
            },
            None,
        );
        let ctx = build(
            &id,
            &[
                ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "gid"),
                ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "gsecret"),
            ],
        )
        .unwrap();
        assert_eq!(ctx.tenant_claim_name.as_deref(), Some("org_id"));
        assert!(matches!(ctx.tenant, TenantSource::Claim { .. }));
    }

    #[test]
    fn a_missing_credential_refuses_to_build() {
        let id = identity(
            vec![ProviderKind::Google],
            AstFirstLogin::Open,
            TenantAssignment::Fixed("public".to_string()),
            None,
        );
        let err = build(&id, &[]).err().unwrap();
        assert!(err.contains("CORVID_OAUTH_GOOGLE_CLIENT_ID"), "got: {err}");
    }

    #[test]
    fn custom_cookie_posture_is_carried_through() {
        let session = SessionConfig {
            lifetime_secs: Some(3600),
            cookie: CookieConfig {
                secure: true,
                http_only: true,
                same_site: SameSite::Lax,
                insecure_opt_out: false,
            },
            rotate_on_privilege_change: true,
            span: Span::new(0, 0),
        };
        let id = identity(
            vec![ProviderKind::Google],
            AstFirstLogin::Open,
            TenantAssignment::Fixed("public".to_string()),
            Some(session),
        );
        let ctx = build(
            &id,
            &[
                ("CORVID_OAUTH_GOOGLE_CLIENT_ID", "gid"),
                ("CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "gsecret"),
            ],
        )
        .unwrap();
        assert_eq!(ctx.cookie.same_site, "Lax");
        assert_eq!(ctx.session_lifetime_secs, 3600);
    }
}
