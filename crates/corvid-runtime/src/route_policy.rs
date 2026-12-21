//! A route's `requires` policy applied to a request's credentials: the one
//! copy every Corvid server decides by
//! (`docs/proposals/native-callers.md`).
//!
//! `corvid serve` calls it for each route and action, and a built server's
//! route runner will call it too, so the two servers cannot decide
//! differently. It takes the request's credentials as plain text and
//! answers with the verified caller or a refusal; turning either into an
//! HTTP answer is the server's part.
//!
//! The caller is always derived from a verified session or grant, never
//! from anything else the request supplies. Roles are read fresh on every
//! request, so a revoked role denies at once. Every decision is audited.

use std::collections::HashMap;

use corvid_ir::IrRoutePolicy;

use crate::{
    effective_permissions_for, verify_csrf_double_submit, AuthActor, CsrfRequestMethod, DelegationRecord, SessionAuthRuntime,
};

/// The session cookie a signed-in browser sends.
pub const SESSION_COOKIE: &str = "corvid_session";
/// The double-submit CSRF cookie.
pub const CSRF_COOKIE: &str = "corvid_csrf";
/// The header a state-changing request repeats the CSRF token in.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// The session and identity store a server keeps in its data directory.
pub fn auth_store_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("auth.sqlite")
}

/// The store a server started with `--dev-sign-in` keeps in its data
/// directory in place of [`auth_store_in`]: the users made on the
/// development sign-in page and their sessions. A file of its own, so a
/// server started without the flag, which opens only `auth.sqlite`, never
/// reads a user who was signed in as any role by typing a name.
pub fn dev_sign_in_store_in(data_dir: &std::path::Path) -> std::path::PathBuf {
    data_dir.join("dev-sign-in.sqlite")
}

/// The store a server's sign-ins and sessions are in: the development
/// one ([`dev_sign_in_store_in`]) for a server started with
/// `--dev-sign-in`, else the durable one ([`auth_store_in`]). Signing in
/// and checking a session read the same file through this.
pub fn sessions_store_in(data_dir: &std::path::Path, dev_sign_in: bool) -> std::path::PathBuf {
    if dev_sign_in {
        dev_sign_in_store_in(data_dir)
    } else {
        auth_store_in(data_dir)
    }
}

/// The value of cookie `name` in a request's `Cookie` header, when set and
/// not empty.
pub fn cookie_value(cookie_header: &str, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    cookie_header
        .split(';')
        .map(str::trim)
        .find_map(|pair| pair.strip_prefix(&prefix).map(str::to_string))
        .filter(|value| !value.is_empty())
}

/// A request the policy refuses: the HTTP status and the short public
/// message its `{"error": ...}` body carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyRefusal {
    pub status: u16,
    pub message: &'static str,
}

impl PolicyRefusal {
    pub const UNAUTHENTICATED: Self = Self { status: 401, message: "authentication required" };
    /// A signed-in request that changes something came without the
    /// session's CSRF token, or with another session's. A person's browser
    /// is told to reload the page (`browser_answers`).
    pub const CSRF_FAILED: Self = Self { status: 403, message: "csrf validation failed" };
    const AUTHORIZATION_FAILED: Self = Self { status: 403, message: "authorization failed" };
    pub const INSUFFICIENT_AUTHORITY: Self = Self { status: 403, message: "insufficient authority" };
    const GRANT_REFUSED: Self = Self { status: 401, message: "the grant is unknown, expired or revoked" };

    /// What the caller can do about the refusal, for the `detail` beside
    /// the message, when there is something to do that the message does
    /// not say. It tells a caller nothing it could not read in the docs,
    /// and nothing about the session or the token.
    pub fn detail(&self) -> Option<&'static str> {
        (*self == Self::CSRF_FAILED).then_some(CSRF_HOW_TO_SEND)
    }

    /// The body every Corvid server answers the refusal with: the message
    /// as `error`, and `detail` when there is one. `corvid serve` and a
    /// built server's route runner both send this, so they cannot differ.
    pub fn public_json(&self) -> serde_json::Value {
        match self.detail() {
            Some(detail) => serde_json::json!({ "error": self.message, "detail": detail }),
            None => serde_json::json!({ "error": self.message }),
        }
    }
}

/// How a request that changes something carries the session's CSRF token.
/// One sentence, said wherever the token is refused.
pub const CSRF_HOW_TO_SEND: &str = "a signed-in request that changes something must carry the session's CSRF token: send the value of the `corvid_csrf` cookie in the `X-CSRF-Token` header, or in a form's `corvid_csrf` field, which a form made by `form_for` or `button_for` fills in when the page's script runs";

/// The verified caller a handler receives: the person, the roles they hold
/// now, and the permissions those roles give.
#[derive(Debug, Clone)]
pub struct AuthorizedCaller {
    pub actor: AuthActor,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

/// What a session caller presents: the session cookie, and the CSRF cookie
/// and header a state-changing request must carry.
#[derive(Debug, Clone, Copy, Default)]
pub struct SessionCredentials<'a> {
    pub session: Option<&'a str>,
    pub csrf_cookie: Option<&'a str>,
    pub csrf_header: Option<&'a str>,
}

/// A compact, redacted summary of what a route requires, for the audit
/// event: `authenticated, role:admin, permission:refund:write`.
pub fn requirement_summary(policy: &IrRoutePolicy) -> String {
    let mut parts = Vec::new();
    if policy.authenticated {
        parts.push("authenticated".to_string());
    }
    for role in &policy.roles {
        parts.push(format!("role:{role}"));
    }
    for permission in &policy.permissions {
        parts.push(format!("permission:{permission}"));
    }
    parts.join(", ")
}

/// What a caller with `roles` and `permissions` lacks of an action's
/// `requires`, as a phrase (``role `admin` ``, ``permission `refund` ``), or
/// `None` when they hold it all. The check every call of an action that
/// takes a `Caller` makes, on the interpreter and in native code (shared
/// actions).
pub fn missing_authority(policy: &IrRoutePolicy, roles: &[String], permissions: &[String]) -> Option<String> {
    policy
        .roles
        .iter()
        .find(|role| !roles.contains(role))
        .map(|role| format!("role `{role}`"))
        .or_else(|| policy.permissions.iter().find(|permission| !permissions.contains(permission)).map(|permission| format!("permission `{permission}`")))
}

/// Why a call of `action` stopped: its caller lacks `missing`, the phrase
/// [`missing_authority`] gives. The interpreter and native code say it
/// alike.
pub fn lacks_authority(action: &str, caller: &str, missing: &str) -> String {
    format!("action `{action}` requires {missing}, which caller `{caller}` does not hold")
}

/// A caller as plain facts: who they are, the roles they hold, and their
/// permissions. Given to [`decide_access`], `permissions` are those held
/// directly; answered by it, they are every permission the caller has,
/// with what the roles grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallerFacts {
    pub id: String,
    pub tenant: String,
    pub display_name: String,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

/// Why [`decide_access`] refused a caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessRefusal {
    /// Nobody is signed in, and the call needs a signed-in person.
    SignedOut,
    /// The person lacks `missing`, as [`missing_authority`] says it.
    Lacks { missing: String },
}

impl AccessRefusal {
    /// The refusal a server answers with.
    pub fn policy_refusal(&self) -> PolicyRefusal {
        match self {
            Self::SignedOut => PolicyRefusal::UNAUTHENTICATED,
            Self::Lacks { .. } => PolicyRefusal::INSUFFICIENT_AUTHORITY,
        }
    }
}

/// Whether a caller may make a call that requires `policy`: the decision
/// on an identity already established, which a server makes for each
/// verified person and a test makes for its `caller:` line, so the two
/// cannot decide differently.
///
/// With nobody signed in the call is refused when `policy` requires a
/// signed-in person or the call `needs_person` (an action that takes a
/// `Caller`), and admitted with no caller otherwise. A person's
/// permissions are those held directly with those their roles grant
/// through `role_permissions`; they are refused the first role or
/// permission they lack, and admitted with all they hold, sorted.
pub fn decide_access(
    policy: &IrRoutePolicy,
    identity: Option<&CallerFacts>,
    role_permissions: &HashMap<String, Vec<String>>,
    needs_person: bool,
) -> Result<Option<CallerFacts>, AccessRefusal> {
    let Some(person) = identity else {
        let requires_person = needs_person || policy.authenticated || !policy.roles.is_empty() || !policy.permissions.is_empty();
        return if requires_person { Err(AccessRefusal::SignedOut) } else { Ok(None) };
    };
    let mut permissions: std::collections::BTreeSet<String> = person.permissions.iter().cloned().collect();
    permissions.extend(effective_permissions_for(&person.roles, role_permissions));
    let permissions: Vec<String> = permissions.into_iter().collect();
    if let Some(missing) = missing_authority(policy, &person.roles, &permissions) {
        return Err(AccessRefusal::Lacks { missing });
    }
    Ok(Some(CallerFacts { permissions, ..person.clone() }))
}

/// Who a session belongs to, for a request by `method`: steps 1 and 2 of
/// every check that begins with a signed-in person.
/// 1. the session cookie resolves, which checks expiry, revocation and the
///    person's tenant;
/// 2. a state-changing `method` carries a matching CSRF double-submit
///    token.
///
/// A route's `requires` and an approval's reviewer check both begin here,
/// so a rule added to these steps reaches both. A refusal is audited under
/// `route_path` and `summary`, which say what was being asked for.
#[allow(clippy::too_many_arguments)]
pub fn verify_session(
    auth: &SessionAuthRuntime,
    csrf_secret: &[u8],
    method: &str,
    route_path: &str,
    summary: &str,
    credentials: SessionCredentials<'_>,
    trace: &str,
    at: u64,
) -> Result<AuthActor, PolicyRefusal> {
    let deny_401 = || {
        auth.record_authorization_decision_or_say_why(route_path, None, None, summary, false, trace);
        PolicyRefusal::UNAUTHENTICATED
    };
    let Some(token) = credentials.session else { return Err(deny_401()) };
    let actor = match auth.resolve_session_cookie(token, trace, at) {
        Ok(resolution) => resolution.actor,
        Err(_) => return Err(deny_401()),
    };
    if CsrfRequestMethod::classify(method) == CsrfRequestMethod::StateChanging
        && verify_csrf_double_submit(CsrfRequestMethod::StateChanging, credentials.csrf_header, credentials.csrf_cookie, csrf_secret).is_err()
    {
        auth.record_authorization_decision_or_say_why(route_path, Some(&actor.id), Some(&actor.tenant_id), summary, false, trace);
        return Err(PolicyRefusal::CSRF_FAILED);
    }
    Ok(actor)
}

/// A session caller, checked against `policy`: steps 1 and 2 as
/// [`verify_session`], then 3 and 4 as [`authorize_actor`].
#[allow(clippy::too_many_arguments)]
pub fn enforce_session(
    auth: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    csrf_secret: &[u8],
    policy: &IrRoutePolicy,
    method: &str,
    route_path: &str,
    credentials: SessionCredentials<'_>,
    trace: &str,
    at: u64,
) -> Result<AuthorizedCaller, PolicyRefusal> {
    let summary = requirement_summary(policy);
    let actor = verify_session(auth, csrf_secret, method, route_path, &summary, credentials, trace, at)?;
    authorize_actor(auth, role_permissions, actor, policy, route_path, &summary, trace)
}

/// Who is signed in, on a route that lets anyone in (`requires anyone`,
/// docs/proposals/a-public-page-knows-who-is-signed-in.md): `None` when the
/// request carries no session, or one that no longer resolves; otherwise
/// the person, with their roles and permissions. A request that changes
/// something and carries a session must carry the CSRF token, as for a
/// route that requires a signed-in person, or it is refused: a page on
/// another site must not act as the person through an open route.
#[allow(clippy::too_many_arguments)]
pub fn optional_session(
    auth: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    csrf_secret: &[u8],
    policy: &IrRoutePolicy,
    method: &str,
    route_path: &str,
    credentials: SessionCredentials<'_>,
    trace: &str,
    at: u64,
) -> Result<Option<AuthorizedCaller>, PolicyRefusal> {
    let Some(token) = credentials.session else { return Ok(None) };
    let Ok(resolution) = auth.resolve_session_cookie(token, trace, at) else { return Ok(None) };
    let actor = resolution.actor;
    let summary = requirement_summary(policy);
    if CsrfRequestMethod::classify(method) == CsrfRequestMethod::StateChanging
        && verify_csrf_double_submit(CsrfRequestMethod::StateChanging, credentials.csrf_header, credentials.csrf_cookie, csrf_secret).is_err()
    {
        auth.record_authorization_decision_or_say_why(route_path, Some(&actor.id), Some(&actor.tenant_id), &summary, false, trace);
        return Err(PolicyRefusal::CSRF_FAILED);
    }
    authorize_actor(auth, role_permissions, actor, policy, route_path, &summary, trace).map(Some)
}

/// A caller presenting a delegation grant (`Authorization: Bearer`, B11):
/// the grant must be live and its person must still exist in its tenant;
/// then the person's own authority is checked as a session caller's is. A
/// bearer token is not an ambient credential, so no CSRF check applies.
pub fn enforce_grant(
    auth: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    policy: &IrRoutePolicy,
    route_path: &str,
    token: &str,
    trace: impl FnOnce() -> String,
    at: u64,
) -> Result<(AuthorizedCaller, DelegationRecord), PolicyRefusal> {
    let grant = match auth.resolve_delegation(token, at) {
        Ok(Some(grant)) if grant.is_live(at) => grant,
        _ => return Err(PolicyRefusal::GRANT_REFUSED),
    };
    let actor = match auth.get_actor(&grant.actor_id) {
        Ok(Some(actor)) if actor.tenant_id == grant.tenant_id => actor,
        _ => return Err(PolicyRefusal::GRANT_REFUSED),
    };
    let summary = requirement_summary(policy);
    let caller = authorize_actor(auth, role_permissions, actor, policy, route_path, &summary, &trace())?;
    Ok((caller, grant))
}

/// Steps 3 and 4 for a caller already verified by a session or a grant:
/// the person's roles are read fresh and checked against `policy`, the
/// decision is audited, and the caller is answered with their permissions.
pub fn authorize_actor(
    auth: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    actor: AuthActor,
    policy: &IrRoutePolicy,
    route_path: &str,
    summary: &str,
    trace: &str,
) -> Result<AuthorizedCaller, PolicyRefusal> {
    let roles = auth.actor_roles(&actor.id).map_err(|_| PolicyRefusal::AUTHORIZATION_FAILED)?;
    // A stored person holds no permission directly: theirs are what
    // their roles grant.
    let facts = CallerFacts {
        id: actor.id.clone(),
        tenant: actor.tenant_id.clone(),
        display_name: actor.display_name.clone(),
        roles,
        permissions: Vec::new(),
    };
    let decided = decide_access(policy, Some(&facts), role_permissions, true);
    auth.record_authorization_decision_or_say_why(route_path, Some(&actor.id), Some(&actor.tenant_id), summary, decided.is_ok(), trace);
    match decided {
        Ok(Some(caller)) => Ok(AuthorizedCaller { actor, roles: caller.roles, permissions: caller.permissions }),
        Ok(None) | Err(_) => Err(PolicyRefusal::INSUFFICIENT_AUTHORITY),
    }
}

/// Why a stored person may not make a call again.
#[derive(Debug)]
pub enum StoredActorRefusal {
    /// They no longer exist, or no longer in the tenant the call was made in.
    Gone,
    /// They exist, without the authority the call requires now.
    Refused(PolicyRefusal),
}

/// The person `actor_id` who made a call earlier, with their authority over
/// `policy` read afresh: they must still exist in `tenant_id`, and their
/// roles and permissions must still satisfy it, by the same step a session
/// takes. A durable run and an approved request each ask this before they
/// run for them, under every server.
pub fn authorize_stored_actor(
    auth: &SessionAuthRuntime,
    role_permissions: &HashMap<String, Vec<String>>,
    actor_id: &str,
    tenant_id: &str,
    policy: &IrRoutePolicy,
    route_path: &str,
    trace: &str,
) -> Result<AuthorizedCaller, StoredActorRefusal> {
    let actor = match auth.get_actor(actor_id) {
        Ok(Some(actor)) if actor.tenant_id == tenant_id => actor,
        _ => return Err(StoredActorRefusal::Gone),
    };
    let summary = requirement_summary(policy);
    authorize_actor(auth, role_permissions, actor, policy, route_path, &summary, trace).map_err(StoredActorRefusal::Refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_caller_lacks_the_first_role_or_permission_it_does_not_hold() {
        let requires = IrRoutePolicy { authenticated: true, roles: vec!["editor".into()], permissions: vec!["board.edit".into()] };
        let held = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
        assert_eq!(missing_authority(&requires, &held(&["editor"]), &held(&["board.edit"])), None);
        assert_eq!(missing_authority(&requires, &held(&[]), &held(&["board.edit"])).as_deref(), Some("role `editor`"));
        assert_eq!(missing_authority(&requires, &held(&["editor"]), &held(&[])).as_deref(), Some("permission `board.edit`"));
        assert_eq!(lacks_authority("promote", "bob", "role `editor`"), "action `promote` requires role `editor`, which caller `bob` does not hold");
    }

    #[test]
    fn one_decision_reads_a_persons_roles_and_their_own_permissions() {
        let held = |items: &[&str]| items.iter().map(|item| item.to_string()).collect::<Vec<_>>();
        let edit = IrRoutePolicy { authenticated: true, roles: Vec::new(), permissions: held(&["board.edit"]) };
        let open = IrRoutePolicy { authenticated: false, roles: Vec::new(), permissions: Vec::new() };
        let roles: HashMap<String, Vec<String>> = [("editor".to_string(), held(&["board.edit", "board.view"]))].into_iter().collect();
        let person = |roles: &[&str], permissions: &[&str]| CallerFacts {
            id: "lee".into(),
            tenant: String::new(),
            display_name: "Lee".into(),
            roles: held(roles),
            permissions: held(permissions),
        };

        // Nobody signed in: refused where a person is needed, else admitted with no caller.
        assert_eq!(decide_access(&edit, None, &roles, false), Err(AccessRefusal::SignedOut));
        assert_eq!(decide_access(&open, None, &roles, true), Err(AccessRefusal::SignedOut));
        assert_eq!(decide_access(&open, None, &roles, false), Ok(None));

        // A permission held directly, or granted by a role, admits; neither refuses by name.
        let direct = decide_access(&edit, Some(&person(&[], &["board.edit"])), &roles, true).unwrap().unwrap();
        assert_eq!(direct.permissions, held(&["board.edit"]));
        let by_role = decide_access(&edit, Some(&person(&["editor"], &["notes.read"])), &roles, true).unwrap().unwrap();
        assert_eq!(by_role.permissions, held(&["board.edit", "board.view", "notes.read"]), "every permission held, sorted");
        assert_eq!(
            decide_access(&edit, Some(&person(&[], &["board.view"])), &roles, true),
            Err(AccessRefusal::Lacks { missing: "permission `board.edit`".into() })
        );
        assert_eq!(AccessRefusal::SignedOut.policy_refusal(), PolicyRefusal::UNAUTHENTICATED);
        assert_eq!(AccessRefusal::Lacks { missing: String::new() }.policy_refusal(), PolicyRefusal::INSUFFICIENT_AUTHORITY);
    }

    #[test]
    fn a_cookie_is_read_by_its_exact_name() {
        let header = "theme=dark; corvid_session=abc; corvid_csrf=; xcorvid_session=no";
        assert_eq!(cookie_value(header, SESSION_COOKIE).as_deref(), Some("abc"));
        assert_eq!(cookie_value(header, CSRF_COOKIE), None, "an empty cookie is no cookie");
        assert_eq!(cookie_value(header, "missing"), None);
    }
}
