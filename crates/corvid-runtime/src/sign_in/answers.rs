//! The sign-in answers (slice 52e, native callers NC-3a): the four
//! `/auth/...` routes an `identity` block implies, as decisions a server
//! answers over HTTP. `corvid serve` adapts them to axum, and a built
//! server's route runner will answer them too. Each takes the plain parts
//! of a request it reads and gives a [`SignInAnswer`].
//!
//! The callback runs a strict order and never trusts a client-supplied
//! identity:
//!
//! 1. validate the single-use `state` (which also carries the PKCE
//!    verifier + the login nonce fingerprint),
//! 2. exchange the authorization code for tokens,
//! 3. verify the ID token (signature / iss / aud / exp / nonce) or fetch
//!    the provider userinfo — establishing a server-verified identity,
//! 4. recognise `(issuer, subject)` or provision under the declared
//!    policy,
//! 5. issue a session and set a Secure/HttpOnly cookie.
//!
//! Any failure yields a generic 401 — the specific reason is audited,
//! not leaked to the caller.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use crate::{OAuthStateCreate, OAuthStatePurpose, ProvisioningRequest, SessionCreate};

use super::context::{AuthContext, LOGIN_STATE_TENANT};
use super::identity::{nonce_fingerprint, resolve_identity, IdentityResolution, TokenExchange};
use super::pkce::{random_token, LoginMaterial};
use super::provider::{IdentityVerification, OAuthProviderConfig};

/// Time-to-live for a pending login's OAuth state row.
const LOGIN_STATE_TTL_MS: u64 = 10 * 60 * 1000;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// What a sign-in route answers: a status, where to go next, the cookies
/// to set (each its own `Set-Cookie`, in order), and a body. A server
/// turns it into its HTTP answer and adds nothing of its own.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SignInAnswer {
    pub status: u16,
    pub location: Option<String>,
    pub set_cookies: Vec<String>,
    pub body: SignInBody,
}

/// A sign-in answer's body.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInBody {
    Empty,
    /// A short sentence, sent as `text/plain`.
    Text(std::borrow::Cow<'static, str>),
    /// Sent as `application/json`.
    Json(serde_json::Value),
    /// A page, sent as `text/html`: one that moves the browser on, answered
    /// with `303` and where to, the page still its body, or one a route
    /// refused a request with, answered with its own status and no
    /// `Location` (`crate::page_answer`).
    Html(String),
}

impl SignInAnswer {
    fn status(status: u16) -> Self {
        Self { status, location: None, set_cookies: Vec::new(), body: SignInBody::Empty }
    }

    fn text(status: u16, text: &'static str) -> Self {
        Self { body: SignInBody::Text(std::borrow::Cow::Borrowed(text)), ..Self::status(status) }
    }

    fn json(status: u16, value: serde_json::Value) -> Self {
        Self { body: SignInBody::Json(value), ..Self::status(status) }
    }

    /// A `302 Found` to `location`.
    pub fn redirect(location: &str) -> Self {
        Self { location: Some(location.to_string()), ..Self::status(302) }
    }
}

/// The query a provider's callback arrives with.
#[derive(Debug, Default, serde::Deserialize)]
pub struct CallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
    pub error: Option<String>,
}

/// `GET /auth/{provider}/login` — mint PKCE/state/nonce, store the
/// single-use login state, and 302 to the provider's authorize URL.
/// The provider sends the person back to the server's public address,
/// never to one read from the request.
pub fn login(ctx: &AuthContext, provider: &str) -> SignInAnswer {
    let Some(config) = ctx.providers.get(provider).cloned() else {
        return SignInAnswer::text(404, "unknown login provider");
    };
    let Some(redirect_uri) = callback_redirect_uri(ctx, provider) else {
        return no_public_address();
    };
    let material = LoginMaterial::generate();
    let is_oidc = matches!(config.verification, IdentityVerification::Oidc { .. });

    let state_row = OAuthStateCreate {
        id: format!("oauthstate-{}", random_token()),
        provider: provider.to_string(),
        tenant_id: LOGIN_STATE_TENANT.to_string(),
        actor_id: None,
        purpose: OAuthStatePurpose::Login,
        raw_state: material.state.clone(),
        pkce_verifier_ref: material.verifier.clone(),
        nonce_fingerprint: nonce_fingerprint(&material.nonce),
        expires_ms: now_ms().saturating_add(LOGIN_STATE_TTL_MS),
        replay_key: material.state.clone(),
    };
    if ctx.auth.create_oauth_state(state_row).is_err() {
        return SignInAnswer::text(500, "could not start login");
    }

    let mut params: Vec<(&str, &str)> = vec![
        ("response_type", "code"),
        ("client_id", &config.client_id),
        ("redirect_uri", &redirect_uri),
        ("scope", &config.scopes),
        ("state", &material.state),
    ];
    // PKCE + nonce apply to the OIDC providers; the OAuth2-only providers
    // rely on the client secret + state.
    if is_oidc {
        params.push(("nonce", &material.nonce));
        params.push(("code_challenge", &material.challenge));
        params.push(("code_challenge_method", "S256"));
    }
    match reqwest::Url::parse_with_params(&config.authorize_url, &params) {
        Ok(url) => SignInAnswer::redirect(url.as_str()),
        Err(_) => SignInAnswer::text(500, "invalid authorize url"),
    }
}

/// `GET /auth/{provider}/callback` — the strict callback order. It blocks
/// (the database, the code exchange and JWKS or userinfo over HTTP), so an
/// async server runs it off its executor.
/// `cookie_header` is the request's `Cookie` header, which may carry the
/// page to return to.
pub fn callback(ctx: &AuthContext, provider: &str, query: CallbackQuery, cookie_header: Option<&str>) -> SignInAnswer {
    let Some(config) = ctx.providers.get(provider).cloned() else {
        return SignInAnswer::text(404, "unknown login provider");
    };
    if query.error.is_some() {
        return SignInAnswer::text(401, "login was denied at the provider");
    }
    let (Some(code), Some(state)) = (query.code, query.state) else {
        return SignInAnswer::text(400, "callback is missing code or state");
    };
    let Some(redirect_uri) = callback_redirect_uri(ctx, provider) else {
        return no_public_address();
    };
    let trace_id = format!("oauth-callback-{}", random_token());
    match run_callback(ctx, &config, provider, &code, &state, &redirect_uri, &trace_id) {
        Ok(login) => signed_in(ctx, &login, cookie_header),
        // A login failure is deliberately opaque to the caller; the
        // specific reason is in the audit log.
        Err(_) => SignInAnswer::text(401, "login failed"),
    }
}

/// The answer to a completed sign-in: the two cookies of the session and
/// a redirect into the application. Every way of signing in answers with
/// this, so a session is the same whichever way it was made.
///
/// The redirect goes back to the page kept while the person signed in
/// ([`remembering_return`]) when the request's `Cookie` header carries
/// one, and clears it; otherwise to the configured page after sign-in.
pub fn signed_in(ctx: &AuthContext, login: &LoginSession, cookie_header: Option<&str>) -> SignInAnswer {
    let session_cookie = session_cookie(ctx, &login.session_token, ctx.session_lifetime_secs);
    // The CSRF token is a readable (non-HttpOnly) cookie the client
    // echoes in a header on mutations; double-submit binds it to the
    // session. HMAC over the session's binding id makes it unforgeable.
    let csrf_token = crate::mint_csrf_token(&login.csrf_binding, &ctx.csrf_secret).unwrap_or_default();
    let csrf_cookie = csrf_cookie(ctx, &csrf_token, ctx.session_lifetime_secs);
    // Each cookie is its own `Set-Cookie`. Sent as one list of header
    // pairs, the second once replaced the first, and the browser was never
    // sent the session cookie.
    let mut set_cookies = vec![session_cookie, csrf_cookie];
    let kept = cookie_header.and_then(|raw| crate::route_policy::cookie_value(raw, RETURN_COOKIE));
    if kept.is_some() {
        set_cookies.push(return_cookie(ctx, "", 0));
    }
    let to = kept.as_deref().and_then(kept_return).unwrap_or_else(|| ctx.post_login_redirect.clone());
    SignInAnswer { set_cookies, ..SignInAnswer::redirect(&to) }
}

/// The cookie that holds the page to return to while a person signs in
/// (docs/proposals/sign-in-returns-to-the-page-asked-for.md). It is sent
/// only to the sign-in routes under `/auth`, and lives as long as a
/// pending login does.
const RETURN_COOKIE: &str = "corvid_return_to";
const RETURN_PATH_SCOPE: &str = "/auth";

/// `next` when it is a page of this server a person may be returned to:
/// a path that starts with one `/`, is not a sign-in route, and holds no
/// backslash or control character. A full address, `//host` and `/\host`
/// never pass, so a return can never lead to another site.
pub fn return_path(next: &str) -> Option<&str> {
    let sign_in_route = next == RETURN_PATH_SCOPE || next.starts_with("/auth/") || next.starts_with("/auth?");
    let passes = next.starts_with('/')
        && !next.starts_with("//")
        && !sign_in_route
        && !next.contains('\\')
        && !next.chars().any(char::is_control);
    passes.then_some(next)
}

/// A login's answer, remembering `next` (the page that sent the person to
/// sign in) when it passes [`return_path`]. Every way into signing in
/// answers through this: a provider's login, and the development sign-in
/// a provider without credentials stands for.
pub fn remembering_return(ctx: &AuthContext, mut answer: SignInAnswer, next: Option<&str>) -> SignInAnswer {
    if answer.location.is_some() {
        answer.set_cookies.extend(return_cookie_for(ctx, next));
    }
    answer
}

/// The `Set-Cookie` that keeps `next` while the person signs in, when it
/// passes [`return_path`]. The development sign-in page, reached
/// directly, sets it too.
pub fn return_cookie_for(ctx: &AuthContext, next: Option<&str>) -> Option<String> {
    let path = next.and_then(return_path)?;
    let mut encoded = reqwest::Url::parse("http://return.invalid/").expect("a fixed address");
    encoded.query_pairs_mut().append_pair("to", path);
    let value = encoded.query().unwrap_or_default().trim_start_matches("to=").to_string();
    Some(return_cookie(ctx, &value, LOGIN_STATE_TTL_MS / 1000))
}

/// The page a [`remembering_return`] cookie's value names, checked again.
fn kept_return(value: &str) -> Option<String> {
    let decoded = reqwest::Url::parse(&format!("http://return.invalid/?to={value}")).ok()?;
    let path = decoded.query_pairs().find(|(name, _)| name == "to")?.1.into_owned();
    return_path(&path).map(str::to_string)
}

fn return_cookie(ctx: &AuthContext, value: &str, max_age_secs: u64) -> String {
    let mut cookie = format!("{RETURN_COOKIE}={value}; Path={RETURN_PATH_SCOPE}; Max-Age={max_age_secs}; HttpOnly");
    if ctx.cookie.secure {
        cookie.push_str("; Secure");
    }
    cookie.push_str("; SameSite=Lax");
    cookie
}

/// The CSRF cookie name — readable by client JS (not HttpOnly), so it can
/// be echoed in the `X-CSRF-Token` header on mutating requests.
const CSRF_COOKIE_NAME: &str = "corvid_csrf";

fn csrf_cookie(ctx: &AuthContext, value: &str, max_age_secs: u64) -> String {
    // Deliberately NOT HttpOnly (the client must read it), but Secure +
    // SameSite still apply per the identity block's cookie posture.
    let mut cookie = format!("{CSRF_COOKIE_NAME}={value}; Path=/; Max-Age={max_age_secs}");
    if ctx.cookie.secure {
        cookie.push_str("; Secure");
    }
    cookie.push_str("; SameSite=");
    cookie.push_str(ctx.cookie.same_site);
    cookie
}

/// The blocking heart of the callback (steps 1–5). Returns the raw
/// session token to set as a cookie, or an error whose detail stays in
/// the audit log.
fn run_callback(
    ctx: &AuthContext,
    config: &OAuthProviderConfig,
    provider: &str,
    code: &str,
    state: &str,
    redirect_uri: &str,
    trace_id: &str,
) -> Result<LoginSession, String> {
    let at = now_ms();
    // 1. Validate the single-use state (single-use / expiry / tenant),
    //    recovering the PKCE verifier and nonce fingerprint.
    let resolution = ctx
        .auth
        .resolve_oauth_callback(state, LOGIN_STATE_TENANT, trace_id, at)
        .map_err(|e| e.to_string())?;
    let state_row = resolution.state;

    // 2–4. Exchange the code and establish a server-verified identity.
    let identity = resolve_identity(
        IdentityResolution {
            config,
            exchange: TokenExchange {
                code,
                redirect_uri,
                pkce_verifier: &state_row.pkce_verifier_ref,
            },
            expected_nonce_fingerprint: Some(&state_row.nonce_fingerprint),
            tenant_claim_name: ctx.tenant_claim_name.as_deref(),
            now_ms: at,
        },
        ctx.gateway.as_ref(),
        ctx.jwks_fetcher.clone(),
    )?;

    // 5–6. Recognise the subject or provision under the declared policy.
    let provisioned = ctx
        .auth
        .provision_login(ProvisioningRequest {
            provider,
            issuer: &identity.source,
            subject: &identity.external_id,
            verified_email: identity.email.as_deref(),
            tenant_claim_value: identity.tenant_claim.as_deref(),
            display_name: identity.display_name.as_deref(),
            first_login: ctx.first_login,
            tenant: ctx.tenant.clone(),
            default_role: ctx.default_role.as_deref(),
            trace_id,
            at_ms: at,
        })
        .map_err(|e| e.to_string())?;

    // A provider declared with `keep_token:` keeps the person's access
    // token for `by.token(...)`, and, declared `refreshed`, its refresh
    // token (C3b); every other token is dropped.
    if ctx.kept_providers.contains(provider) {
        if let Some(token) = identity.access_token.clone() {
            let expires_ms = identity.access_expires_in.map(|secs| at.saturating_add(secs.saturating_mul(1000)));
            let refresh = identity.refresh_token.clone().filter(|_| ctx.refreshed_providers.contains(provider));
            if let Err(error) = ctx.caller_tokens.keep(&provisioned.actor.id, provider, token, expires_ms, refresh) {
                eprintln!("corvid serve: a provider token could not be stored, so it lasts only until a restart: {error}");
            }
        }
    }

    // 7. Issue the session only after provisioning succeeds.
    issue_session(ctx, &provisioned.actor.id, &provisioned.actor.tenant_id, at)
}

/// A new session for an actor that exists in `tenant_id`. The one place
/// a session is made, for a provider sign-in and the development one.
pub fn issue_session(ctx: &AuthContext, actor_id: &str, tenant_id: &str, at: u64) -> Result<LoginSession, String> {
    let raw_token = random_token();
    let csrf_binding = random_token();
    ctx.auth
        .create_session(SessionCreate {
            id: format!("session-{}", random_token()),
            actor_id: actor_id.to_string(),
            tenant_id: tenant_id.to_string(),
            raw_token: raw_token.clone(),
            issued_ms: at,
            expires_ms: at.saturating_add(ctx.session_lifetime_secs.saturating_mul(1000)),
            csrf_binding_id: csrf_binding.clone(),
        })
        .map_err(|e| e.to_string())?;
    Ok(LoginSession {
        session_token: raw_token,
        csrf_binding,
    })
}

/// The credentials a successful callback issues: the session token (an
/// HttpOnly cookie) and the CSRF binding (a readable cookie the client
/// echoes in a header on mutations).
#[derive(Debug)]
pub struct LoginSession {
    session_token: String,
    csrf_binding: String,
}

/// `POST /auth/logout` — revoke the session and clear the cookie.
/// `cookie_header` is the request's `Cookie` header.
pub fn logout(ctx: &AuthContext, cookie_header: Option<&str>) -> SignInAnswer {
    if let Some(token) = cookie_header.and_then(|raw| crate::route_policy::cookie_value(raw, &ctx.cookie.name)) {
        let at = now_ms();
        let trace = format!("logout-{}", random_token());
        if let Ok(resolution) = ctx.auth.resolve_session_cookie(&token, &trace, at) {
            if ctx.auth.revoke_session(&resolution.session.id, at).is_err() {
                return SignInAnswer::status(503);
            }
            // Signed out of every session: the provider tokens kept for
            // them go too, so a stored credential never outlives the
            // person's last session (user credentials C3a).
            let actor = &resolution.session.actor_id;
            if matches!(ctx.auth.has_live_session(actor, at), Ok(false)) {
                if let Err(error) = ctx.caller_tokens.forget(actor) {
                    eprintln!("corvid serve: the kept tokens of a person who signed out could not be removed: {error}");
                }
            }
        }
    }
    SignInAnswer { set_cookies: vec![cleared_cookie(ctx)], ..SignInAnswer::redirect("/") }
}

/// `GET /auth/session` — the current actor, or `authenticated: false`.
pub fn session(ctx: &AuthContext, cookie_header: Option<&str>) -> SignInAnswer {
    let signed_out = || SignInAnswer::json(401, json!({ "authenticated": false }));
    let Some(token) = cookie_header.and_then(|raw| crate::route_policy::cookie_value(raw, &ctx.cookie.name)) else {
        return signed_out();
    };
    let at = now_ms();
    let trace = format!("session-{}", random_token());
    match ctx.auth.resolve_session_cookie(&token, &trace, at) {
        Ok(resolution) => {
            // The person's roles, read fresh, and what they grant: what a
            // page needs to show or hide what this person may do
            // (readiness 156).
            let roles = ctx.auth.actor_roles(&resolution.actor.id).unwrap_or_default();
            let permissions = crate::auth::effective_permissions_for(&roles, &ctx.role_permissions);
            SignInAnswer::json(
                200,
                json!({
                    "authenticated": true,
                    "actor": {
                        "id": resolution.actor.id,
                        "tenant": resolution.actor.tenant_id,
                        "display_name": resolution.actor.display_name,
                        "roles": roles,
                        "permissions": permissions,
                    }
                }),
            )
        }
        Err(_) => signed_out(),
    }
}

/// The provider `redirect_uri`, under the server's public address, or
/// `None` without one. It is never built from the request: its `Host` and
/// `X-Forwarded-Host` are whatever the caller wrote, and a provider would
/// send the person, with their sign-in code, wherever this says. A server
/// whose provider sign-in can run refuses to start without the address
/// (`public_address::refusal`), so `None` is only reached by a context
/// built some other way.
fn callback_redirect_uri(ctx: &AuthContext, provider: &str) -> Option<String> {
    let base = ctx.public_base_url.as_deref()?.trim_end_matches('/');
    Some(format!("{base}/auth/{provider}/callback"))
}

fn no_public_address() -> SignInAnswer {
    SignInAnswer::text(500, "sign-in cannot run: this server was not given its public address (CORVID_PUBLIC_URL)")
}

fn session_cookie(ctx: &AuthContext, token: &str, max_age_secs: u64) -> String {
    build_cookie(ctx, token, max_age_secs)
}

fn cleared_cookie(ctx: &AuthContext) -> String {
    build_cookie(ctx, "", 0)
}

fn build_cookie(ctx: &AuthContext, value: &str, max_age_secs: u64) -> String {
    let mut cookie = format!(
        "{}={}; Path=/; Max-Age={}",
        ctx.cookie.name, value, max_age_secs
    );
    if ctx.cookie.http_only {
        cookie.push_str("; HttpOnly");
    }
    if ctx.cookie.secure {
        cookie.push_str("; Secure");
    }
    cookie.push_str("; SameSite=");
    cookie.push_str(ctx.cookie.same_site);
    cookie
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A completed sign-in sends both cookies. The session cookie was
    /// once replaced by the CSRF cookie on the way out, so a browser
    /// that signed in at a provider was left signed out.
    #[test]
    fn a_completed_sign_in_sends_the_session_cookie_and_the_csrf_cookie() {
        let ctx = ctx_with_cookie(true, true, "Strict");
        let login = LoginSession { session_token: "the-session".into(), csrf_binding: "the-binding".into() };
        let answer = signed_in(&ctx, &login, None);
        assert_eq!(answer.status, 302);
        let cookies: Vec<&str> = answer.set_cookies.iter().map(String::as_str).collect();
        assert_eq!(cookies.len(), 2, "{cookies:?}");
        assert!(cookies[0].starts_with("corvid_session=the-session; ") && cookies[0].contains("HttpOnly"), "{cookies:?}");
        assert!(cookies[1].starts_with("corvid_csrf=") && !cookies[1].contains("HttpOnly"), "{cookies:?}");
    }

    /// A person sent to sign in from `/orders/7?tab=2` comes back to it:
    /// the login keeps the page in a cookie scoped to `/auth`, and the
    /// completed sign-in goes there and clears it. Until 2026-12-17 every
    /// sign-in ended on the configured page, `/`.
    #[test]
    fn a_completed_sign_in_returns_to_the_page_asked_for() {
        let ctx = ctx_with_cookie(true, true, "Strict");
        let login = LoginSession { session_token: "the-session".into(), csrf_binding: "the-binding".into() };
        let started = remembering_return(&ctx, SignInAnswer::redirect("https://provider.example/authorize"), Some("/orders/7?tab=2"));
        assert_eq!(started.location.as_deref(), Some("https://provider.example/authorize"));
        let kept = started.set_cookies.last().expect("the page is kept").clone();
        assert!(kept.starts_with("corvid_return_to=") && kept.contains("Path=/auth;") && kept.contains("HttpOnly") && kept.contains("Secure"), "{kept}");
        // What the browser sends back to the callback.
        let value = kept.split(';').next().unwrap();
        let answer = signed_in(&ctx, &login, Some(&format!("corvid_session=old; {value}")));
        assert_eq!(answer.location.as_deref(), Some("/orders/7?tab=2"));
        let cleared = answer.set_cookies.last().unwrap();
        assert!(cleared.starts_with("corvid_return_to=;") && cleared.contains("Max-Age=0"), "{cleared}");
        // No page kept: the configured page, and nothing to clear.
        let plain = signed_in(&ctx, &login, Some("corvid_session=old"));
        assert_eq!((plain.location.as_deref(), plain.set_cookies.len()), (Some("/"), 2));
    }

    /// A page to return to is only ever a path of this server: anything
    /// else is never kept, and a cookie that names one is not followed.
    #[test]
    fn a_return_never_leads_off_this_server() {
        let ctx = ctx_with_cookie(false, true, "Lax");
        for next in ["https://evil.example/", "//evil.example/x", "/\\evil.example", "evil", "/auth/google/login", "/auth", "/a\nb", ""] {
            assert_eq!(return_path(next), None, "{next:?}");
            let answer = remembering_return(&ctx, SignInAnswer::redirect("/auth/dev"), Some(next));
            assert!(answer.set_cookies.is_empty(), "{next:?} was kept: {:?}", answer.set_cookies);
        }
        assert_eq!(return_path("/"), Some("/"));
        assert_eq!(return_path("/authors/3"), Some("/authors/3"), "a page whose name starts like `/auth` is a page");
        // A cookie set by someone else that names another site: the configured page.
        let login = LoginSession { session_token: "s".into(), csrf_binding: "b".into() };
        let answer = signed_in(&ctx, &login, Some("corvid_return_to=%2F%2Fevil.example"));
        assert_eq!(answer.location.as_deref(), Some("/"));
        // A login that failed keeps nothing.
        assert!(remembering_return(&ctx, SignInAnswer::text(404, "unknown login provider"), Some("/orders/7")).set_cookies.is_empty());
    }

    fn ctx_with_cookie(secure: bool, http_only: bool, same_site: &'static str) -> AuthContext {
        use crate::sign_in::context::CookieSettings;
        use crate::jwt_verify::mock_idp::MockIdp;
        use crate::{FirstLoginPolicy, SessionAuthRuntime, TenantSource};
        use std::collections::HashMap;

        struct NullGw;
        impl crate::sign_in::identity::ProviderGateway for NullGw {
            fn exchange_code(
                &self,
                _c: &OAuthProviderConfig,
                _e: &TokenExchange<'_>,
            ) -> Result<crate::sign_in::identity::TokenResponse, String> {
                Err("x".into())
            }
            fn fetch_userinfo(&self, _u: &str, _a: &str) -> Result<serde_json::Value, String> {
                Err("x".into())
            }
            fn refresh(
                &self,
                _c: &OAuthProviderConfig,
                _r: &str,
            ) -> Result<crate::sign_in::identity::TokenResponse, crate::sign_in::identity::RefreshFailure> {
                Err(crate::sign_in::identity::RefreshFailure::Unavailable("x".into()))
            }
        }
        AuthContext {
            auth: Arc::new(SessionAuthRuntime::open_in_memory().unwrap()),
            providers: HashMap::new(),
            first_login: FirstLoginPolicy::Open,
            tenant: TenantSource::Fixed("public".to_string()),
            tenant_claim_name: None,
            default_role: None,
            role_permissions: std::collections::HashMap::new(),
            csrf_secret: vec![1, 2, 3, 4],
            cookie: CookieSettings {
                name: "corvid_session".to_string(),
                secure,
                http_only,
                same_site,
            },
            session_lifetime_secs: 3600,
            gateway: Arc::new(NullGw),
            jwks_fetcher: Arc::new(MockIdp::new("i", "a").fetcher()),
            public_base_url: None,
            post_login_redirect: "/".to_string(),
            delegation_cap_secs: None,
            kept_providers: Default::default(),
            refreshed_providers: Default::default(),
            caller_tokens: Default::default(),
            dev_sign_in: None,
        }
    }

    #[test]
    fn session_cookie_carries_the_declared_flags() {
        let ctx = ctx_with_cookie(true, true, "Strict");
        let cookie = session_cookie(&ctx, "tok", 3600);
        assert!(cookie.starts_with("corvid_session=tok"));
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("SameSite=Strict"));
        assert!(cookie.contains("Max-Age=3600"));
    }

    #[test]
    fn cleared_cookie_expires_immediately() {
        let ctx = ctx_with_cookie(true, true, "Lax");
        let cookie = cleared_cookie(&ctx);
        assert!(cookie.contains("Max-Age=0"));
        assert!(cookie.contains("SameSite=Lax"));
    }

    #[test]
    fn insecure_posture_omits_secure_flag() {
        let ctx = ctx_with_cookie(false, false, "None");
        let cookie = session_cookie(&ctx, "tok", 60);
        assert!(!cookie.contains("Secure"));
        assert!(!cookie.contains("HttpOnly"));
    }

    #[test]
    fn cookie_value_parses_from_a_multi_cookie_header() {
        let header = "other=1; corvid_session=the-token; last=2";
        assert_eq!(crate::route_policy::cookie_value(header, "corvid_session").as_deref(), Some("the-token"));
        assert_eq!(crate::route_policy::cookie_value(header, "absent"), None);
    }
}

/// The strict callback order, driven end-to-end against a mock IdP and a
/// mock provider gateway — no live network, deterministic.
#[cfg(test)]
mod callback_tests {
    use super::*;
    use std::sync::Arc;
    use crate::sign_in::context::CookieSettings;
    use crate::sign_in::identity::{ProviderGateway, TokenExchange, TokenResponse};
    use crate::sign_in::provider::IdentityVerification;
    use crate::jwt_verify::mock_idp::MockIdp;
    use crate::{
        FirstLoginPolicy, InvitationCreate, SessionAuthRuntime, TenantSource,
    };
    use std::collections::HashMap;

    const ISSUER: &str = "https://issuer.test";
    const AUDIENCE: &str = "corvid-test";

    struct StubGateway {
        token: TokenResponse,
        userinfo: serde_json::Value,
    }
    impl ProviderGateway for StubGateway {
        fn exchange_code(
            &self,
            _c: &OAuthProviderConfig,
            _e: &TokenExchange<'_>,
        ) -> Result<TokenResponse, String> {
            Ok(self.token.clone())
        }
        fn fetch_userinfo(&self, _u: &str, _a: &str) -> Result<serde_json::Value, String> {
            Ok(self.userinfo.clone())
        }

        fn refresh(&self, _c: &OAuthProviderConfig, _r: &str) -> Result<TokenResponse, crate::sign_in::identity::RefreshFailure> {
            Err(crate::sign_in::identity::RefreshFailure::Unavailable("unused".to_string()))
        }
    }

    fn oidc_config() -> OAuthProviderConfig {
        OAuthProviderConfig {
            provider_name: "google".to_string(),
            authorize_url: "https://issuer.test/authorize".to_string(),
            token_url: "https://issuer.test/token".to_string(),
            scopes: "openid email".to_string(),
            verification: IdentityVerification::Oidc {
                issuer: ISSUER.to_string(),
                jwks_url: "https://issuer.test/jwks".to_string(),
                algorithm: "EdDSA".to_string(),
            },
            client_id: AUDIENCE.to_string(),
            client_secret: "secret".to_string(),
        }
    }

    fn userinfo_config() -> OAuthProviderConfig {
        OAuthProviderConfig {
            provider_name: "github".to_string(),
            authorize_url: "https://github.com/login/oauth/authorize".to_string(),
            token_url: "https://github.com/login/oauth/access_token".to_string(),
            scopes: "read:user".to_string(),
            verification: IdentityVerification::Userinfo {
                source_marker: "github".to_string(),
                userinfo_url: "https://api.github.com/user".to_string(),
            },
            client_id: "id".to_string(),
            client_secret: "secret".to_string(),
        }
    }

    fn ctx(
        auth: Arc<SessionAuthRuntime>,
        gateway: Arc<dyn ProviderGateway + Send + Sync>,
        jwks: Arc<dyn crate::jwt_verify::JwksFetcher>,
        first_login: FirstLoginPolicy,
        tenant: TenantSource,
    ) -> AuthContext {
        AuthContext {
            auth,
            providers: HashMap::new(),
            first_login,
            tenant,
            tenant_claim_name: None,
            default_role: None,
            role_permissions: std::collections::HashMap::new(),
            csrf_secret: vec![1, 2, 3, 4],
            cookie: CookieSettings::default(),
            session_lifetime_secs: 3600,
            gateway,
            jwks_fetcher: jwks,
            public_base_url: None,
            post_login_redirect: "/".to_string(),
            delegation_cap_secs: None,
            kept_providers: Default::default(),
            refreshed_providers: Default::default(),
            caller_tokens: Default::default(),
            dev_sign_in: None,
        }
    }

    /// Seed a pending Login OAuth state and return its raw `state` value.
    fn seed_login_state(auth: &SessionAuthRuntime, id: &str, nonce: &str) -> String {
        let state = format!("state-{id}");
        auth.create_oauth_state(OAuthStateCreate {
            id: format!("os-{id}"),
            provider: "google".to_string(),
            tenant_id: LOGIN_STATE_TENANT.to_string(),
            actor_id: None,
            purpose: OAuthStatePurpose::Login,
            raw_state: state.clone(),
            pkce_verifier_ref: "verifier".to_string(),
            nonce_fingerprint: nonce_fingerprint(nonce),
            expires_ms: now_ms().saturating_add(600_000),
            replay_key: state.clone(),
        })
        .unwrap();
        state
    }

    fn id_token(idp: &MockIdp, sub: &str, nonce: &str, email: &str) -> String {
        idp.mint_with(|p| {
            p["iss"] = ISSUER.into();
            p["aud"] = AUDIENCE.into();
            p["sub"] = sub.into();
            p["email"] = email.into();
            p["nonce"] = nonce.into();
            p.as_object_mut().unwrap().remove("tenant");
        })
    }

    #[test]
    fn open_login_provisions_an_actor_then_recognises_it() {
        let idp = MockIdp::new(ISSUER, AUDIENCE);
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let nonce = "login-nonce";
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "at".to_string(),
                id_token: Some(id_token(&idp, "sub-1", nonce, "ada@example.com")),
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::Value::Null,
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Open,
            TenantSource::Fixed("public".to_string()),
        );
        let config = oidc_config();

        // First login → a session for a freshly provisioned actor.
        let state1 = seed_login_state(&auth, "1", nonce);
        let token1 = run_callback(
            &context, &config, "google", "code", &state1, "https://app/cb", "trace-1",
        )
        .expect("first callback succeeds").session_token;
        let session1 = auth
            .resolve_session_cookie(&token1, "check-1", now_ms())
            .expect("session resolves");
        assert_eq!(session1.actor.tenant_id, "public");
        assert_eq!(session1.actor.auth_method, "oauth");
        let actor_id = session1.actor.id.clone();

        // Second login with the same subject → the SAME actor, recognised.
        let state2 = seed_login_state(&auth, "2", nonce);
        let token2 = run_callback(
            &context, &config, "google", "code", &state2, "https://app/cb", "trace-2",
        )
        .expect("second callback succeeds").session_token;
        let session2 = auth
            .resolve_session_cookie(&token2, "check-2", now_ms())
            .unwrap();
        assert_eq!(session2.actor.id, actor_id, "same subject → same actor");
    }

    #[test]
    fn a_reused_state_is_refused() {
        let idp = MockIdp::new(ISSUER, AUDIENCE);
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let nonce = "n";
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "at".to_string(),
                id_token: Some(id_token(&idp, "sub-1", nonce, "ada@example.com")),
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::Value::Null,
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Open,
            TenantSource::Fixed("public".to_string()),
        );
        let config = oidc_config();
        let state = seed_login_state(&auth, "1", nonce);
        run_callback(&context, &config, "google", "c", &state, "cb", "t1").unwrap();
        // Second use of the same state → single-use violation.
        let err = run_callback(&context, &config, "google", "c", &state, "cb", "t2").unwrap_err();
        assert!(err.contains("already used") || err.contains("not found"), "got: {err}");
    }

    #[test]
    fn a_nonce_mismatch_is_refused() {
        let idp = MockIdp::new(ISSUER, AUDIENCE);
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        // The token carries a DIFFERENT nonce than the login state.
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "at".to_string(),
                id_token: Some(id_token(&idp, "sub-1", "attacker-nonce", "e@x.com")),
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::Value::Null,
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Open,
            TenantSource::Fixed("public".to_string()),
        );
        let config = oidc_config();
        let state = seed_login_state(&auth, "1", "the-real-nonce");
        let err = run_callback(&context, &config, "google", "c", &state, "cb", "t").unwrap_err();
        assert!(err.contains("nonce"), "got: {err}");
    }

    #[test]
    fn a_tampered_token_is_refused() {
        let idp = MockIdp::new(ISSUER, AUDIENCE);
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "at".to_string(),
                id_token: Some(idp.mint_tampered_signature()),
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::Value::Null,
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Open,
            TenantSource::Fixed("public".to_string()),
        );
        let config = oidc_config();
        let state = seed_login_state(&auth, "1", "n");
        let err = run_callback(&context, &config, "google", "c", &state, "cb", "t").unwrap_err();
        assert!(err.contains("verification failed"), "got: {err}");
    }

    #[test]
    fn invited_login_refuses_without_an_invitation_and_admits_with_one() {
        let idp = MockIdp::new(ISSUER, AUDIENCE);
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let nonce = "n";
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "at".to_string(),
                id_token: Some(id_token(&idp, "sub-1", nonce, "ada@example.com")),
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::Value::Null,
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Invited,
            TenantSource::FromInvitation,
        );
        let config = oidc_config();

        // No invitation → refused.
        let state1 = seed_login_state(&auth, "1", nonce);
        let err = run_callback(&context, &config, "google", "c", &state1, "cb", "t1").unwrap_err();
        assert!(err.contains("no open invitation"), "got: {err}");

        // Create the invitation → the next login is admitted into its tenant.
        auth.create_invitation(InvitationCreate {
            id: "inv-1".to_string(),
            email: "ada@example.com".to_string(),
            tenant_id: "acme".to_string(),
            role: "member".to_string(),
            expires_ms: Some(now_ms() + 600_000),
        })
        .unwrap();
        let state2 = seed_login_state(&auth, "2", nonce);
        let token = run_callback(&context, &config, "google", "c", &state2, "cb", "t2")
            .expect("invited login with an invitation succeeds").session_token;
        let session = auth
            .resolve_session_cookie(&token, "check", now_ms())
            .unwrap();
        assert_eq!(session.actor.tenant_id, "acme");
    }

    #[test]
    fn userinfo_login_provisions_from_the_provider_user_id() {
        let idp = MockIdp::new("unused", "unused");
        let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
        let gateway = Arc::new(StubGateway {
            token: TokenResponse {
                access_token: "gho_token".to_string(),
                id_token: None,
                expires_in: None,
                refresh_token: None,
            },
            userinfo: serde_json::json!({ "id": 4210, "login": "ada", "email": "ada@x.com" }),
        });
        let context = ctx(
            auth.clone(),
            gateway,
            Arc::new(idp.fetcher()),
            FirstLoginPolicy::Open,
            TenantSource::Fixed("public".to_string()),
        );
        let config = userinfo_config();
        // A userinfo login needs no nonce; seed any state.
        let state = seed_login_state(&auth, "1", "n");
        let token = run_callback(&context, &config, "github", "c", &state, "cb", "t")
            .expect("userinfo login succeeds").session_token;
        let session = auth
            .resolve_session_cookie(&token, "check", now_ms())
            .unwrap();
        assert_eq!(session.actor.tenant_id, "public");
        assert_eq!(session.actor.display_name, "ada");
    }

    /// User credentials C2: sign-in keeps the access token only for a
    /// provider declared with `keep_token:`, for that person, until the
    /// provider's stated expiry. C3b: the refresh token is kept only for a
    /// provider declared `refreshed`, which renews the token once expired.
    #[test]
    fn a_kept_providers_token_is_kept_for_the_person_and_no_other() {
        use crate::caller_tokens::{Renewed, Renewer};
        let reads = tokio::runtime::Runtime::new().unwrap();
        // What a read returns now, and once the token has expired, with a
        // renewer that answers with the refresh token it was given.
        let sign_in = |kept: bool, refreshed: bool| {
            let idp = MockIdp::new("unused", "unused");
            let auth = Arc::new(SessionAuthRuntime::open_in_memory().unwrap());
            let gateway = Arc::new(StubGateway {
                token: TokenResponse {
                    access_token: "gho_kept".to_string(),
                    id_token: None,
                    expires_in: Some(3600),
                    refresh_token: Some("ghr_kept".to_string()),
                },
                userinfo: serde_json::json!({ "id": 4210, "login": "ada", "email": "ada@x.com" }),
            });
            let mut context =
                ctx(auth.clone(), gateway, Arc::new(idp.fetcher()), FirstLoginPolicy::Open, TenantSource::Fixed("public".to_string()));
            if kept {
                context.kept_providers.insert("github".to_string());
            }
            if refreshed {
                context.refreshed_providers.insert("github".to_string());
            }
            let renewer: Renewer = Arc::new(|_, refresh: corvid_crypto::Secret| {
                let token = format!("renewed with {}", refresh.expose_text().unwrap_or_default());
                Box::pin(async move { Ok(Renewed { token: corvid_crypto::Secret::from_text(token), expires_ms: None, refresh: None }) })
            });
            context.caller_tokens.set_renewer(renewer);
            let state = seed_login_state(&auth, "1", "n");
            let token = run_callback(&context, &userinfo_config(), "github", "c", &state, "cb", "t").expect("login").session_token;
            let actor = auth.resolve_session_cookie(&token, "check", now_ms()).unwrap().actor.id;
            let read = |at: u64| reads.block_on(context.caller_tokens.get(&actor, "github", at)).and_then(|s| s.expose_text().map(str::to_string));
            (read(now_ms()), read(now_ms() + 3_600_000))
        };
        assert_eq!(sign_in(true, false), (Some("gho_kept".to_string()), None), "kept until it expires, then gone");
        assert_eq!(sign_in(false, false), (None, None), "without `keep_token:` sign-in keeps nothing");
        assert_eq!(
            sign_in(true, true),
            (Some("gho_kept".to_string()), Some("renewed with ghr_kept".to_string())),
            "a `refreshed` provider keeps the refresh token and renews with it"
        );
    }
}
