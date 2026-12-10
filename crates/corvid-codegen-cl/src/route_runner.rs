//! What a built server's route runner runs (native route handlers NR-1,
//! `docs/proposals/native-route-handlers.md`): each route of the program,
//! by its position, with how its path and query fields are read from
//! request text. Codegen compiles the runner's table from it, and the driver
//! writes the server's route list and its refusals from the same list, so
//! the wrapper and the runner agree on every position.

use std::collections::HashMap;

use corvid_ast::{HttpMethod, RouteResponseKind};
use corvid_ir::{IrFile, IrRoute, IrType};
use corvid_resolve::DefId;
use corvid_types::text_parameters::{query_field_shape, text_shape, QueryFieldShape, TextShape};
use corvid_types::Type;

/// One route the runner serves.
#[derive(Debug, Clone)]
pub struct RunnerRoute {
    /// `GET`.
    pub method: String,
    /// `/orders/{id}`, as the route declares it.
    pub path: String,
    /// The route's handler agent.
    pub handler: String,
    /// Whether its answer is a page (`html`), sent as its text.
    pub page: bool,
    /// Whether its answer is a `Stream`, sent as Server-Sent Events
    /// (native route handlers NR-4).
    pub stream: bool,
    /// The path's fields, by name, with how each is written.
    pub path_fields: Vec<(String, TextShape)>,
    /// The query's fields, when the route declares a query.
    pub query_fields: Option<Vec<(String, QueryFieldShape)>>,
    /// How the request's body is read, when the route declares one.
    pub body: Option<RunnerBody>,
}

/// How a route's body is read (native route handlers NR-2).
#[derive(Debug, Clone)]
pub enum RunnerBody {
    /// Public JSON, decoded by the body type's plan.
    Json,
    /// `application/x-www-form-urlencoded`, its fields read as a query's
    /// are.
    Form(Vec<(String, QueryFieldShape)>),
}

impl RunnerBody {
    /// The wrapper's word for it: `json` or `form`.
    pub fn kind(&self) -> &'static str {
        match self {
            RunnerBody::Json => "json",
            RunnerBody::Form(_) => "form",
        }
    }
}

impl RunnerRoute {
    /// `GET /orders/{id}`.
    pub fn label(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

/// The program's routes, in declaration order, or why each one native code
/// cannot serve yet cannot, by its route: what `corvid build --target=server`
/// refuses by name rather than serve differently from `corvid serve`.
pub fn runner_routes(ir: &IrFile) -> Result<Vec<RunnerRoute>, Vec<String>> {
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let plain = |ty: &Type| corvid_ir::has_plain_variants(ty, &types_by_id);
    let mut routes = Vec::new();
    let mut refused = Vec::new();
    for route in ir.servers.iter().flat_map(|server| &server.routes) {
        let label = format!("{} {}", method_name(route.method), route.path);
        match runner_route(ir, route, &plain) {
            Ok(runner) => routes.push(runner),
            Err(reason) => refused.push(format!("route `{label}`: {reason}")),
        }
    }
    if refused.is_empty() {
        Ok(routes)
    } else {
        Err(refused)
    }
}

fn runner_route(ir: &IrFile, route: &IrRoute, plain: &dyn Fn(&Type) -> bool) -> Result<RunnerRoute, String> {
    let page = match route.response_kind {
        RouteResponseKind::Json => false,
        RouteResponseKind::Html => true,
        RouteResponseKind::Live => return Err("a `live` route runs under `corvid serve` only for now".into()),
        _ => return Err("a media answer runs under `corvid serve` only for now".into()),
    };
    if !matches!(route.method, HttpMethod::Get | HttpMethod::Post | HttpMethod::Put | HttpMethod::Patch | HttpMethod::Delete) {
        return Err("a route's method must be `GET`, `POST`, `PUT`, `PATCH` or `DELETE`".into());
    }
    if route.policy.is_some() {
        return Err("a route that `requires` a signed-in caller runs under `corvid serve` only for now: native code has no sessions yet".into());
    }
    if route.approval_policy.is_some() {
        return Err("a route behind `@approval` runs under `corvid serve` only for now".into());
    }
    if route.upload_format.is_some() || route.upload_policy.is_some() {
        return Err("an upload runs under `corvid serve` only for now".into());
    }
    if route.verified.is_some() {
        return Err("a `verified` webhook runs under `corvid serve` only for now".into());
    }
    let handler = ir
        .agents
        .iter()
        .find(|agent| agent.name == route.handler_agent)
        .ok_or_else(|| format!("internal compiler error: the handler `{}` is missing", route.handler_agent))?;
    if handler.params.iter().any(|param| param.name == "actor") {
        return Err("a route that reads its caller runs under `corvid serve` only for now".into());
    }
    let stream = match &route.response_ty {
        Type::Stream(item) => {
            if !crate::native_json_encodable_type(item, &ir.types) {
                return Err(format!("its stream's items, `{}`, have no native JSON form", corvid_ir::type_name_among(&ir.types, item)));
            }
            if let Some(stop) = typed_stop(ir, handler) {
                return Err(format!(
                    "its stream can stop because {stop}, and a built server answers that stop with `corvid serve`'s own code only from native route handlers NR-4b"
                ));
            }
            true
        }
        _ => false,
    };
    if !page && !stream && !crate::native_json_encodable_type(&route.response_ty, &ir.types) {
        return Err(format!("its answer, `{}`, has no native JSON form", corvid_ir::type_name_among(&ir.types, &route.response_ty)));
    }
    let path_fields = route
        .path_params
        .iter()
        .map(|param| {
            text_shape(&param.ty, plain)
                .map(|shape| (param.name.clone(), shape))
                .ok_or_else(|| format!("its path field `{}` cannot be read from request text", param.name))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let query_fields = match &route.query_ty {
        None => None,
        Some(query_ty) => Some(record_fields(ir, query_ty, plain, "query", "a query string")?),
    };
    let body = match &route.body_ty {
        None => None,
        Some(Type::Bytes) => return Err("a `Bytes` body runs under `corvid serve` only for now".into()),
        Some(body_ty) if route.form_encoded => Some(RunnerBody::Form(record_fields(ir, body_ty, plain, "form", "a form")?)),
        Some(body_ty) => {
            if !crate::native_json_encodable_type(body_ty, &ir.types) {
                return Err(format!("its body, `{}`, has no native JSON form", corvid_ir::type_name_among(&ir.types, body_ty)));
            }
            Some(RunnerBody::Json)
        }
    };
    Ok(RunnerRoute { method: method_name(route.method).to_string(), path: route.path.clone(), handler: route.handler_agent.clone(), page, stream, path_fields, query_fields, body })
}

/// Why a stream the route's handler returns can stop with a failure
/// `corvid serve` answers by its own code, when it can: an `@budget`, a
/// prompt's token limit or confidence floor, or a `try ... timeout`
/// anywhere the handler reaches. A built server answers each of those
/// stops with serve's code only from NR-4b, and until then refuses the
/// route rather than answer them as a plain failure.
fn typed_stop(ir: &IrFile, handler: &corvid_ir::IrAgent) -> Option<String> {
    use corvid_ir::{IrCallKind, IrExprKind};
    let mut seen = std::collections::HashSet::new();
    let mut queue = vec![handler.id];
    while let Some(id) = queue.pop() {
        if !seen.insert(id) {
            continue;
        }
        let Some(agent) = ir.agents.iter().find(|agent| agent.id == id) else { continue };
        if agent.cost_budget.is_some() {
            return Some(format!("`{}` declares an `@budget`", agent.name));
        }
        let mut found = None;
        corvid_ir::for_each_agent_expr(agent, &mut |expr| {
            if found.is_some() {
                return;
            }
            match &expr.kind {
                IrExprKind::Call { kind: IrCallKind::Agent { def_id }, .. } | IrExprKind::Decl { def_id, .. } => queue.push(*def_id),
                IrExprKind::Call { kind: IrCallKind::Prompt { def_id, .. }, .. } => {
                    if let Some(prompt) = ir.prompts.iter().find(|prompt| prompt.id == *def_id) {
                        if prompt.max_tokens.is_some() {
                            found = Some(format!("the prompt `{}` declares a token limit", prompt.name));
                        } else if prompt.min_confidence.is_some() {
                            found = Some(format!("the prompt `{}` declares a confidence floor", prompt.name));
                        }
                    }
                }
                IrExprKind::TryRetry { timeout_ms: Some(_), .. } => found = Some(format!("`{}` has a `try ... timeout`", agent.name)),
                _ => {}
            }
        });
        if found.is_some() {
            return found;
        }
    }
    None
}

/// The fields of a record read from form-encoded text, a query or a form
/// body, with how each is written.
fn record_fields(ir: &IrFile, ty: &Type, plain: &dyn Fn(&Type) -> bool, source: &str, written_as: &str) -> Result<Vec<(String, QueryFieldShape)>, String> {
    let id = match ty {
        Type::Struct(id) => *id,
        Type::ImportedStruct(imported) => imported.def_id,
        _ => return Err(format!("its {source} is not a record")),
    };
    let record = ir.types.iter().find(|ty| ty.id == id).ok_or_else(|| format!("its {source} type is missing"))?;
    record
        .fields
        .iter()
        .map(|field| {
            query_field_shape(&field.ty, plain)
                .map(|shape| (field.name.clone(), shape))
                .ok_or_else(|| format!("its {source} field `{}` cannot be read from {written_as}", field.name))
        })
        .collect()
}

fn method_name(method: HttpMethod) -> &'static str {
    match method {
        HttpMethod::Get => "GET",
        HttpMethod::Post => "POST",
        HttpMethod::Put => "PUT",
        HttpMethod::Patch => "PATCH",
        HttpMethod::Delete => "DELETE",
        _ => "HEAD",
    }
}

/// The table the runner's runtime reads (`corvid_route_select`).
pub fn runner_table_json(routes: &[RunnerRoute]) -> String {
    let routes: Vec<serde_json::Value> = routes
        .iter()
        .map(|route| {
            serde_json::json!({
                "route": route.label(),
                "path": route.path_fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>(),
                "query": route.query_fields.as_ref().map(|fields| fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>()),
                "form": match &route.body {
                    Some(RunnerBody::Form(fields)) => Some(fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>()),
                    _ => None,
                },
            })
        })
        .collect();
    serde_json::json!({ "routes": routes }).to_string()
}
