//! Who is calling, and whether the route's policy lets them.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use corvid_ast::HttpMethod;
use corvid_driver::Value;
use corvid_resolve::DefId;

use super::own_origin;
use super::plain_answers::auth_error;
use super::{epoch_ms, ServeState};

/// Read request text (a path segment or one query value) as a value of
/// its declared type, through the public JSON decoder, so a `Decimal`,
/// time or plain variant reads exactly as in a JSON body. A type that
/// cannot be request text is refused here as the checker refuses it,
/// never passed on as text where another type was declared.
/// The unauthenticated `actor` placeholder bound in a route body when
/// the route carries a policy (slice 52a). Real session-derived actors
/// land in slices 52e/52f; until then the fields are empty so a body
/// that reads `actor.id` runs, and authorization is not yet enforced.
pub(super) fn stub_actor_value() -> Value {
    let empty_list = Value::List(corvid_driver::ListValue::new(std::iter::empty::<Value>()));
    Value::Struct(corvid_driver::StructValue::new(
        DefId(0),
        "actor",
        vec![
            ("id".to_string(), Value::String("".into())),
            ("tenant".to_string(), Value::String("".into())),
            ("display_name".to_string(), Value::String("".into())),
            ("roles".to_string(), empty_list.clone()),
            ("permissions".to_string(), empty_list),
        ],
    ))
}

/// Enforce a route's `requires` authorization policy before the handler
/// runs (slice 52f). Returns the authenticated typed `actor` value on
/// success, or a short-circuit `Response` (`401` unauthenticated, `403`
/// unauthorized / CSRF failure). The actor is ALWAYS derived from the
/// verified session — never from anything the request supplies.
#[derive(Clone)]
pub(super) struct EnforcedRouteActor {
    pub(super) actor: corvid_runtime::AuthActor,
    pub(super) value: Value,
}

pub(super) fn enforce_route_policy(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    method: HttpMethod,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<EnforcedRouteActor, Response> {
    authorized_caller(state, policy, method, route_path, headers).map(enforced_actor)
}

/// The session caller `policy` admits, with the roles and permissions
/// they hold, or the refusal. [`enforce_route_policy`] is this with the
/// caller as the typed `actor` value a handler is bound to.
pub(super) fn authorized_caller(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    method: HttpMethod,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<corvid_runtime::route_policy::AuthorizedCaller, Response> {
    let Some(ctx) = &state.auth_context else {
        // A policy route cannot compile without an identity block, so this
        // is unreachable in practice; refuse rather than run unguarded.
        return Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    let trace = format!("route-authz-{}", crate::serve_auth::pkce::random_token());
    let session = cookie_value(headers, &ctx.cookie.name);
    let csrf_cookie = cookie_value(headers, corvid_runtime::route_policy::CSRF_COOKIE);
    let credentials = corvid_runtime::route_policy::SessionCredentials {
        session: session.as_deref(),
        csrf_cookie: csrf_cookie.as_deref(),
        csrf_header: headers.get(corvid_runtime::route_policy::CSRF_HEADER).and_then(|value| value.to_str().ok()),
    };
    corvid_runtime::route_policy::enforce_session(&ctx.auth, &ctx.role_permissions, &ctx.csrf_secret, policy, method.as_str(), route_path, credentials, &trace, epoch_ms())
        .map_err(refused_by_policy)
}

/// Who is signed in, on a route that lets anyone in: `None` when nobody
/// is, or the program signs nobody in; a changing request with a session
/// and no CSRF token is refused (`route_policy::optional_session`).
pub(super) fn optional_route_actor(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    method: HttpMethod,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Result<Option<EnforcedRouteActor>, Response> {
    let Some(ctx) = &state.auth_context else { return Ok(None) };
    let trace = format!("route-authz-{}", crate::serve_auth::pkce::random_token());
    let session = cookie_value(headers, &ctx.cookie.name);
    let csrf_cookie = cookie_value(headers, corvid_runtime::route_policy::CSRF_COOKIE);
    let credentials = corvid_runtime::route_policy::SessionCredentials {
        session: session.as_deref(),
        csrf_cookie: csrf_cookie.as_deref(),
        csrf_header: headers.get(corvid_runtime::route_policy::CSRF_HEADER).and_then(|value| value.to_str().ok()),
    };
    corvid_runtime::route_policy::optional_session(&ctx.auth, &ctx.role_permissions, &ctx.csrf_secret, policy, method.as_str(), route_path, credentials, &trace, epoch_ms())
        .map(|caller| caller.map(enforced_actor))
        .map_err(refused_by_policy)
}

/// The caller the policy verified, with the typed `actor` value its handler
/// is bound to.
fn enforced_actor(caller: corvid_runtime::route_policy::AuthorizedCaller) -> EnforcedRouteActor {
    let value = authenticated_actor_value(&caller.actor, &caller.roles, &caller.permissions);
    EnforcedRouteActor { actor: caller.actor, value }
}

/// The answer to a request the policy refused.
pub(super) fn refused_by_policy(refusal: corvid_runtime::route_policy::PolicyRefusal) -> Response {
    let status = StatusCode::from_u16(refusal.status).unwrap_or(StatusCode::FORBIDDEN);
    (status, [(axum::http::header::CONTENT_TYPE, "application/json")], refusal.public_json().to_string()).into_response()
}

/// A caller presenting a delegation grant (`Authorization: Bearer`, B11):
/// `None` when the request carries no bearer token. The grant must be
/// live (not expired, not revoked) and its person must still exist in
/// its tenant; then the person's own authority is checked fresh against
/// `policy` by the same step a session caller takes. A bearer token is
/// not an ambient credential, so no CSRF check applies. What the grant
/// covers is the caller's to check against the action.
pub(super) fn enforce_grant(
    state: &ServeState,
    policy: &corvid_ir::IrRoutePolicy,
    route_path: &str,
    headers: &axum::http::HeaderMap,
) -> Option<Result<(EnforcedRouteActor, corvid_runtime::DelegationRecord), Response>> {
    let token = own_origin::single_header(headers, "authorization")?.strip_prefix("Bearer ")?.trim().to_string();
    Some(match &state.auth_context {
        None => Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required")),
        Some(ctx) => corvid_runtime::route_policy::enforce_grant(
            &ctx.auth,
            &ctx.role_permissions,
            policy,
            route_path,
            &token,
            || format!("route-authz-{}", crate::serve_auth::pkce::random_token()),
            epoch_ms(),
        )
        .map(|(caller, grant)| (enforced_actor(caller), grant))
        .map_err(refused_by_policy),
    })
}

/// The person who started a durable run, with their authority over
/// `policy` read afresh (durable action runs DR-2): they must still exist
/// in the same tenant, and their roles and permissions must still satisfy
/// the action, by the same step a session or a grant takes. A run they can
/// no longer start is never run for them.
pub(super) fn authorize_stored_actor(
    state: &ServeState,
    actor_id: &str,
    tenant_id: &str,
    policy: &corvid_ir::IrRoutePolicy,
    route_path: &str,
) -> Result<EnforcedRouteActor, Response> {
    let Some(ctx) = &state.auth_context else {
        return Err(auth_error(StatusCode::UNAUTHORIZED, "authentication required"));
    };
    let actor = match ctx.auth.get_actor(actor_id) {
        Ok(Some(actor)) if actor.tenant_id == tenant_id => actor,
        _ => return Err(auth_error(StatusCode::FORBIDDEN, "the person who started this run is gone")),
    };
    let summary = corvid_runtime::route_policy::requirement_summary(policy);
    let trace = format!("durable-run-authz-{}", crate::serve_auth::pkce::random_token());
    corvid_runtime::route_policy::authorize_actor(&ctx.auth, &ctx.role_permissions, actor, policy, route_path, &summary, &trace)
        .map(enforced_actor)
        .map_err(refused_by_policy)
}

/// The authenticated typed `actor` value bound into a policy route's
/// handler (slice 52f) — id / tenant / display_name plus the actor's
/// held roles and effective permissions.
fn authenticated_actor_value(
    actor: &corvid_runtime::AuthActor,
    roles: &[String],
    permissions: &[String],
) -> Value {
    let to_list = |items: &[String]| {
        Value::List(corvid_driver::ListValue::new(
            items.iter().map(|s| Value::String(s.clone().into())),
        ))
    };
    Value::Struct(corvid_driver::StructValue::new(
        DefId(0),
        "actor",
        vec![
            ("id".to_string(), Value::String(actor.id.clone().into())),
            ("tenant".to_string(), Value::String(actor.tenant_id.clone().into())),
            (
                "display_name".to_string(),
                Value::String(actor.display_name.clone().into()),
            ),
            ("roles".to_string(), to_list(roles)),
            ("permissions".to_string(), to_list(permissions)),
        ],
    ))
}

/// Read a cookie value out of the request `Cookie` header (slice 52f).
pub(super) fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(axum::http::header::COOKIE)?.to_str().ok()?;
    corvid_runtime::route_policy::cookie_value(raw, name)
}
