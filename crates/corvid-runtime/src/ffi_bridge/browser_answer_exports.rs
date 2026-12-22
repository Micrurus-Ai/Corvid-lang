//! A browser's answer in a built server's route runner
//! (`docs/proposals/failure-pages-in-a-built-server.md`).
//!
//! The server holds no page of its own. When it is about to answer a
//! request that asked for a page with a failure, or has answered a form
//! posted to an action or sent a route's form for approval, it runs the runner once more with
//! `CORVID_BROWSER_ANSWER=1` and one line on standard input: what the
//! request's headers said, and the answer it was about to send
//! ([`BrowserRequest`]). The runner decides through
//! `corvid_runtime::browser_answers`, the one copy `corvid serve` answers
//! from:
//! - it prints the browser's answer as one line of JSON and ends with
//!   [`ANSWER_EXIT`](super::route_runner_exports::ANSWER_EXIT), or
//! - it prints nothing and ends with 0: the server sends its answer as it
//!   was.
//!
//! The ways to sign in and the configured public address are the ones
//! signing in uses, from the program's `identity` block.

use serde::Deserialize;

use super::route_runner_exports::{sign_in_context, stop, RouteTable, ANSWER_EXIT};
use crate::browser_answers::{self, Answered, Asked};

/// What the server hands over. A header that was sent more than once is
/// absent, as `corvid serve` reads it.
#[derive(Deserialize)]
struct BrowserRequest {
    method: String,
    /// The path the request asked for.
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    accept: Option<String>,
    #[serde(default)]
    content_type: Option<String>,
    #[serde(default)]
    referer: Option<String>,
    #[serde(default)]
    host: Option<String>,
    status: u16,
    #[serde(default)]
    answer_content_type: Option<String>,
    #[serde(default)]
    body: String,
    /// The action the request called, when it called one.
    #[serde(default)]
    action: Option<String>,
    /// Whether the action's answer is a declared error it returned.
    #[serde(default)]
    returned_error: bool,
    /// The form the request posted, as it was sent, when it posted one.
    #[serde(default)]
    posted: Option<String>,
    /// The position of the route that read the form, when a route and not
    /// an action answered it.
    #[serde(default)]
    form_route: Option<usize>,
}

/// Answer the server's question when this run was started for one, and end
/// the run; return when it was not.
pub(super) fn answer_when_asked(table: &RouteTable) {
    if std::env::var("CORVID_BROWSER_ANSWER").ok().as_deref() != Some("1") {
        return;
    }
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the browser's request could not be read: {error}")));
    }
    let request: BrowserRequest = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the browser's request does not read: {error}")));
    // A program that signs no one in has no way to offer and no configured
    // address; one that does builds them as signing in does.
    let (ways, public_base) = match table.identity.as_ref().filter(|identity| identity.signs_in()) {
        Some(_) => {
            let ctx = sign_in_context(table).unwrap_or_else(|reason| stop(reason));
            (browser_answers::sign_in_ways(ctx.providers.keys()), ctx.public_base_url.clone())
        }
        None => (Vec::new(), None),
    };
    let asked = Asked {
        loading_a_page: request.method == "GET",
        accept: request.accept.as_deref(),
        content_type: request.content_type.as_deref(),
        referer: request.referer.as_deref(),
        host: request.host.as_deref(),
        path: request.path.as_deref(),
    };
    let route_form = route_form_name(table, &request);
    let answered = Answered {
        status: request.status,
        content_type: request.answer_content_type.as_deref(),
        body: &request.body,
        action: request.action.as_deref().map(|action| (action, request.returned_error)),
        // What the action names in `requires`, from the route table, as
        // `corvid serve` reads it from the program.
        permissions: request.action.as_deref().map_or(&[], |action| table.action_permissions(action)),
        route_form: route_form.as_deref(),
    };
    let answer = refused_form_again(table, &request, &asked, public_base.as_deref())
        .map(|mut again| {
            // The form drawn again loads the script the form it replaces
            // loaded, by the rule `corvid serve` follows, so it is sent and
            // checked as that one is. The server passes the script's tag.
            if let (Some(page), Ok(tag)) = (again.page.as_mut(), std::env::var(crate::page_forms::FORMS_SCRIPT_TAG_ENV)) {
                crate::page_forms::attach_forms_script(page, &tag);
            }
            again
        })
        .or_else(|| browser_answers::for_browser(&asked, &answered, &ways, public_base.as_deref()));
    let Some(answer) = answer else {
        super::process_end::end_process(0);
    };
    let line = serde_json::to_string(&answer).unwrap_or_else(|error| stop(format!("the browser's answer does not write: {error}")));
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(line.as_bytes());
    let _ = out.flush();
    super::process_end::end_process(ANSWER_EXIT)
}

/// What a page calls the form a route read, as `corvid serve` calls it
/// (`crate::refused_form::route_form_name`): `None` when an action, or a
/// route that reads no form, answered, or the form posted is not kept.
/// Read only for an answer that may show it: a `202`.
fn route_form_name(table: &RouteTable, request: &BrowserRequest) -> Option<String> {
    let (None, Some(index), 202) = (request.action.as_deref(), request.form_route, request.status) else { return None };
    let plan = corvid_public_json::DecodePlan::from_text(table.form_plan(index)?)
        .unwrap_or_else(|reason| stop(format!("internal compiler error: a form does not read: {reason}")));
    let types = plan.types.iter().map(|ty| (ty.id, ty)).collect();
    let path = request.path.as_deref()?.split('?').next()?;
    let target = format!("{} {path}", request.method);
    Some(crate::refused_form::route_form_name(&table.forms(), &target, &plan.root, request.posted.as_deref().unwrap_or(""), &types))
}

/// A browser's form an action refused, drawn again holding what was typed,
/// as `corvid serve` draws it (`crate::refused_form`): the answer stays
/// `400`. `None` when the request was not a browser's form, or the form
/// cannot be drawn, so the page that says what to fix answers instead.
fn refused_form_again(table: &RouteTable, request: &BrowserRequest, asked: &Asked<'_>, public_base: Option<&str>) -> Option<browser_answers::BrowserAnswer> {
    use super::action_endpoint_exports::ActionForm;
    use crate::refused_form::{refused_form_page_among, FormInput};
    use corvid_public_json::DecodePlan;
    if request.status != 400 || !browser_answers::accepts_page(asked.accept) || !browser_answers::is_form(asked.content_type) {
        return None;
    }
    let read = |text: &str| DecodePlan::from_text(text).unwrap_or_else(|reason| stop(format!("internal compiler error: a form does not read: {reason}")));
    let refusal = serde_json::from_str(&request.body).unwrap_or(serde_json::Value::Null);
    let back = browser_answers::back_path(asked.referer, asked.host, public_base);
    // A route's form: drawn again at the address it was posted to.
    if let (None, Some(index)) = (request.action.as_deref(), request.form_route) {
        let plan = read(table.form_plan(index)?);
        let types = plan.types.iter().map(|ty| (ty.id, ty)).collect();
        let path = request.path.as_deref()?.split('?').next()?;
        let target = format!("{} {path}", request.method);
        let page = crate::refused_form::refused_route_form_page_among(&table.forms(), &target, &plan.root, request.posted.as_deref()?, &refusal, &back, &types)?;
        return Some(browser_answers::BrowserAnswer { status: 400, location: None, page: Some(page) });
    }
    let name = request.action.as_deref()?;
    let action = table.action(name)?;
    let (plans, input): (Vec<DecodePlan>, Option<Vec<&str>>) = match action.form()? {
        ActionForm::Record(plan) => (vec![read(plan)], None),
        ActionForm::Parameters(params) => (params.iter().map(|param| read(&param.plan)).collect(), Some(params.iter().map(|param| param.name.as_str()).collect())),
    };
    let types = plans.iter().flat_map(|plan| plan.types.iter()).map(|ty| (ty.id, ty)).collect();
    let input = match input {
        None => FormInput::Record(&plans[0].root),
        // Each parameter with the rule it is read holding, from the same
        // entry of the table, so the form draws what the server checks.
        Some(names) => FormInput::Parameters(
            names.into_iter().zip(&plans).map(|(param, plan)| crate::browser_forms::FormField::parameter(param, &plan.root, action.parameter_rule(param))).collect(),
        ),
    };
    let path = format!("{}{name}", corvid_types::action_input::ACTIONS_PATH);
    let page = refused_form_page_among(&table.forms(), name, &path, input, request.posted.as_deref()?, &refusal, &back, &types)?;
    Some(browser_answers::BrowserAnswer { status: 400, location: None, page: Some(page) })
}
