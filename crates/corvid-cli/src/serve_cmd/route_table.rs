//! A program's routes as the server registers them.

use std::collections::HashMap;

use axum::routing::MethodFilter;
use corvid_ast::{HttpMethod, RouteResponseKind};
use corvid_driver::Value;
use corvid_ir::IrType;
use corvid_resolve::DefId;
use corvid_types::Type;

use crate::request_text::coerce_str_to_value;

use super::webhook;

/// The handler and input and response types recorded for one route.
pub(super) struct RouteMeta {
    pub(super) form_encoded: bool,
    pub(super) response_kind: RouteResponseKind,
    /// Name of the synthetic per-route handler agent to invoke.
    pub(super) handler_agent: String,
    /// Declared path params: `(name, type)` in path order.
    pub(super) path_params: Vec<corvid_ir::IrRoutePathParam>,
    pub(super) query_ty: Option<Type>,
    pub(super) body_ty: Option<Type>,
    /// The `Upload<Format>` format tag when the body is an upload
    /// (slice 52c-2) — drives accepted-MIME enforcement.
    pub(super) upload_format: Option<String>,
    /// Source-declared upload policy resolved once at startup. `None`
    /// is valid only for a non-upload route; the checker rejects an
    /// upload boundary without an explicit maximum.
    pub(super) upload_policy: Option<RouteUploadPolicy>,
    /// The handler agent's param names, in order — drives which of
    /// `path`/`query`/`body`/`actor` values are assembled and how.
    pub(super) param_names: Vec<String>,
    /// The route's HTTP method (slice 52f) — drives CSRF classification
    /// (state-changing methods require the double-submit check).
    pub(super) method: HttpMethod,
    /// The route's declared path (slice 52f) — recorded in the
    /// authorization-decision audit event.
    pub(super) route_path: String,
    /// The route's `requires` authorization policy (slice 52f). When
    /// present, it is enforced before the handler runs.
    pub(super) policy: Option<corvid_ir::IrRoutePolicy>,
    /// Mandatory compiled policy when the route can reach `approve`.
    pub(super) approval_policy: Option<corvid_ast::ApprovalSpec>,
    /// A verified route's scheme, secret and window (verified webhooks,
    /// B16), resolved at startup. The signature is checked before
    /// anything else runs.
    pub(super) webhook: Option<webhook::RouteWebhook>,
    /// Its server's `page language:`, written on a page that does not say
    /// its own.
    pub(super) page_language: Option<String>,
}

pub(super) struct RouteUploadPolicy {
    pub(super) max_bytes: u64,
    pub(super) accepted_mime: Vec<String>,
    /// `disk_over_mb`: a file past this size is held on disk.
    pub(super) disk_over_bytes: Option<u64>,
}

/// Live declarations are reached through SUBSCRIBE frames on the page socket.
pub(super) fn http_routes(server: &corvid_ir::IrServer) -> impl Iterator<Item = &corvid_ir::IrRoute> {
    server.routes.iter().filter(|route| route.response_kind != RouteResponseKind::Live)
}

/// Convert a Corvid route path (`/orders/{id}`) to axum's colon-capture
/// syntax (`/orders/:id`) (slice 52a).
pub(super) fn corvid_route_to_axum_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut chars = path.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            out.push(':');
            for seg in chars.by_ref() {
                if seg == '}' {
                    break;
                }
                out.push(seg);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Bind decoded route captures to the handler's typed path argument.
pub(super) fn bind_path<'a>(
    params: &[corvid_ir::IrRoutePathParam],
    types_by_id: &HashMap<DefId, &IrType>,
    capture: impl Fn(&str) -> Option<std::borrow::Cow<'a, str>>,
) -> Result<Value, String> {
    let mut fields = Vec::with_capacity(params.len());
    for param in params {
        let name = &param.name;
        let raw = capture(name).ok_or_else(|| format!("{name}: missing or invalid path parameter"))?;
        // One line that names the path value as a program does, with the
        // sentence a value of its type is told wherever it is sent.
        let value = coerce_str_to_value(&raw, &param.ty, types_by_id).map_err(|why| corvid_public_json::refused_input::one_line_because(name, &why))?;
        fields.push((name.clone(), value));
    }
    Ok(Value::Struct(corvid_driver::StructValue::new(DefId(0), "path", fields)))
}

pub(super) fn method_filter(m: HttpMethod) -> MethodFilter {
    match m {
        HttpMethod::Get => MethodFilter::GET,
        HttpMethod::Post => MethodFilter::POST,
        HttpMethod::Put => MethodFilter::PUT,
        HttpMethod::Patch => MethodFilter::PATCH,
        HttpMethod::Delete => MethodFilter::DELETE,
        // The checker refuses `HEAD` and `OPTIONS` routes; the mapping is
        // still exact rather than a guess.
        HttpMethod::Head => MethodFilter::HEAD,
        HttpMethod::Options => MethodFilter::OPTIONS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axum_path_translates_single_brace_param() {
        assert_eq!(corvid_route_to_axum_path("/orders/{id}"), "/orders/:id");
    }

    #[test]
    fn axum_path_translates_multiple_params() {
        assert_eq!(
            corvid_route_to_axum_path("/tenants/{tenant}/orders/{id}"),
            "/tenants/:tenant/orders/:id"
        );
    }

    #[test]
    fn axum_path_leaves_static_paths_untouched() {
        assert_eq!(corvid_route_to_axum_path("/health"), "/health");
    }
}
