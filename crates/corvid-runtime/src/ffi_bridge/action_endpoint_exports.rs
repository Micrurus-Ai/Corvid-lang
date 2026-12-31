//! `POST /actions/<name>` in a built server's route runner, and the
//! person's record of each call (`docs/proposals/native-callers.md`).
//!
//! The server hands an action's call to the runner as it hands a route's:
//! the entry's position in the environment, and on standard input one line
//! of what the call's headers say ([`CallHead`]), then the body. The order
//! is `corvid serve`'s: the action's `requires` first, then the input
//! decoded through the action's types, then the call recorded for its
//! person and the `action` event, then the body.
//!
//! - The input's shape is the one the contract publishes
//!   (`corvid_types::action_input`): one parameter of a declared type is the
//!   whole input, anything else is one field per parameter, as JSON or a
//!   form. A refused input is answered in `corvid serve`'s words
//!   (`corvid_public_json::action_input_refusals`).
//! - A signed-in person's call is recorded in the activity store
//!   (`activity.sqlite` under `CORVID_SERVE_DATA_DIR`), from its request to
//!   how it ended, and the person reads it at `GET /__activity`
//!   (`crate::activity_feed`).
//! - An assistant presenting a person's grant (`Authorization: Bearer`) is
//!   checked by the grant, through the check `corvid serve` makes
//!   (`route_policy::enforce_grant`), and its call is recorded as the
//!   assistant's.
//! - A call that carries an `Idempotency-Key` is answered once
//!   (`retried_call_exports`).
//! - What a built server does not do yet is refused by name before the
//!   action runs: a grant that needs the person's confirmation, and a run
//!   receipt (`Prefer: respond-async`).
//! - A browser's form is answered with a page by the server, from this
//!   answer (`browser_answer_exports`).

#![deny(clippy::undocumented_unsafe_blocks)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use corvid_public_json::action_input_refusals as refusals;
use corvid_public_json::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules};
use corvid_public_json::request_text::field_cannot_be_text;
use corvid_public_json::sent_json::SentJson;
use corvid_public_json::UnknownFields;
use corvid_types::text_parameters::QueryFieldShape;
use serde::Deserialize;
use serde_json::{json, Value};

use super::route_runner_exports::{
    answer_envelope, answer_policy_refusal, answer_refused, answer_refused_envelope, answer_refused_input, authorization_trace, authorize, bad_request, form_pairs, now_ms, print_answer, request,
    session_store, stop, field_json, text_record_leaving_rules, text_refused, text_value, Credentials, PolicyEntry, QueryField, RouteTable,
};
use crate::activity::{ActivityRequest, ActivityStore, Execution, RequestedBy};

/// The start of the line on standard error that names the call's entry in
/// the activity store. The server keeps it, and ends that entry when it
/// stops the run from outside.
pub const ACTIVITY_LINE: &str = "corvid-activity: ";

/// The start of the line on standard error that says a call asking for a
/// run receipt (`Prefer: respond-async`) passed every check and its action
/// is about to run, followed by the run's new ID and the caller it is
/// bound to, as JSON (`{"run": .., "actor": .., "tenant": ..}`). The server answers the receipt when it
/// reads it, and the run goes on (`docs/proposals/run-receipts-on-a-built-server.md`).
pub const ADMITTED_LINE: &str = "corvid-admitted: ";

/// The start of the line on standard error that says the action's answer
/// is a declared error it returned, followed by the status the server
/// answers it with (`crate::action_status`). A browser's form is shown the
/// error instead of being sent back to its page.
pub const RETURNED_ERROR_LINE: &str = "corvid-returned-error: ";

/// Written after the status on a [`RETURNED_ERROR_LINE`] when the returned
/// error is a refusal (`Type.field.check(value)`), answered as a refused
/// input is (`corvid_public_json::returned_refusal`): a browser's form is
/// drawn again with what was typed, as for its own refused input, and not
/// shown an error, as `corvid serve` draws it.
pub const RETURNED_REFUSAL_MARK: &str = " refused";

/// An action, as the runner's table carries it.
#[derive(Deserialize)]
pub(super) struct ActionEntry {
    name: String,
    /// Whether the one input parameter, of a declared type, is the whole
    /// input.
    whole: bool,
    /// The input parameters, in order, callers left out.
    params: Vec<TextParam>,
    /// The fields of the whole input's record, read from a form.
    #[serde(default)]
    record: Vec<TextParam>,
    /// How the source offers the action to assistants, when it does.
    #[serde(default)]
    assistants: Option<corvid_ast::AssistantMode>,
    /// The action's form, as `form_for` draws it, for a browser whose form
    /// was refused.
    #[serde(default)]
    form: Option<ActionForm>,
    /// Whether a run can be undone by restoring the rows it wrote: a
    /// signed-in call records its changes and offers undo.
    #[serde(default)]
    reversible: bool,
    /// Whether the action answers a stream, which a keyed call may not ask
    /// to be answered once.
    #[serde(default)]
    stream: bool,
}

impl ActionEntry {

    /// The action's name, as the source declares it.
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    /// How the source offers the action to assistants, when it does.
    pub(super) fn assistants(&self) -> Option<corvid_ast::AssistantMode> {
        self.assistants
    }

    /// The action's form, when the compiler wrote it.
    pub(super) fn form(&self) -> Option<&ActionForm> {
        self.form.as_ref()
    }

    /// The `where` rule written on the input parameter `name`: the one the
    /// parameter is read holding, so a form drawn again draws it too.
    pub(super) fn parameter_rule(&self, name: &str) -> Option<&corvid_ast::Refinement> {
        self.params.iter().find(|param| param.name == name).and_then(|param| param.rule.as_ref())
    }
}

/// An action's form as the route table carries it: its one input record,
/// or one field per input parameter, each type by its decode plan text.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ActionForm {
    Record(String),
    Parameters(Vec<FormParameter>),
}

#[derive(Deserialize)]
pub(super) struct FormParameter {
    pub(super) name: String,
    pub(super) plan: String,
}

/// A parameter or field by name, with how it is written as text; `None`
/// when no single text value can carry its type.
#[derive(Deserialize)]
struct TextParam {
    name: String,
    shape: Option<QueryFieldShape>,
    /// The built-in rule written on an action's own parameter; a record's
    /// field carries its rule in the record's plan instead.
    #[serde(default)]
    rule: Option<corvid_ast::Refinement>,
}

/// What the call's headers say, on the first line of standard input.
#[derive(Deserialize, Default)]
struct CallHead {
    #[serde(flatten)]
    credentials: Credentials,
    #[serde(default)]
    content_type: Option<String>,
    /// The `Authorization: Bearer` token the call carries, a person's grant.
    #[serde(default)]
    bearer: Option<String>,
    /// Whether the server runs this call for an assistant, at its runner's
    /// word, from `POST /mcp`: set by the server alone, never from a header
    /// a client sends.
    #[serde(default)]
    assistant: bool,
    /// For an assistant's call that waits for the person: the confirmation
    /// it is held under. The call's input is checked, and the request kept
    /// for the person, in place of running the action.
    #[serde(default)]
    hold: Option<String>,
    /// For an assistant's call the person confirmed: the confirmation, and
    /// the history entry the call continues.
    #[serde(default)]
    confirmed: Option<ConfirmedCall>,
    /// What the assistant said about its call, as its `/mcp` request was
    /// read: set by the server alone, from its runner's word.
    #[serde(default)]
    said: Option<String>,
    /// Whether the call asks for a run receipt (`Prefer: respond-async`).
    #[serde(default)]
    respond_async: bool,
    /// How many bytes the call's body is, when the server says: it then
    /// keeps standard input open after the body, for the person's cancel of
    /// the run (`run_progress_exports::follow`), so the body is read by its
    /// length rather than to the end of the input.
    #[serde(default)]
    body_length: Option<u64>,
    /// The call's `Idempotency-Key`, when it carries one: its bytes as
    /// text, a byte that is not text standing as U+FFFD, which no key
    /// holds.
    #[serde(default)]
    idempotency_key: Option<String>,
    /// Whether a page called the action over the live socket, which its
    /// record names as `corvid serve` does.
    #[serde(default)]
    live: bool,
}

/// How an action's input was sent.
#[derive(Clone, Copy, PartialEq)]
enum Media {
    Json,
    Form,
    Other,
}

/// An assistant's call the person confirmed, as the server hands it over.
#[derive(Deserialize, Clone)]
struct ConfirmedCall {
    id: String,
    #[serde(default)]
    activity: Option<String>,
}

/// One call to an action: what its headers say and its body.
pub(super) struct ActionCall {
    head: CallHead,
    media: Media,
    body: Vec<u8>,
    /// The grant the call was admitted under: its id and its label.
    grant: Option<(String, String)>,
}

impl ActionCall {
    /// Whether the call presents a grant in place of a session.
    pub(super) fn presents_grant(&self) -> bool {
        self.head.bearer.is_some()
    }

    /// The grant the call presents, when it presents one.
    pub(super) fn bearer(&self) -> Option<&str> {
        self.head.bearer.as_deref()
    }

    /// The credentials the action's `requires` is checked with. A form
    /// carries its CSRF token in the reserved field when it sets no header.
    pub(super) fn credentials(&self) -> Credentials {
        let mut credentials = self.head.credentials.clone();
        if self.media == Media::Form && credentials.csrf_header.is_none() {
            credentials.csrf_header = std::str::from_utf8(&self.body).ok().and_then(form_csrf_token);
        }
        credentials
    }
}

/// The CSRF token a form carries in its reserved field, when it carries
/// one: a plain form cannot set the header.
pub(super) fn form_csrf_token(text: &str) -> Option<String> {
    lenient_pairs(text)
        .remove(corvid_types::action_input::CSRF_FORM_FIELD)
        .and_then(|values| values.into_iter().next())
        .filter(|token| !token.is_empty())
}

/// Form-encoded `text` by name, or nothing when it does not read: the CSRF
/// check comes before the input is refused, as under `corvid serve`.
fn lenient_pairs(text: &str) -> HashMap<String, Vec<String>> {
    corvid_text::form_values(text).unwrap_or_default()
}

fn read_line() -> String {
    let mut line = String::new();
    use std::io::BufRead;
    std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the request could not be read: {error}")));
    line
}

/// Read the call from standard input: the line of its headers, then its
/// body.
pub(super) fn read_call() -> ActionCall {
    let head = call_head(read_line().trim()).unwrap_or_else(|error| stop(error));
    let mut body = Vec::new();
    {
        use std::io::Read;
        let read = match head.body_length {
            Some(length) => std::io::stdin().lock().take(length).read_to_end(&mut body).and_then(|read| {
                if read as u64 == length {
                    Ok(read)
                } else {
                    Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, format!("{read} of its {length} bytes arrived")))
                }
            }),
            None => std::io::stdin().read_to_end(&mut body),
        };
        read.unwrap_or_else(|error| stop(format!("the call's body could not be read: {error}")));
    }
    ActionCall::with_body(head, body)
}

/// A call that is only its head, with no body: a check of who the caller
/// is reads no input (`run_check_exports`). The head is read as
/// [`read_call`] reads it.
pub(super) fn call_without_body(line: &str) -> Result<ActionCall, String> {
    Ok(ActionCall::with_body(call_head(line)?, Vec::new()))
}

fn call_head(line: &str) -> Result<CallHead, String> {
    serde_json::from_str(line).map_err(|error| format!("the call's headers do not read: {error}"))
}

impl ActionEntry {
    /// Whether one record is the action's whole input.
    pub(super) fn takes_one_record(&self) -> bool {
        self.whole
    }
}

impl ActionCall {
    fn with_body(head: CallHead, body: Vec<u8>) -> Self {
        let media_type = head.content_type.as_deref().and_then(|value| value.split(';').next()).unwrap_or("").trim().to_ascii_lowercase();
        let media = match media_type.as_str() {
            "application/json" => Media::Json,
            "application/x-www-form-urlencoded" => Media::Form,
            _ => Media::Other,
        };
        ActionCall { head, media, body, grant: None }
    }
}

/// Admit an assistant presenting a person's grant, as `corvid serve` does.
/// The call runs only where the grant, the source and the person all
/// agree: the grant is live and names the action at `allow`, the source
/// offers it with `assistants: allow`, and the person may call it now, read
/// fresh. The caller is that person.
pub(super) fn admit_grant(table: &RouteTable, entry: &ActionEntry, policy: Option<&PolicyEntry>, label: &str, call: &mut ActionCall) -> crate::route_policy::AuthorizedCaller {
    use corvid_ast::AssistantMode;
    use crate::DelegationMode;
    let token = call.head.bearer.clone().unwrap_or_default();
    // A program that signs no one in has no person a grant could act for.
    let Some(identity) = &table.identity else { answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED) };
    let policy = policy.map(PolicyEntry::as_ir).unwrap_or(corvid_ir::IrRoutePolicy { authenticated: false, roles: Vec::new(), permissions: Vec::new() });
    let route_path = label.split_once(' ').map_or(label, |(_, path)| path);
    let (caller, grant) = crate::route_policy::enforce_grant(&session_store(), &identity.role_permissions, &policy, route_path, &token, authorization_trace, now_ms())
        .unwrap_or_else(|refusal| answer_policy_refusal(refusal));
    match (grant.mode_for(&entry.name), entry.assistants) {
        (Some(DelegationMode::Allow), Some(AssistantMode::Allow)) => {}
        // A narrower mode is held for the person, which `/mcp` asks for.
        (Some(_), Some(_)) if call.head.hold.is_some() => {}
        (Some(_), Some(_)) => answer_envelope(403, crate::assistant_answers::confirmation_required(&entry.name)),
        _ => answer_envelope(403, refusals::not_granted(&entry.name)),
    }
    call.grant = Some((grant.id, grant.label));
    caller
}

/// Refuse a call asking for a run receipt with `status` and `body`, kept
/// out of every cache, as `corvid serve` refuses it
/// (`serve_cmd/action_runs.rs::refusal`).
fn refuse_privately(status: u16, body: Value) -> ! {
    let envelope = json!({
        "status": status,
        "location": Value::Null,
        "set_cookies": [],
        "headers": [["cache-control", "private, no-store"]],
        "body": { "json": body },
    });
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(envelope.to_string().as_bytes());
    let _ = out.flush();
    super::process_end::end_process(super::route_runner_exports::ANSWER_EXIT)
}

/// The call's input, read once.
enum Input {
    /// Read keeping each number's text, so a refused number is answered
    /// as it was sent, as `corvid serve` answers it.
    Json(SentJson),
    Form(HashMap<String, Vec<String>>),
}

static INPUT: OnceLock<Input> = OnceLock::new();

/// The inputs decoded so far, by parameter, in their public JSON form: what
/// the person's record keeps.
static INPUTS: Mutex<Vec<(String, Value)>> = Mutex::new(Vec::new());

/// Read the call's body as its media type says, refusing what the action
/// cannot read before any parameter is decoded.
fn input(entry: &ActionEntry, call: &ActionCall) -> Input {
    match call.media {
        Media::Json => {
            let sent = if call.body.is_empty() && entry.params.is_empty() {
                SentJson::from_value(json!({}))
            } else {
                SentJson::read(&call.body).unwrap_or_else(|error| bad_request("invalid_json", &error.to_string()))
            };
            let sent_as = if entry.whole { Sent::ActionJson } else { Sent::ActionParameter };
            if let Some(refused) = refusals::keys_given_twice(sent.repeated_keys(), sent_as) {
                answer_refused_input(&refused);
            }
            if !entry.whole {
                let Some(object) = sent.json().as_object() else { answer_refused(&refusals::input_not_an_object().to_json()) };
                if let Some(unknown) = object.keys().find(|key| !entry.params.iter().any(|param| param.name == **key)) {
                    answer_refused(&refusals::no_such_parameter(&entry.name, unknown).to_json());
                }
            }
            Input::Json(sent)
        }
        Media::Form => {
            let text = std::str::from_utf8(&call.body).unwrap_or_else(|_| bad_request("invalid_form", "form body must be UTF-8"));
            let mut given = form_pairs(text, "invalid_form");
            // The CSRF token and the form's number are the form's, not the
            // action's input, as under `corvid serve`.
            corvid_types::action_input::leave_out_form_own_fields(&mut given);
            if !entry.whole {
                if let Some(param) = entry.params.iter().find(|param| param.shape.is_none()) {
                    answer_refused_envelope(415, refusals::unsupported_media_type(&refusals::parameter_needs_json(&entry.name, &param.name, "form")));
                }
            }
            Input::Form(given)
        }
        Media::Other => answer_refused_envelope(415, refusals::unsupported_media_type(refusals::EXPECTED_MEDIA_TYPES)),
    }
}

/// The action's input parameter at `index` (callers left out), decoded
/// through the plan of its type from the call's JSON or form.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the parameter's type.
#[no_mangle]
pub unsafe extern "C" fn corvid_action_input(index: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `plan`, `plan_len` and `typeinfos` describe the parameter's
    // type, as this function's `# Safety` requires, which is
    // what a held argument is decoded by.
    if let Some(bits) = unsafe { super::held_run_exports::next_argument(plan, plan_len, typeinfos) } {
        return bits;
    }
    let request = request();
    let (Some(entry), Some(call)) = (request.action_entry(), request.action.as_ref()) else {
        stop("internal compiler error: an action's input was read outside an action's call".into())
    };
    let param = entry.params.get(index as usize).unwrap_or_else(|| stop(format!("internal compiler error: `{}` has no input parameter {index}", entry.name)));
    let bits = match INPUT.get_or_init(|| input(entry, call)) {
        Input::Json(sent) if entry.whole => {
            let (decoded, passed) = corvid_public_json::leaving_calc_rules_and_listing_them(|| {
                // SAFETY: `plan`, `plan_len` and `typeinfos` describe the parameter's
                // type, as this function's `# Safety` requires.
                sent.reading(|json| unsafe { super::typed_json::native_value_from_json_every_refusal(json, plan, plan_len, typeinfos) })
            });
            match decoded {
                Ok(bits) => bits,
                // Every refused value, a calc rule's among them.
                // SAFETY: as above; the one plan passed over is this one.
                Err(error) => unsafe {
                    super::decoded_rules::answer_refused_with_rules(
                        refusals::whole_input_refusal(&error),
                        Sent::ActionJson,
                        &[super::decoded_rules::PassedOverIn::new(passed, plan, plan_len, typeinfos)],
                        super::decoded_rules::input_rule_not_checked,
                    )
                },
            }
        }
        Input::Json(sent) => {
            // A value left to a calc rule is listed under this parameter,
            // and placed after the refusals of the parameters before it,
            // as `corvid serve` lists it: if any parameter is refused, the
            // rules of every value passed over are run when the call begins.
            let before = REFUSED.lock().unwrap().len();
            let (decoded, mut passed) = corvid_public_json::leaving_calc_rules_and_listing_them(|| {
                corvid_public_json::passing_over_under(&param.name, || {
                    // SAFETY: `plan`, `plan_len` and `typeinfos` describe the parameter's
                    // type, as this function's `# Safety` requires.
                    sent.reading(|json| unsafe { super::typed_json::native_parameter_from_json_every_refusal(json.get(&param.name), param.rule.as_ref(), plan, plan_len, typeinfos) })
                })
            });
            for one in &mut passed {
                one.refused_before += before;
            }
            PASSED.lock().unwrap().push(super::decoded_rules::PassedOverIn::new(passed, plan, plan_len, typeinfos));
            match decoded {
                Ok(bits) => bits,
                // Held, so every parameter is read and every refused one is
                // answered together when the call begins, as `corvid serve`
                // answers. The handler is never called, so the placeholder
                // is never read.
                Err(error) => {
                    REFUSED.lock().unwrap().extend(refusals::parameter_refusals(&param.name, &error));
                    return 0;
                }
            }
        }
        Input::Form(given) if entry.whole => {
            let fields: Vec<QueryField> = entry
                .record
                .iter()
                .map(|field| match field.shape {
                    Some(shape) => QueryField { name: field.name.clone(), shape },
                    None => bad_request("invalid_form", &field_cannot_be_text("form", &field.name)),
                })
                .collect();
            // SAFETY: `plan`, `plan_len` and `typeinfos` describe the parameter's
            // type, as this function's `# Safety` requires.
            unsafe { text_record_leaving_rules(&fields, given, Sent::ActionForm, UnknownFields::Reject, plan, plan_len, typeinfos, super::decoded_rules::form_rule_not_checked) }
        }
        Input::Form(given) => {
            let shape = param.shape.unwrap_or_else(|| stop(format!("internal compiler error: `{}` was read from a form", param.name)));
            let field = QueryField { name: param.name.clone(), shape };
            // A text not of the parameter's type is held, as a refused JSON
            // parameter is, so every parameter is read and every refused
            // one is answered together when the call begins.
            // JSON not a value of the parameter's type (a `Decimal`'s or a
            // time's exact text, a choice's variant) is held the same way,
            // as serve holds it.
            // SAFETY: `plan`, `plan_len` and `typeinfos` describe the parameter's
            // type, as this function's `# Safety` requires.
            let why_not = |json: &Value| unsafe { super::text_reads_as_its_type::why_text_is_not_the_plans_type(plan, plan_len, json) };
            let read = field_json(&field, given).and_then(|json| match why_not(&json) {
                Some(why) => Err(why),
                None => Ok(json),
            });
            let json = match read {
                Ok(json) => json,
                Err(why) => {
                    // Named as the JSON decoder names it, as `corvid serve` does.
                    // SAFETY: as above.
                    let read_plan = unsafe { super::typed_json::cached_plan(plan, plan_len) };
                    let type_name = corvid_public_json::text_type_name(&read_plan.root, &read_plan.types_by_id());
                    REFUSED.lock().unwrap().push(text_refused(&field, given, |json| why_not(json).is_none(), Sent::ActionForm, why.in_a_place_held_to(param.rule.as_ref()), &type_name, None));
                    return 0;
                }
            };
            // The parameter's own rule, held as `corvid serve` holds it
            // (`request_text::refused_by_rule`): a list is refused whole,
            // so it names no one text.
            // SAFETY: as above.
            if let Some(error) = unsafe { super::typed_json::parameter_rule_violation(param.rule.as_ref(), plan, plan_len, &json) } {
                let raw = match field.shape {
                    QueryFieldShape::Repeated(_) => None,
                    _ => given.get(&param.name).and_then(|texts| texts.first()).map(String::as_str),
                };
                REFUSED.lock().unwrap().push(Refused::text_by_rule(Sent::ActionForm, &param.name, raw, &error, None));
                return 0;
            }
            // SAFETY: as above.
            leaving_rules(|| unsafe { text_value(&field, given, "invalid_form", plan, plan_len, typeinfos) })
        }
    };
    // Its calc rules run once every input is decoded, as `corvid serve`
    // runs them.
    let place = if entry.whole { "" } else { param.name.as_str() };
    // SAFETY: `bits` is the value just decoded through this plan, which
    // describes the parameter's type.
    unsafe { super::decoded_rules::keep_action_input(bits, plan, plan_len, typeinfos, place) };
    // What the record keeps is the decoded value in its public form, as
    // every client reads it, not the text as it was sent.
    // SAFETY: as above; the value is still alive.
    let kept = unsafe { super::typed_json::native_value_to_json(bits, plan, plan_len, typeinfos) }.unwrap_or(Value::Null);
    INPUTS.lock().unwrap().push((param.name.clone(), kept));
    bits
}

/// Decode with the calc rules left to the runner, which holds the call's
/// inputs to them before the action runs.
fn leaving_rules<R>(decode: impl FnOnce() -> R) -> R {
    corvid_public_json::leaving_calc_rules_to_the_caller(decode)
}

/// Every refused parameter's refusals, held while the remaining parameters
/// are read.
static REFUSED: Mutex<Vec<Refused>> = Mutex::new(Vec::new());

/// The values each JSON parameter's decode left to a calc rule: their
/// rules are run when a parameter is refused, so the answer names every
/// refused value, whichever kind of rule refused it.
static PASSED: Mutex<Vec<super::decoded_rules::PassedOverIn>> = Mutex::new(Vec::new());

/// The call's entry in the activity store, while the run has not ended it.
static ACTIVITY: Mutex<Option<(ActivityStore, String)>> = Mutex::new(None);

/// The rows a reversible action's run changes, recorded by every table
/// write while the run lasts, as `corvid serve` gives such a run's runtime
/// a change log. A route runner serves one call, so the log is the
/// process's.
static CHANGES: OnceLock<std::sync::Arc<crate::change_log::ChangeLog>> = OnceLock::new();

/// The change log of the reversible action this run serves, if it is one.
pub(super) fn change_log() -> Option<std::sync::Arc<crate::change_log::ChangeLog>> {
    CHANGES.get().cloned()
}

/// The activity store beside the sessions, under `CORVID_SERVE_DATA_DIR`,
/// writing for the server start that started this runner
/// (`unanswered_calls::for_runner`), so a call it leaves unanswered is
/// ended when that start ends.
pub(super) fn activity_store() -> Result<ActivityStore, String> {
    let data_dir = crate::data_dir::from_environment()?.ok_or("CORVID_SERVE_DATA_DIR is not set")?;
    ActivityStore::open(data_dir.join("activity.sqlite")).map(crate::unanswered_calls::for_runner).map_err(|error| error.to_string())
}

/// The input is decoded: admit the call. A signed-in person's call is
/// recorded, its execution pending, and the `action` event is written, as
/// `corvid serve` does before the body runs. Returns 0.
#[no_mangle]
pub extern "C" fn corvid_action_begin() -> i64 {
    // A held request's call was recorded when it was made; its run is
    // recorded by the decision that releases it.
    if super::held_run_exports::running() {
        return 0;
    }
    let request = request();
    let (Some(entry), Some(call)) = (request.action_entry(), request.action.as_ref()) else {
        stop("internal compiler error: an action began outside an action's call".into())
    };
    // An action with no input parameters still reads its body, so a body it
    // cannot read is refused.
    let input = INPUT.get_or_init(|| input(entry, call));
    // How the input was sent, which names the code it is refused under.
    let sent = match call.media {
        Media::Form => Sent::ActionForm,
        _ if entry.whole => Sent::ActionJson,
        _ => Sent::ActionParameter,
    };
    let mut every = std::mem::take(&mut *REFUSED.lock().unwrap());
    // A form's fields that are no parameter, after every refused one, as
    // `corvid serve` lists them. A whole record's are found when it is
    // read (`text_record`).
    if let (Input::Form(given), false) = (input, entry.whole) {
        let declares = |name: &str| entry.params.iter().any(|param| param.name == name);
        every.extend(corvid_public_json::request_text::undeclared_fields(given, Sent::ActionForm, UnknownFields::Reject, &entry.name, declares));
    }
    every.truncate(corvid_public_json::MOST_REFUSED);
    if let Some(refused) = RefusedInput::new(error_code(sent, WhichRules::BuiltIn), every) {
        let passed = std::mem::take(&mut *PASSED.lock().unwrap());
        // SAFETY: each value passed over was listed by `corvid_action_input`
        // with the plan the compiler passed it, which lives as long as the
        // program.
        unsafe { super::decoded_rules::answer_refused_with_rules(refused, sent, &passed, super::decoded_rules::rule_not_checked_for(sent)) }
    }
    super::decoded_rules::hold_action_inputs(sent);
    // An assistant's call that waits for the person is kept for them now,
    // its input checked, and never runs here.
    if let Some(confirmation) = &call.head.hold {
        hold_for_the_person(entry, request.caller.as_ref(), call, confirmation);
    }
    if call.head.idempotency_key.is_some() && request.table().retries_answered_ms.is_none() {
        bad_request(refusals::RETRIES_NOT_DECLARED.0, refusals::RETRIES_NOT_DECLARED.1);
    }
    // A stream is sent as it is made, and is not kept to be sent again.
    if call.head.idempotency_key.is_some() && entry.stream {
        let (error, detail) = crate::answered_calls::RETRY_KEY_ON_A_STREAM;
        bad_request(error, detail);
    }
    // A retried call is answered once, by the store `corvid serve` keeps,
    // before any run is admitted: a retry of a call that asked for a run
    // receipt is given that receipt again, never a second run.
    if let Some(key) = &call.head.idempotency_key {
        let actor = request.caller.as_ref().map(|caller| caller.actor.id.as_str());
        super::retried_call_exports::admit(request.table().retries_answered_ms, &entry.name, actor, key, call.head.content_type.as_deref().unwrap_or(""), &call.body);
    }
    // A call asking for a run receipt is answered with one once every
    // check has passed; the action then runs as it would have. A run is
    // bound to the person who starts it, so a call without a sign-in has
    // no one to bind it to, as under `corvid serve`.
    if call.head.respond_async {
        // Bound by the action's own policy, as under `corvid serve`: an
        // action that lets anyone in gives no receipt, even to a person
        // who happens to be signed in. An assistant's grant always names
        // its person.
        let signed_in = call.presents_grant() || request.requires_sign_in();
        let Some(caller) = request.caller.as_ref().filter(|_| signed_in) else {
            refuse_privately(400, json!({ "error": crate::run_receipts::NEEDS_SIGN_IN, "detail": crate::run_receipts::needs_sign_in_detail(&entry.name) }))
        };
        let run = crate::run_receipts::new_run_id();
        // Its receipt is its answer: the request's limit covers reaching
        // it, not the run that goes on after it (`request_deadline`).
        super::request_deadline::answer_or_wait();
        eprintln!("{ADMITTED_LINE}{}", json!({ "run": run, "actor": caller.actor.id, "tenant": caller.actor.tenant_id }));
        super::run_progress_exports::follow(&run, call.head.body_length.is_some());
    }
    if let Some(caller) = &request.caller {
        let inputs: serde_json::Map<String, Value> = INPUTS.lock().unwrap().iter().cloned().collect();
        // A confirmed call continues the entry made when it was held.
        let continued = call.head.confirmed.as_ref().and_then(|confirmed| confirmed.activity.clone());
        let recorded = activity_store().and_then(|store| {
            if let Some(id) = continued {
                return Ok((store, id));
            }
            let requested_by = match &call.grant {
                Some((id, label)) => RequestedBy::Assistant { delegation: Some(id.clone()), label: Some(label.clone()) },
                None if call.head.assistant => RequestedBy::Assistant { delegation: None, label: None },
                None => RequestedBy::Person,
            };
            let assistant_asked = matches!(requested_by, RequestedBy::Assistant { .. });
            let id = store
                .record(&ActivityRequest {
                    tenant_id: caller.actor.tenant_id.clone(),
                    actor_id: caller.actor.id.clone(),
                    action: entry.name.clone(),
                    requested_by,
                    inputs: Value::Object(inputs),
                    requested_ms: now_ms(),
                })
                .map_err(|error| error.to_string())?;
            // What an assistant said about its call, in its own words, as
            // `corvid serve` keeps it. A store failure here is logged and
            // never stops the work.
            if let (true, Some(said)) = (assistant_asked, call.head.said.as_deref()) {
                if let Err(error) = store.set_assistant_said(&id, said) {
                    say!("corvid: the activity store failed: {error}");
                }
            }
            Ok((store, id))
        });
        match recorded {
            Ok((store, id)) => {
                eprintln!("{ACTIVITY_LINE}{id}");
                *ACTIVITY.lock().unwrap() = Some((store, id));
                // A reversible action's run records the rows it changes, so
                // the person can undo it.
                if entry.reversible {
                    let _ = CHANGES.set(crate::change_log::ChangeLog::new());
                }
            }
            // The history must not stop the work, as under `corvid serve`.
            Err(reason) => say!("corvid: the activity store failed: {reason}"),
        }
    }
    if let Some(runtime) = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()) {
        let mut event = json!({
            "action": entry.name,
            "actor": request.caller.as_ref().map(|caller| caller.actor.id.clone()),
            "tenant": request.caller.as_ref().map(|caller| caller.actor.tenant_id.clone()),
            "surface": if call.head.live { "live" } else { "http" },
        });
        if let Some(confirmed) = &call.head.confirmed {
            // The person's own confirmation, as `corvid serve` traces it.
            let caller = request.caller.as_ref().map(|caller| caller.actor.id.clone()).unwrap_or_default();
            let (name, trace) = crate::assistant_confirmations::trace(&confirmed.id, &entry.name, &caller, "confirmed");
            runtime.emit_host_event(name, trace);
            event["surface"] = json!("assistant");
            event["confirmation"] = json!(confirmed.id);
            if let Some(activity) = &confirmed.activity {
                event["activity"] = json!(activity);
            }
        } else if call.grant.is_some() || call.head.assistant {
            event["surface"] = json!("assistant");
            event["mode"] = json!("allow");
            if let Some(said) = &call.head.said {
                event["assistant_said"] = json!(said);
            }
        }
        if let Some((id, label)) = &call.grant {
            event["delegation"] = json!(id);
            event["label"] = json!(label);
        }
        runtime.emit_host_event("action", event);
    }
    0
}

/// Keep an assistant's call for the person to confirm, under
/// `confirmation`, through the code `corvid serve` keeps it with, and answer
/// what the assistant is told. The inputs are kept as the action's own
/// input decoder reads them back: the whole-input record, or one field per
/// parameter.
fn hold_for_the_person(entry: &ActionEntry, caller: Option<&crate::route_policy::AuthorizedCaller>, call: &ActionCall, confirmation: &str) -> ! {
    let Some(caller) = caller else { stop("internal compiler error: a call held for the person names no person".into()) };
    let inputs: Vec<(String, Value)> = INPUTS.lock().unwrap().clone();
    let shown = Value::Object(inputs.iter().cloned().collect());
    let kept = match (entry.whole, inputs.first()) {
        (true, Some((_, record))) => record.clone(),
        _ => shown.clone(),
    };
    let store = activity_store().unwrap_or_else(|error| stop(error));
    let asked = crate::assistant_confirmations::Asked {
        id: confirmation.to_string(),
        action: &entry.name,
        tenant_id: &caller.actor.tenant_id,
        actor_id: &caller.actor.id,
        shown_inputs: shown,
        kept_inputs: kept,
        grant: call.grant.as_ref().map(|(id, label)| (id.as_str(), label.as_str())),
        now_ms: now_ms(),
    };
    let (answer, done) = crate::assistant_confirmations::hold_saying(&store, asked, call.head.said.as_deref());
    if let Some(runtime) = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()) {
        for (event, trace) in done.traces {
            runtime.emit_host_event(event, trace);
        }
    }
    for failure in done.store_failures {
        say!("corvid: the activity store failed: {failure}");
    }
    answer_envelope(200, answer)
}

/// The action answered with success: a reversible run's changes are kept
/// on its entry and undo is offered, by the store's one rule.
fn offer_undo() {
    let Some(log) = CHANGES.get() else { return };
    if let Some((store, id)) = ACTIVITY.lock().unwrap().as_ref() {
        if let Err(error) = store.offer_undo(id, log) {
            say!("corvid: the activity store failed: {error}");
        }
    }
}

/// End the call's entry with `execution`, once, and charge it what the run
/// spent on models.
fn end_activity(execution: impl FnOnce() -> Execution) {
    if let Some((store, id)) = ACTIVITY.lock().unwrap().take() {
        if let Err(error) = store.set_execution(&id, &execution()) {
            say!("corvid: the activity store failed: {error}");
        }
        charge(&store, &id);
    }
}

/// Charge entry `id` what this run spent on models, by the rule `corvid
/// serve` charges a run with ([`RunCost::of`] over the ledger's totals).
/// A runner serves one call, so the process's usage ledger holds this
/// run's calls and no other's: the same records the trace's `llm.usage`
/// events carry. Every run is charged, whatever it ended in: a failed
/// run's model calls were paid for too.
fn charge(store: &ActivityStore, id: &str) {
    if let Err(error) = store.charge(id, &this_runs_cost()) {
        say!("corvid: the activity store failed: {error}");
    }
}

/// What this process's run spent on models, by the rule `corvid serve`
/// charges a run with ([`RunCost::of`] over the usage ledger's totals). A
/// runner serves one run, so the ledger holds its calls and no other's. A
/// call served from a held request's record was paid for by the run that
/// made it and is not in the ledger.
pub(super) fn this_runs_cost() -> crate::activity::RunCost {
    let spent = crate::usage::LlmUsageLedger::new();
    // A run that never started the runtime made no model call: it spent
    // exactly nothing, and is charged that.
    if let Some(runtime) = super::state::bridge_if_initialized().map(|bridge| bridge.corvid_runtime()) {
        for record in runtime.llm_usage_records() {
            spent.record(record);
        }
    }
    crate::activity::RunCost::of(&spent.totals())
}

/// The call waits for a reviewer: its entry names the approval, pending,
/// and its execution stays pending until the approval is decided, as
/// `corvid serve` records it.
pub(super) fn waits_for_approval(approval_id: &str) {
    if let Some((store, id)) = ACTIVITY.lock().unwrap().take() {
        let approval = crate::activity::Approval { id: approval_id.to_string(), status: "pending".into(), reviewer: None, at_ms: None };
        if let Err(error) = store.set_approval(&id, &approval) {
            say!("corvid: the activity store failed: {error}");
        }
        // The run up to its approval is charged now, as `corvid serve`
        // charges every run when it ends.
        charge(&store, &id);
    }
}

/// The action's answer: recorded on the call's entry, then printed for the
/// server as a route's is. An `Err` it returns is answered with the status
/// its entry in the route table gives the case (`crate::action_status`).
/// Returns 0.
///
/// # Safety
/// `value` must be a live value of the plan's root type; `plan`, `plan_len`
/// and `typeinfos` as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_action_answered(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> i64 {
    // SAFETY: `value` is a live value of the plan's root type, and the plan
    // and its typeinfos are as `corvid_json_decode_typed` takes them, as
    // this function's `# Safety` requires.
    let answer = unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|reason| stop(format!("the action's answer has no public JSON form: {reason}")));
    let error_status = super::route_runner_exports::returned_error_status(&answer);
    let declared_error = error_status.is_some();
    if super::held_run_exports::running() {
        super::held_run_exports::answered(answer, declared_error, None);
        return 0;
    }
    if !declared_error {
        offer_undo();
    }
    end_activity(|| Execution::answered(answer.clone(), declared_error, now_ms()));
    // A returned refusal is answered as a refused input is, by the one
    // writer of refusals; an action's input is its request's body, however
    // it was sent.
    if let Some((status, refused)) = super::route_runner_exports::returned_refusal(&answer, Sent::ActionParameter) {
        say_returned_refusal(status);
        print_answer(&refused.to_json_text());
        return 0;
    }
    // Said before the answer is complete, which is when the server answers.
    if let Some(status) = error_status {
        say_returned_error(status);
    }
    print_answer(&answer.to_string());
    0
}

/// The action answers a stream, now opening: a reversible run's changes so
/// far are offered for undo, and the call's record stays pending until the
/// stream ends ([`stream_ended`]), as `corvid serve` records it.
pub(super) fn answers_a_stream() {
    if super::held_run_exports::running() || ACTIVITY.lock().unwrap().is_none() {
        return;
    }
    offer_undo();
}

/// The action's stream ended `ended` after `items_sent` items: its call's
/// record says so, by the store's one rule ([`Execution::streamed`]).
pub(super) fn stream_ended(ended: &crate::activity::StreamEnded, items_sent: u64) {
    // A stream its run's person stopped part-way is recorded as their stop,
    // with the items sent, never as the failure it surfaced as, by the rule
    // `corvid serve` records it by.
    let cancel_requested = super::run_progress_exports::cancel_requested();
    end_activity(|| Execution::stream_ended(ended, items_sent, cancel_requested, now_ms()));
}

/// Tell the server the answer is a returned error, answered `error_status`
/// ([`RETURNED_ERROR_LINE`]).
pub(super) fn say_returned_error(error_status: u16) {
    eprintln!("{RETURNED_ERROR_LINE}{error_status}");
}

/// Tell the server the answer is a returned refusal, answered
/// `error_status` as a refused input ([`RETURNED_REFUSAL_MARK`]).
pub(super) fn say_returned_refusal(error_status: u16) {
    eprintln!("{RETURNED_ERROR_LINE}{error_status}{RETURNED_REFUSAL_MARK}");
}

/// The run is stopping without an answer: end the call's entry with the
/// sentence its caller is given, a declared limit's own or the general one.
pub(super) fn call_stopped(typed: Option<crate::public_failure_text::TypedStop>) {
    end_activity(|| {
        let detail = match typed {
            Some(stop) => stop.detail(),
            None => crate::public_failure_text::HANDLER_FAILED.1.to_string(),
        };
        Execution::failed_to_answer(&detail, now_ms())
    });
}

/// The person who started the run cancelled it, and it stopped: the call's
/// entry says so, by the store's one rule, as `corvid serve` records it.
pub(super) fn call_stopped_by_person() {
    end_activity(|| Execution::stopped_by_person(now_ms()));
}

/// Set with `CORVID_ACTIVITY_END` for a call whose stream had opened: how
/// many items the server relayed to its caller.
pub const ACTIVITY_END_ITEMS_ENV: &str = "CORVID_ACTIVITY_END_ITEMS";

/// Set with `CORVID_ACTIVITY_END` when the call's caller left: with
/// [`ACTIVITY_END_ITEMS_ENV`] its stream had opened, and without it, it was
/// a plain call its server stopped when the caller went away.
pub const ACTIVITY_END_CALLER_LEFT_ENV: &str = "CORVID_ACTIVITY_END_CALLER_LEFT";

/// What the runner ending a call prints when it ended it, and so the call
/// was still pending; nothing when the run had ended it first.
pub const ACTIVITY_ENDED_LINE: &str = "corvid-activity-ended";

/// What the server asks of the runner outside any route: the person's
/// feed, or the end of a call whose run it stopped. Each is answered here
/// and ends the run; any other run returns.
pub(super) fn answer_outside_a_route(table: &RouteTable) {
    super::retried_call_exports::keep_when_asked(table.retries_answered_ms);
    if let Ok(id) = std::env::var("CORVID_ACTIVITY_END") {
        end_stopped_call(&id);
    }
    if std::env::var("CORVID_ACTIVITY_FEED").ok().as_deref() == Some("1") {
        answer_feed(table);
    }
}

/// End the entry `id` of a call whose run the server stopped (it ran past
/// its time, or ended without answering), with the sentence the server
/// answered its caller. An entry the run ended itself is left as it is.
fn end_stopped_call(id: &str) -> ! {
    let detail = std::env::var("CORVID_ACTIVITY_END_DETAIL").unwrap_or_else(|_| crate::public_failure_text::HANDLER_FAILED.1.to_string());
    // A call whose stream had opened ends as a stream: its caller left, or
    // its run stopped after sending `items_sent` items.
    let execution = match std::env::var(ACTIVITY_END_ITEMS_ENV).ok().and_then(|items| items.parse::<u64>().ok()) {
        Some(items_sent) => {
            let ended = if std::env::var(ACTIVITY_END_CALLER_LEFT_ENV).is_ok() {
                crate::activity::StreamEnded::CallerLeft
            } else {
                crate::activity::StreamEnded::Failed { detail }
            };
            Execution::streamed(&ended, items_sent, now_ms())
        }
        None if std::env::var(ACTIVITY_END_CALLER_LEFT_ENV).is_ok() => Execution::caller_left(now_ms()),
        None => Execution::failed_to_answer(&detail, now_ms()),
    };
    match activity_store().and_then(|store| store.end_if_pending(id, &execution).map_err(|error| error.to_string())) {
        Ok(ended) => {
            if ended {
                println!("{ACTIVITY_ENDED_LINE}");
            }
            super::process_end::end_process(0)
        }
        Err(reason) => {
            say!("corvid: the activity store failed: {reason}");
            super::process_end::end_process(1)
        }
    }
}

/// A feed request, as the server hands it over on one line of standard
/// input: the entry asked for, when it is one, the raw query, and the
/// caller's credentials.
#[derive(Deserialize)]
struct FeedRequest {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    query_string: String,
    /// `POST /__activity/<id>/undo`: undo the entry's change.
    #[serde(default)]
    undo: bool,
    #[serde(flatten)]
    credentials: Credentials,
}

/// Answer `GET /__activity` or `GET /__activity/<id>` for the signed-in
/// person, from the answers `corvid serve` gives (`crate::activity_feed`),
/// as one answer envelope.
fn answer_feed(table: &RouteTable) -> ! {
    use crate::activity_feed::{self, ListQuery};
    let feed: FeedRequest = serde_json::from_str(read_line().trim()).unwrap_or_else(|error| stop(format!("the feed request does not read: {error}")));
    // A program that signs no one in has no person to answer.
    if table.identity.is_none() {
        answer_policy_refusal(crate::route_policy::PolicyRefusal::UNAUTHENTICATED);
    }
    let signed_in = PolicyEntry { authenticated: true, roles: Vec::new(), permissions: Vec::new() };
    if feed.undo {
        answer_undo(table, &signed_in, feed);
    }
    let caller = authorize(table, &signed_in, "GET /__activity", feed.credentials);
    let (tenant, actor) = (&caller.actor.tenant_id, &caller.actor.id);
    let answer = match activity_store() {
        Err(reason) => activity_feed::store_failure(crate::errors::RuntimeError::Other(reason)),
        Ok(store) => match &feed.id {
            Some(id) => activity_feed::get(&store, tenant, actor, id),
            None => match ListQuery::from_values(&form_pairs(&feed.query_string, "invalid_query")) {
                Ok(query) => activity_feed::list(&store, tenant, actor, &query),
                Err(refused) => refused,
            },
        },
    };
    answer_envelope(answer.status, answer.body)
}

/// Answer `POST /__activity/<id>/undo` as `corvid serve` does: the person
/// signed in, their own entry offering undo, their authority for its action
/// now, since undoing is calling it again, then the runtime's undo over the
/// program's declared tables (`crate::tables::undo_changes`).
fn answer_undo(table: &RouteTable, signed_in: &PolicyEntry, feed: FeedRequest) -> ! {
    use crate::activity_feed;
    let id = feed.id.clone().unwrap_or_else(|| stop("an undo request names no activity entry".into()));
    let caller = authorize(table, signed_in, &format!("POST /__activity/{id}/undo"), feed.credentials.clone());
    let (tenant, actor) = (caller.actor.tenant_id.clone(), caller.actor.id.clone());
    let store = match activity_store() {
        Ok(store) => store,
        Err(reason) => {
            let answer = activity_feed::store_failure(crate::errors::RuntimeError::Other(reason));
            answer_envelope(answer.status, answer.body)
        }
    };
    let answered = |answer: activity_feed::FeedAnswer| -> ! { answer_envelope(answer.status, answer.body) };
    let action = activity_feed::undo_requested(&store, &tenant, &actor, &id).unwrap_or_else(|answer| answered(answer));
    let Some((label, policy)) = table.action_route(&action) else {
        answered(activity_feed::not_undoable("the action no longer exists"))
    };
    if let Some(policy) = policy {
        authorize(table, policy, label, feed.credentials);
    }
    let changes = activity_feed::changes_to_undo(&store, &id).unwrap_or_else(|answer| answered(answer));
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let tables = table.checked_tables().to_vec();
    let outcome = super::wait(&state.tokio_handle(), async move { crate::tables::undo_changes(&runtime, &tables, &changes).await });
    answered(activity_feed::undo_answered(&store, &tenant, &actor, &id, outcome, now_ms()))
}
