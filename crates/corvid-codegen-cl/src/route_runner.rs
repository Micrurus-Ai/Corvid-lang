//! What a built server's route runner runs
//! (`docs/proposals/native-route-handlers.md`): each route of the program,
//! by its position, with how its path and query fields are read from
//! request text, then each action, served at `POST /actions/<name>`
//! (`docs/proposals/native-callers.md`). Codegen compiles the runner's table from it, and the driver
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
    ///.
    pub stream: bool,
    /// The path's fields, by name, with how each is written.
    pub path_fields: Vec<(String, TextShape)>,
    /// The query's fields, when the route declares a query.
    pub query_fields: Option<Vec<(String, QueryFieldShape)>>,
    /// How the request's body is read, when the route declares one.
    pub body: Option<RunnerBody>,
    /// Who may call it, when the route `requires` a signed-in caller
    ///: the runner checks the caller's credentials
    /// against it before the handler runs.
    pub policy: Option<RunnerPolicy>,
    /// The action this entry serves, when it is one and not a route.
    pub action: Option<RunnerAction>,
    /// What the route declares with `@approval`: a request that reaches
    /// `approve` is queued under it and held.
    pub approval: Option<RunnerApproval>,
    /// What a `live` declaration's evaluation reads, when the entry is one
    /// (`docs/proposals/live-routes-in-a-built-server.md`).
    pub live: Option<RunnerLive>,
    /// The route's `verified` clause: the runner checks the provider's
    /// signature over the body before anything reads it
    /// (`docs/proposals/built-servers-serve-verified-webhooks.md`).
    pub verified: Option<corvid_ir::IrWebhookVerification>,
    /// The media the route answers with (`-> image png`): the runner
    /// checks its bytes are that format and the server sends them raw
    /// (`docs/proposals/built-servers-answer-with-media.md`).
    pub media: Option<corvid_ast::MediaName>,
    /// The language its server's pages are written in (`page language:`),
    /// which the runner writes on a page that does not say its own.
    pub page_language: Option<String>,
    /// What a returned `Err` is answered with, when the entry answers
    /// `json` and its handler declares a `Result`: read from the program
    /// as checked, by the rule `corvid serve` answers from, with each
    /// case's own status.
    pub returned_error: Option<corvid_runtime::action_status::ReturnedErrorStatus>,
    /// How long a request to it may run (`timeout:`): its own, or its
    /// server's, or for an action the one every server declares, by the
    /// rule the checker and `corvid serve` read (`corvid_ast::RequestLimit`).
    pub limit: corvid_ast::RequestLimit,
}

/// A `live` declaration, as the runner evaluates it: the delivered table's
/// key fields, which name each row, and the tables whose commits concern
/// the query, by the rules `corvid serve` follows (`corvid_ir::live_query`,
/// `corvid_runtime::tables::watched_tables`).
#[derive(Debug, Clone)]
pub struct RunnerLive {
    pub keys: Vec<String>,
    pub watched: corvid_runtime::tables::Watched,
    /// Whether the query reads `actor`, so each caller sees their own rows.
    pub reads_actor: bool,
    /// The query's order, when rows a commit wrote can be re-checked alone
    /// and placed in it, as `corvid serve` re-checks them.
    pub order: Option<corvid_runtime::tables::RowOrder>,
}

/// An entry behind `@approval`: its policy, and how many arguments its
/// handler takes, each held when a request waits.
#[derive(Debug, Clone)]
pub struct RunnerApproval {
    pub policy: corvid_ast::ApprovalSpec,
    pub arguments: usize,
}

/// An action served at `POST /actions/<name>`: how its input is read, by
/// the rule the contract publishes (`corvid_types::action_input`).
/// One input parameter of an action: its name, how it is written as a
/// form field (`None` when no text value carries it), and the built-in
/// rule written on it (`copies: Int where between(1, 9)`), which the
/// runner holds a value to as `corvid serve` does.
#[derive(Debug, Clone)]
pub struct RunnerParam {
    pub name: String,
    pub shape: Option<QueryFieldShape>,
    pub rule: Option<corvid_ast::Refinement>,
}

#[derive(Debug, Clone)]
pub struct RunnerAction {
    pub name: String,
    /// Whether the one input parameter, of a declared type, is the whole
    /// input; otherwise the input is one field per parameter.
    pub whole: bool,
    /// The input parameters, in order, callers left out.
    pub params: Vec<RunnerParam>,
    /// The fields of the whole input's record, read from a form.
    pub record: Vec<(String, Option<QueryFieldShape>)>,
    /// How the source offers the action to assistants, when it does: a
    /// grant calls it only at `allow`.
    pub assistants: Option<corvid_ast::AssistantMode>,
    /// The action's form, as `form_for` draws it, so the runner can draw it
    /// again for a browser whose form was refused: `{"record": plan}` for a
    /// whole-input record, or `{"parameters": [{"name", "plan"}]}`, each
    /// plan the decode plan text of the input's type.
    pub form: serde_json::Value,
    /// Whether a run can be undone by restoring the rows it wrote, by the
    /// rule `corvid serve` reads (`parallel_profile::agent_undo_profile`):
    /// a signed-in call records its changes and offers undo.
    pub reversible: bool,
}

/// A route's `requires`, as the runner checks it.
#[derive(Debug, Clone)]
pub struct RunnerPolicy {
    pub authenticated: bool,
    pub roles: Vec<String>,
    pub permissions: Vec<String>,
}

impl RunnerPolicy {
    /// Whether the policy admits only a signed-in caller; `requires anyone`
    /// does not. The checker's own answer (`IrRoutePolicy::requires_auth`).
    pub fn requires_auth(&self) -> bool {
        corvid_ir::IrRoutePolicy { authenticated: self.authenticated, roles: self.roles.clone(), permissions: self.permissions.clone() }.requires_auth()
    }

    /// Whether a route with this policy reads the request's session: one
    /// that requires a signed-in caller always does; one that lets anyone
    /// in does when the program signs people in, to say who is signed in.
    /// The runner reads the credentials by the same rule
    /// (`route_runner_exports::reads_a_session`).
    pub fn reads_a_session(&self, signs_in: bool) -> bool {
        self.requires_auth() || signs_in
    }
}

/// What the program's `identity` block says that the runner needs: each
/// role's permissions (`IdentityDecl::role_permissions`), to authorize a
/// caller, and the block itself, to sign one in.
#[derive(Debug, Clone, Default)]
pub struct RunnerIdentity {
    pub role_permissions: std::collections::BTreeMap<String, Vec<String>>,
    /// The whole `identity` block, as JSON, which signing a person in reads
    ///: its providers, provisioning and session.
    pub declaration: serde_json::Value,
}

/// What the driver tells the route runner beyond its routes: the
/// program's `identity` facts, and every table the program declares, which
/// the server asks the runner to check before it listens
/// (`CORVID_TABLES_CHECK`), as `corvid serve` checks them at start.
#[derive(Debug, Clone, Default)]
pub struct RunnerFacts {
    pub identity: Option<RunnerIdentity>,
    /// Each declared table, as the runtime describes it
    /// (`corvid_driver::program_tables`, then `DeclaredTable::from_ir`).
    pub checked_tables: Vec<corvid_runtime::tables::DeclaredTable>,
    /// What the migrations must hold (`corvid_driver::declared_schemas`),
    /// checked against the migrations beside the server at each start.
    pub declared_schemas: corvid_runtime::tables::DeclaredSchemas,
    /// Whether the program has a prompt, so the server says at start where
    /// model answers come from, as `corvid serve` does.
    pub asks_a_model: bool,
    /// Each `form_for` call of the program (`IrFile::forms`), so a refused
    /// form comes back with the button its own form had.
    pub forms: Vec<corvid_ir::IrForm>,
    /// How long the program keeps each action call's answer for its
    /// retries (`retries answered for:`), when it declares it.
    pub retries_answered_ms: Option<u64>,
    /// The actions offered to assistants, with what `tools/list` shows of
    /// each (`corvid_abi::assistant_tools::offered`).
    pub assistant_tools: Vec<corvid_abi::assistant_tools::AssistantTool>,
}

/// How a route's body is read.
#[derive(Debug, Clone)]
pub enum RunnerBody {
    /// Public JSON, decoded by the body type's plan.
    Json,
    /// `application/x-www-form-urlencoded`, its fields read as a query's
    /// are, and the decode plan text of its record, from which the runner
    /// draws the form again for a browser whose form was refused.
    Form(Vec<(String, QueryFieldShape)>, String),
    /// An action's input: JSON or a form, as the call's media type says.
    Action,
    /// `body Bytes`: the bytes exactly as they arrived, whatever their
    /// media type, as `corvid serve` hands them over.
    Bytes,
    /// `body Upload<Format>`: the first file part of a multipart request,
    /// read by the runtime's one reader under the route's policy.
    Upload(RunnerUpload),
}

/// A route's declared upload policy, as the runner's reader enforces it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerUpload {
    /// The format tag, named in a refusal.
    pub format: Option<String>,
    pub max_bytes: u64,
    /// The media types the contract advertises for the format.
    pub accepted_mime: Vec<String>,
    /// `disk_over_mb`: a file past this size is held on disk.
    pub disk_over_bytes: Option<u64>,
}

impl RunnerBody {
    /// The wrapper's word for it: `json` or `form`.
    pub fn kind(&self) -> &'static str {
        match self {
            RunnerBody::Json => "json",
            RunnerBody::Form(..) => "form",
            RunnerBody::Action => "action",
            RunnerBody::Bytes => "bytes",
            RunnerBody::Upload(_) => "upload",
        }
    }
}

impl RunnerRoute {
    /// `GET /orders/{id}`.
    pub fn label(&self) -> String {
        format!("{} {}", self.method, self.path)
    }
}

/// Why a built server refuses a route or an action, and whether
/// `corvid serve` runs it, so the build's refusal points to `corvid serve`
/// only where it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerRefusal {
    /// The route or action, by its name, and what about it is refused.
    pub reason: String,
    /// Whether `corvid serve` runs it as written.
    pub runs_under_corvid_serve: bool,
}

impl ServerRefusal {
    /// A refusal of what `corvid serve` runs.
    pub fn served_by_corvid_serve(reason: String) -> Self {
        ServerRefusal { reason, runs_under_corvid_serve: true }
    }
}

/// The program's routes, in declaration order, then its actions, or why
/// each one native code cannot serve yet cannot, by its name: what `corvid
/// build --target=server` refuses rather than serve differently from
/// `corvid serve`.
pub fn runner_routes(ir: &IrFile) -> Result<Vec<RunnerRoute>, Vec<ServerRefusal>> {
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let plain = |ty: &Type| corvid_ir::has_plain_variants(ty, &types_by_id);
    // Whether a type has a native JSON form is judged on the program native
    // code lowers, with the language's own types already its records and
    // sum types, so the table and lowering answer from one program. What
    // the table says and serves (names, forms, how an error answers) is
    // read from the program as the author wrote it.
    let mut judged = ir.clone();
    let _ = crate::native_program::rewrite_types(&mut judged);
    let mut routes = Vec::new();
    let mut refused = Vec::new();
    for server in &ir.servers {
        for route in &server.routes {
            let label = format!("{} {}", method_name(route.method), route.path);
            match runner_route(ir, route, &judged, &plain) {
                // A page is written in its server's language, and a
                // request runs under its own limit or its server's.
                Ok(runner) => routes.push(RunnerRoute {
                    page_language: server.page_language.clone(),
                    limit: corvid_ast::RequestLimit::for_route(server.timeout.as_ref(), route.timeout.as_ref()),
                    ..runner
                }),
                Err(reason) => refused.push(ServerRefusal::served_by_corvid_serve(format!("route `{label}`: {reason}"))),
            }
        }
    }
    for action in &ir.actions {
        if let Some(reason) = file_taken_by_action(ir, action) {
            refused.push(ServerRefusal { reason: format!("action `{}`: {reason}", action.name), runs_under_corvid_serve: false });
            continue;
        }
        match runner_action(ir, action, &judged, &plain) {
            // Every server answers the action, so it runs under the limit
            // they declare unless it declares its own; the checker refuses
            // servers that disagree under an action that does not.
            Ok(runner) => routes.push(RunnerRoute {
                limit: corvid_ast::RequestLimit::for_action(ir.servers.iter().map(|server| server.timeout.as_ref()), action.timeout.as_ref())
                    .unwrap_or(corvid_ast::RequestLimit::Undeclared),
                ..runner
            }),
            Err(reason) => refused.push(ServerRefusal::served_by_corvid_serve(format!("action `{}`: {reason}", action.name))),
        }
    }
    if refused.is_empty() {
        Ok(routes)
    } else {
        Err(refused)
    }
}

/// The action as the entry the runner serves at `POST /actions/<name>`, or
/// what about it a built server does not do yet.
fn runner_action(ir: &IrFile, action: &corvid_ir::IrAction, judged: &IrFile, plain: &dyn Fn(&Type) -> bool) -> Result<RunnerRoute, String> {
    use corvid_types::action_input::{is_caller, whole_input_type, ACTIONS_PATH};
    let agent = ir
        .agents
        .iter()
        .find(|agent| agent.id == action.agent)
        .ok_or_else(|| "internal compiler error: the action has no lowered body".to_string())?;
    let judged_agent = judged
        .agents
        .iter()
        .find(|agent| agent.id == action.agent)
        .ok_or_else(|| "internal compiler error: the action has no lowered body".to_string())?;
    let encodable = |ty: &Type| crate::lowering::native_edge_answer_type(ty, &judged.types);
    if agent.params.iter().any(|param| is_caller(&param.ty)) && !action.policy.requires_auth() {
        return Err("it reads its caller but requires no sign-in".into());
    }
    // A stream is answered item by item, as a route's is.
    let stream = match (&agent.return_ty, &judged_agent.return_ty) {
        (Type::Stream(item), Type::Stream(judged_item)) => {
            if !encodable(judged_item) {
                return Err(format!("its stream's items, `{}`, have no native JSON form", corvid_ir::type_name_among(&ir.types, item)));
            }
            if action.approval.is_some() {
                return Err("an action behind `@approval` that answers a stream runs under `corvid serve` only for now".into());
            }
            true
        }
        _ => false,
    };
    if !stream && !encodable(&judged_agent.return_ty) {
        return Err(format!("its answer, `{}`, has no native JSON form", corvid_ir::type_name_among(&ir.types, &agent.return_ty)));
    }
    let inputs: Vec<_> = agent.params.iter().filter(|param| !is_caller(&param.ty)).collect();
    if let Some(param) = agent.params.iter().zip(&judged_agent.params).filter(|(param, _)| !is_caller(&param.ty)).find(|(_, judged)| !encodable(&judged.ty)).map(|(param, _)| param) {
        return Err(format!("its input `{}`, `{}`, has no native JSON form", param.name, corvid_ir::type_name_among(&ir.types, &param.ty)));
    }
    let whole = whole_input_type(inputs.iter().map(|param| &param.ty));
    let record = match whole {
        Some(Type::Struct(id)) => ir.types.iter().find(|ty| ty.id == *id),
        Some(Type::ImportedStruct(imported)) => ir.types.iter().find(|ty| ty.id == imported.def_id),
        _ => None,
    };
    let record = record
        .map(|record| record.fields.iter().map(|field| (field.name.clone(), query_field_shape(&field.ty, plain))).collect())
        .unwrap_or_default();
    let policy = action.policy.requires_auth().then(|| RunnerPolicy {
        authenticated: action.policy.authenticated,
        roles: action.policy.roles.clone(),
        permissions: action.policy.permissions.clone(),
    });
    Ok(RunnerRoute {
        method: "POST".into(),
        path: format!("{ACTIONS_PATH}{}", action.name),
        handler: agent.name.clone(),
        page: false,
        stream,
        path_fields: Vec::new(),
        query_fields: None,
        body: Some(RunnerBody::Action),
        policy,
        action: Some(RunnerAction {
            name: action.name.clone(),
            whole: whole.is_some(),
            params: inputs
                .iter()
                .map(|param| RunnerParam { name: param.name.clone(), shape: query_field_shape(&param.ty, plain), rule: param.refinement.clone() })
                .collect(),
            record,
            assistants: action.assistants.as_ref().map(|line| line.mode),
            form: action_form(ir, whole, &inputs)?,
            reversible: corvid_ir::parallel_profile::agent_undo_profile(ir, &agent.name).is_some_and(|profile| profile.reversible),
        }),
        approval: action.approval.clone().map(|policy| RunnerApproval { policy, arguments: agent.params.len() }),
        live: None,
        verified: None,
        media: None,
        page_language: None,
        returned_error: returned_error(ir, agent),
        limit: corvid_ast::RequestLimit::Undeclared,
    })
}

/// What a returned `Err` of `handler` is answered with, each case's own
/// status included, and the input a returned refusal is said of.
fn returned_error(ir: &IrFile, handler: &corvid_ir::IrAgent) -> Option<corvid_runtime::action_status::ReturnedErrorStatus> {
    use corvid_runtime::action_status::{cases_in, of_returned_error};
    of_returned_error(&handler.return_ty, &cases_in(&ir.types)).map(|answered| answered.of_request_to(ir, &handler.name))
}

/// Why no server takes `action` yet, when one of its inputs takes a file.
/// Each server reads an action's input as JSON or as a sent form's fields,
/// so neither has a file to give it; a route with `body Upload<Format>`
/// takes one on both.
fn file_taken_by_action(ir: &IrFile, action: &corvid_ir::IrAction) -> Option<String> {
    let agent = ir.agents.iter().find(|agent| agent.id == action.agent)?;
    agent.params.iter().filter(|param| !corvid_types::action_input::is_caller(&param.ty)).find_map(|param| {
        file_taken_by(ir, &param.ty).map(|place| {
            format!(
                "its input `{}` takes a file{place}, and an action does not take a file on either server yet; a route that takes `body Upload<Format>` does",
                param.name
            )
        })
    })
}

/// Where an action's input of type `ty` takes a file (`Upload<Format>`):
/// `Some("")` when the input is the file itself, `Some(" in `field`")`
/// when a record it reaches holds one, `None` when it takes none.
fn file_taken_by(ir: &IrFile, ty: &Type) -> Option<String> {
    let is_file = |ty: &Type| ty.mentions(&|inner| matches!(inner, Type::Upload(_)));
    if is_file(ty) {
        return Some(String::new());
    }
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    corvid_public_json::reachable_types(ty, &types_by_id).into_iter().find_map(|record| {
        record
            .fields
            .iter()
            .chain(record.variants.iter().flat_map(|variant| variant.fields.iter()))
            .find(|field| is_file(&field.ty))
            .map(|field| format!(" in `{}`", field.name))
    })
}

/// An action's form for the route table (see [`RunnerAction::form`]).
fn action_form(ir: &IrFile, whole: Option<&Type>, inputs: &[&corvid_ir::IrParam]) -> Result<serde_json::Value, String> {
    let plan = |root: &Type| form_plan(ir, root);
    Ok(match whole {
        Some(record) => serde_json::json!({ "record": plan(record)? }),
        None => serde_json::json!({
            "parameters": inputs
                .iter()
                .map(|param| Ok(serde_json::json!({ "name": param.name, "plan": plan(&param.ty)? })))
                .collect::<Result<Vec<_>, String>>()?,
        }),
    })
}

/// The decode plan text of a form's type `root`, from which the runner
/// draws the form again: the one rule for an action's form and a route's.
fn form_plan(ir: &IrFile, root: &Type) -> Result<String, String> {
    let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
    let types = corvid_public_json::reachable_types(root, &types_by_id).into_iter().cloned().collect();
    corvid_public_json::DecodePlan { root: root.clone(), types, shapes: Default::default(), owning_maps: Vec::new() }
        .to_text()
        .map_err(|reason| format!("internal compiler error: the form has no plan: {reason}"))
}

/// `judged` is the program as native code lowers it. Lowering reads a
/// route's request and writes its answer through the handler agent (its
/// `body` parameter and what it returns, `lowering::route_main`), so that
/// agent's types are the ones judged; the words name the route's, as the
/// author wrote them.
fn runner_route(ir: &IrFile, route: &IrRoute, judged: &IrFile, plain: &dyn Fn(&Type) -> bool) -> Result<RunnerRoute, String> {
    let page = match route.response_kind {
        RouteResponseKind::Json | RouteResponseKind::Live => false,
        RouteResponseKind::Html => true,
        RouteResponseKind::Media(_) => false,
    };
    let media = match route.response_kind {
        RouteResponseKind::Media(media) => Some(media),
        _ => None,
    };
    let live = match route.response_kind {
        RouteResponseKind::Live => Some(runner_live(ir, route)?),
        _ => None,
    };
    if !matches!(route.method, HttpMethod::Get | HttpMethod::Post | HttpMethod::Put | HttpMethod::Patch | HttpMethod::Delete) {
        return Err("a route's method must be `GET`, `POST`, `PUT`, `PATCH` or `DELETE`".into());
    }
    let upload = runner_upload(route)?;
    let Some(handler) = ir.agents.iter().find(|agent| agent.name == route.handler_agent) else {
        return Err(format!("internal compiler error: the handler `{}` is missing", route.handler_agent));
    };
    let handler_arguments = handler.params.len();
    let Some(judged_handler) = judged.agents.iter().find(|agent| agent.id == handler.id) else {
        return Err(format!("internal compiler error: the handler `{}` is missing", route.handler_agent));
    };
    let encodable = |ty: &Type| crate::lowering::native_edge_answer_type(ty, &judged.types);
    let returned_error = matches!(route.response_kind, RouteResponseKind::Json).then(|| returned_error(ir, handler)).flatten();
    let stream = match (&route.response_ty, &judged_handler.return_ty) {
        (Type::Stream(item), Type::Stream(judged_item)) => {
            if !encodable(judged_item) {
                return Err(format!("its stream's items, `{}`, have no native JSON form", corvid_ir::type_name_among(&ir.types, item)));
            }
            true
        }
        _ => false,
    };
    if stream && route.approval_policy.is_some() {
        return Err("a route behind `@approval` that answers a stream runs under `corvid serve` only for now".into());
    }
    if !page && !stream && !encodable(&judged_handler.return_ty) {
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
    let policy = route.policy.as_ref().map(|policy| RunnerPolicy { authenticated: policy.authenticated, roles: policy.roles.clone(), permissions: policy.permissions.clone() });
    let body = match &route.body_ty {
        None => None,
        Some(_) if upload.is_some() => upload.map(RunnerBody::Upload),
        Some(Type::Bytes) => Some(RunnerBody::Bytes),
        Some(body_ty) if route.form_encoded => Some(RunnerBody::Form(record_fields(ir, body_ty, plain, "form", "a form")?, form_plan(ir, body_ty)?)),
        Some(body_ty) => {
            if !judged_handler.params.iter().find(|param| param.name == "body").is_some_and(|body| encodable(&body.ty)) {
                return Err(format!("its body, `{}`, has no native JSON form", corvid_ir::type_name_among(&ir.types, body_ty)));
            }
            Some(RunnerBody::Json)
        }
    };
    Ok(RunnerRoute { method: method_name(route.method).to_string(), path: route.path.clone(), handler: route.handler_agent.clone(), page, stream, path_fields, query_fields, body, policy, action: None, approval: route.approval_policy.clone().map(|policy| RunnerApproval { policy, arguments: handler_arguments }), live, verified: route.verified.clone(), media, page_language: None, returned_error, limit: corvid_ast::RequestLimit::Undeclared })
}

/// The policy an upload route's runner reads its file under, or what about
/// it a built server does not do yet. The accepted media types are the
/// contract's, by the function `corvid serve` calls.
fn runner_upload(route: &IrRoute) -> Result<Option<RunnerUpload>, String> {
    if route.upload_format.is_none() && route.upload_policy.is_none() {
        return Ok(None);
    }
    let Some(policy) = &route.upload_policy else {
        return Err("internal compiler error: the upload route has no policy".into());
    };
    let Some(max_bytes) = policy.max_bytes else {
        return Err("internal compiler error: the upload route has no size limit".into());
    };
    let format = route.upload_format.clone();
    let accepted_mime = corvid_abi::app_contract::resolved_mime_for_upload(format.as_deref().unwrap_or(""), &policy.mime);
    Ok(Some(RunnerUpload { format, max_bytes, accepted_mime, disk_over_bytes: policy.disk_over_bytes }))
}

/// A `live` declaration as the runner evaluates it, or what about it a
/// built server does not do yet.
fn runner_live(ir: &IrFile, route: &IrRoute) -> Result<RunnerLive, String> {
    let agent = ir.agents.iter().find(|agent| agent.name == route.handler_agent).ok_or_else(|| "internal compiler error: the `live` route has no handler".to_string())?;
    // A query that lets anyone watch runs without a caller; serve hands
    // its `actor` a caller of nobody, which a built server does not yet.
    let signed_in = route.policy.as_ref().is_some_and(|policy| policy.requires_auth());
    if !signed_in && agent.params.iter().any(|param| param.name == "actor") {
        return Err("a `live` route that lets anyone watch and takes `actor` runs under `corvid serve` only for now".into());
    }
    let query = corvid_ir::live_query(route).ok_or_else(|| "internal compiler error: the `live` route has no query".to_string())?;
    Ok(RunnerLive {
        keys: query.table.keys.clone(),
        watched: corvid_runtime::tables::watched_tables(ir, &route.handler_agent, query.table),
        reads_actor: corvid_ir::reads_actor(ir, agent),
        order: corvid_runtime::tables::RowOrder::of_live_query(&query, &ir.types),
    })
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
pub fn runner_table_json(routes: &[RunnerRoute], facts: &RunnerFacts) -> String {
    let routes: Vec<serde_json::Value> = routes
        .iter()
        .map(|route| {
            serde_json::json!({
                "route": route.label(),
                "path": route.path_fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>(),
                "query": route.query_fields.as_ref().map(|fields| fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>()),
                "policy": route.policy.as_ref().map(|policy| serde_json::json!({ "authenticated": policy.authenticated, "roles": policy.roles, "permissions": policy.permissions })),
                "form": match &route.body {
                    Some(RunnerBody::Form(fields, _)) => Some(fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>()),
                    _ => None,
                },
                "bytes": matches!(route.body, Some(RunnerBody::Bytes)),
                "form_plan": match &route.body {
                    Some(RunnerBody::Form(_, plan)) => Some(plan),
                    _ => None,
                },
                "live": route.live.as_ref().map(|live| serde_json::json!({ "keys": live.keys, "watched": live.watched, "reads_actor": live.reads_actor, "order": live.order })),
                "upload": match &route.body {
                    Some(RunnerBody::Upload(upload)) => Some(serde_json::json!({ "format": upload.format, "max_bytes": upload.max_bytes, "accepted_mime": upload.accepted_mime, "disk_over_bytes": upload.disk_over_bytes })),
                    _ => None,
                },
                "media": route.media,
                "page_language": route.page_language,
                "limit": route.limit,
                "verified": route.verified.as_ref().map(|clause| serde_json::json!({ "scheme": clause.scheme, "secret": clause.secret, "window_secs": clause.window_secs })),
                "returned_error": route.returned_error,
                "approval": route.approval.as_ref().map(|approval| serde_json::json!({ "handler": route.handler, "policy": exact_policy(&approval.policy), "page": route.page, "arguments": approval.arguments })),
                "action": route.action.as_ref().map(|action| {
                    let texts = |fields: &[(String, Option<QueryFieldShape>)]| fields.iter().map(|(name, shape)| serde_json::json!({ "name": name, "shape": shape })).collect::<Vec<_>>();
                    serde_json::json!({ "name": action.name, "whole": action.whole, "params": action.params.iter().map(|param| serde_json::json!({ "name": param.name, "shape": param.shape, "rule": param.rule })).collect::<Vec<_>>(), "record": texts(&action.record), "assistants": action.assistants, "form": action.form, "reversible": action.reversible, "stream": route.stream })
                }),
            })
        })
        .collect();
    let identity = facts.identity.as_ref().map(|identity| serde_json::json!({ "role_permissions": identity.role_permissions, "declaration": identity.declaration }));
    // A form as the runner reads it back (`ffi_bridge::route_runner_exports`).
    let forms: Vec<serde_json::Value> = facts
        .forms
        .iter()
        .map(|form| {
            let (kind, target) = match &form.target {
                corvid_ir::IrFormTarget::Action(path) => ("action", path),
                corvid_ir::IrFormTarget::Route(target) => ("route", target),
            };
            serde_json::json!({ "number": form.number, kind: target, "label": form.label })
        })
        .collect();
    serde_json::json!({ "routes": routes, "identity": identity, "checked_tables": facts.checked_tables, "declared_schemas": facts.declared_schemas, "asks_a_model": facts.asks_a_model, "forms": forms, "retries_answered_ms": facts.retries_answered_ms, "assistant_tools": facts.assistant_tools }).to_string()
}

/// An approval's policy as the route table carries it, with its cost
/// limit as the text the source wrote (`$0.0` stays `0.0`). The policy's
/// own JSON writes the limit as a number when the number keeps its value
/// (`corvid_decimal::json_number`), which drops how it was written, and
/// the runner then queues and shows `0` where `corvid serve` shows `0.0`.
/// The runner reads either form.
fn exact_policy(policy: &corvid_ast::ApprovalSpec) -> serde_json::Value {
    let mut json = serde_json::to_value(policy).expect("an approval policy is JSON");
    json["max_cost_usd"] = serde_json::Value::String(policy.max_cost_usd.to_string());
    json
}
