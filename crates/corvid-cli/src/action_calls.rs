//! Calling a declared `action` from outside Corvid code: what each
//! action takes, and its input decoded from JSON or from text. `corvid
//! serve` (`POST /actions/<name>`, the assistant endpoint) and `corvid
//! act` all read through here, so every surface accepts and refuses the
//! same input.
//!
//! The input's shape comes from `corvid_types::action_input`, the rule
//! the contract and OpenAPI publish: one parameter of a declared type is
//! the whole input, anything else is one field per parameter. A `Caller`
//! parameter is never input.

use std::collections::HashMap;
use std::sync::Arc;

use corvid_driver::Value;
use corvid_ir::{IrRoutePolicy, IrType};
use corvid_public_json::action_input_refusals::keys_given_twice;
use corvid_public_json::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules};
use corvid_resolve::DefId;
use corvid_types::action_input::{is_caller, whole_input_type, ACTIONS_PATH};
use corvid_types::Type;
use corvid_vm::UnknownFields;

use crate::request_text::{record_from_values, urlencoded_value};

/// What one action needs at call time, whichever surface calls it.
pub(crate) struct ActionEndpoint {
    pub(crate) name: String,
    pub(crate) agent: String,
    pub(crate) path: String,
    pub(crate) policy: IrRoutePolicy,
    /// Who decides an `approve` the body reaches; the checker requires it
    /// whenever one can be reached.
    pub(crate) approval: Option<corvid_ast::ApprovalSpec>,
    /// The `assistants:` line, when an assistant is offered the action.
    pub(crate) assistants: Option<corvid_ast::AssistantExposure>,
    /// The input parameters, callers left out.
    pub(crate) params: Vec<(String, Type)>,
    /// Each input parameter's own `where` rule, in the order of `params`:
    /// a parameter is read holding it, so a value that breaks it is a
    /// refused input and never a call that fails when it starts, and a
    /// refused form draws each parameter's control holding it
    /// (`corvid_runtime::refused_form::FormInput::Parameters`).
    pub(crate) rules: Vec<Option<corvid_ast::Refinement>>,
    pub(crate) whole_input: Option<Type>,
    /// For each declared parameter, in order: whether it is the caller.
    pub(crate) callers: Vec<bool>,
    /// Whether a run can be undone by restoring the rows it wrote: every
    /// tool it can reach is reversible, and nothing it reaches is a call the
    /// strict walk cannot see (agent activity AA-2).
    pub(crate) reversible: bool,
    /// The action can reach a `with batch` prompt, so it runs as a durable
    /// job and is called only for a run receipt (durable action runs
    /// DR-1). Read from the contract, which decides it.
    pub(crate) durable: bool,
    /// The action answers a `Stream`, sent as it is made: a call to it
    /// takes no `Idempotency-Key`, since a stream is not kept to be sent
    /// again (`corvid_runtime::answered_calls::RetryRefusal::KeyOnAStream`).
    pub(crate) streams: bool,
}

/// Every declared action.
pub(crate) fn catalog(ir: &corvid_ir::IrFile) -> anyhow::Result<Vec<Arc<ActionEndpoint>>> {
    catalog_marking_durable(ir, &|_| false)
}

/// Every declared action, each marked durable when `durable` says so: the
/// served contract's `progress.durable`.
pub(crate) fn catalog_marking_durable(ir: &corvid_ir::IrFile, durable: &dyn Fn(&str) -> bool) -> anyhow::Result<Vec<Arc<ActionEndpoint>>> {
    let mut catalog = Vec::new();
    for action in &ir.actions {
        let agent = ir
            .agents
            .iter()
            .find(|agent| agent.id == action.agent)
            .ok_or_else(|| anyhow::anyhow!("action `{}` has no lowered body", action.name))?;
        let callers: Vec<bool> = agent.params.iter().map(|p| is_caller(&p.ty)).collect();
        if callers.iter().any(|caller| *caller) && !action.policy.requires_auth() {
            anyhow::bail!("action `{}` reads its caller but requires no sign-in", action.name);
        }
        let inputs = || agent.params.iter().filter(|p| !is_caller(&p.ty));
        let params: Vec<(String, Type)> = inputs().map(|p| (p.name.clone(), p.ty.clone())).collect();
        catalog.push(Arc::new(ActionEndpoint {
            name: action.name.clone(),
            agent: agent.name.clone(),
            path: format!("{ACTIONS_PATH}{}", action.name),
            policy: action.policy.clone(),
            approval: action.approval.clone(),
            assistants: action.assistants.clone(),
            whole_input: whole_input_type(params.iter().map(|(_, ty)| ty)).cloned(),
            rules: inputs().map(|p| p.refinement.clone()).collect(),
            params,
            callers,
            reversible: corvid_ir::parallel_profile::agent_undo_profile(ir, &agent.name).is_some_and(|profile| profile.reversible),
            durable: durable(&action.name),
            streams: matches!(agent.return_ty, Type::Stream(_)),
        }));
    }
    Ok(catalog)
}

/// The action's inputs as the JSON [`decode_json_input`] reads back: how a
/// durable run keeps its input with its job (durable action runs DR-2).
pub(crate) fn encode_json_input(
    endpoint: &ActionEndpoint,
    inputs: &[Value],
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<serde_json::Value, String> {
    if let Some(ty) = &endpoint.whole_input {
        let value = inputs.first().ok_or_else(|| format!("`{}` was given no input", endpoint.name))?;
        return corvid_vm::encode_public_json(value, ty, types_by_id);
    }
    if inputs.len() != endpoint.params.len() {
        return Err(format!("`{}` takes {} inputs, and was given {}", endpoint.name, endpoint.params.len(), inputs.len()));
    }
    let mut object = serde_json::Map::new();
    for ((name, ty), value) in endpoint.params.iter().zip(inputs) {
        object.insert(name.clone(), corvid_vm::encode_public_json(value, ty, types_by_id)?);
    }
    Ok(serde_json::Value::Object(object))
}

/// The action's inputs from a JSON value, or the refusal body naming the
/// field or parameter. The HTTP endpoint answers it as `400`; the
/// assistant endpoint returns it as a tool error; `corvid act` prints it.
pub(crate) fn decode_json_input(
    endpoint: &ActionEndpoint,
    json: &serde_json::Value,
    types_by_id: &HashMap<DefId, &IrType>,
    rules: Rules<'_>,
) -> Result<Vec<Value>, serde_json::Value> {
    json_input_or_refusal(endpoint, json, types_by_id, rules).map_err(|refused| refused.to_json())
}

/// Why an action's JSON input was refused: the values its types refused,
/// or the answer of a rule of the program's own.
pub(crate) enum JsonInputRefused {
    Values(RefusedInput),
    Rule(serde_json::Value),
}

impl JsonInputRefused {
    pub(crate) fn to_json(&self) -> serde_json::Value {
        match self {
            JsonInputRefused::Values(refused) => refused.to_json(),
            JsonInputRefused::Rule(body) => body.clone(),
        }
    }

    /// The answer as text, each refused value as it was sent
    /// ([`RefusedInput::to_json_text`]): what the HTTP endpoint answers.
    pub(crate) fn to_json_text(&self) -> String {
        match self {
            JsonInputRefused::Values(refused) => refused.to_json_text(),
            JsonInputRefused::Rule(body) => body.to_string(),
        }
    }
}

/// The action's inputs from JSON text a caller sent, or its refusal:
/// what `POST /actions/<name>` and `corvid act --json` read. Text that
/// gives a key two values is refused before anything else in it is read.
/// The text of each number is in reach, so a refused one is told as sent.
pub(crate) fn sent_json_input_or_refusal(
    endpoint: &ActionEndpoint,
    sent: &corvid_public_json::sent_json::SentJson,
    types_by_id: &HashMap<DefId, &IrType>,
    rules: Rules<'_>,
) -> Result<Vec<Value>, JsonInputRefused> {
    if let Some(refused) = keys_given_twice(sent.repeated_keys(), json_input_sent(endpoint)) {
        return Err(JsonInputRefused::Values(refused));
    }
    sent.reading(|json| json_input_or_refusal(endpoint, json, types_by_id, rules))
}

/// [`decode_json_input`], with the refusal still a refused input.
fn json_input_or_refusal(
    endpoint: &ActionEndpoint,
    json: &serde_json::Value,
    types_by_id: &HashMap<DefId, &IrType>,
    rules: Rules<'_>,
) -> Result<Vec<Value>, JsonInputRefused> {
    let sent = json_input_sent(endpoint);
    match corvid_vm::decode_all_holding_rules(rules.ir, rules.runtime, &input_places(endpoint), || json_input(endpoint, json, types_by_id)) {
        // An input that did not decode: the decoder's answer, its `refused`
        // list also naming each value a calc rule refuses.
        Ok(decoded) => decoded.map_err(|mut undecoded| {
            undecoded.by_rules.add_to_input(sent, &mut undecoded.error);
            JsonInputRefused::Values(undecoded.error)
        }),
        Err(refused) => Err(JsonInputRefused::Rule(rule_refusal(sent, &refused))),
    }
}

/// How an action's JSON input is sent: one record that is the whole
/// input, or one field per parameter.
fn json_input_sent(endpoint: &ActionEndpoint) -> Sent {
    if endpoint.whole_input.is_some() {
        Sent::ActionJson
    } else {
        Sent::ActionParameter
    }
}

/// Where each of an action's decoded inputs sits in what was sent: nowhere
/// beneath the top for one record that is the whole input, otherwise under
/// its parameter's name.
fn input_places(endpoint: &ActionEndpoint) -> Vec<String> {
    if endpoint.whole_input.is_some() {
        vec![String::new()]
    } else {
        endpoint.params.iter().map(|(name, _)| name.clone()).collect()
    }
}

/// The program whose calc rules a decoded input is held to (calc
/// refinements), and its runtime when the caller has one.
#[derive(Clone, Copy)]
pub(crate) struct Rules<'a> {
    pub(crate) ir: &'a corvid_ir::IrFile,
    pub(crate) runtime: Option<&'a corvid_runtime::Runtime>,
}

/// The refusal body for a value a calc rule refuses in what was `sent`:
/// the field, the rule and its message for people, under the code an
/// input sent that way has when only such rules refuse ([`error_code`]).
/// A rule that could not be run is said under the same code. A route's
/// body, form and query and an action's input are all answered from
/// here, so a refused value reads the same wherever it arrived.
///
/// The detail is what was refused, without the error's place in the
/// source: a value from a request has none, and "[0..0]" in front of the
/// author's message means nothing to the person who sent it.
///
/// `field`, `rule` and `message` describe the first refusal, as they
/// always have. `refused` lists every value a rule refused, each where
/// it sits in what was sent, in the shape a value its type refused is
/// listed in (docs/proposals/one-answer-for-every-refused-value.md), so a
/// caller reads one shape whichever rule refused a value.
pub(crate) fn rule_refusal(sent: Sent, refused: &corvid_vm::RulesRefused) -> serde_json::Value {
    rule_refusal_under(error_code(sent, WhichRules::OnlyOwn), sent, refused)
}

/// [`rule_refusal`] under `error`, for the one answer whose code is not a
/// refused input's: a route's rule that could not be run.
pub(crate) fn rule_refusal_under(error: &str, sent: Sent, refused: &corvid_vm::RulesRefused) -> serde_json::Value {
    use corvid_public_json::calc_rule_answers::{rules_not_checked, rules_refused_input};
    let every: Vec<_> = refused.every.iter().filter_map(corvid_vm::RuleRefusal::refused_by_rule).collect();
    match rules_refused_input(error, sent, &every) {
        Some(input) => input.to_json(),
        None => rules_not_checked(error, &refused.first.kind.to_string()),
    }
}

fn json_input(
    endpoint: &ActionEndpoint,
    json: &serde_json::Value,
    types_by_id: &HashMap<DefId, &IrType>,
) -> Result<Vec<Value>, RefusedInput> {
    use corvid_public_json::action_input_refusals as refusals;
    if let Some(ty) = &endpoint.whole_input {
        return corvid_vm::decode_public_json_every_refusal(json, ty, types_by_id, UnknownFields::Reject)
            .map(|value| vec![value])
            .map_err(|e| refusals::whole_input_refusal(&e));
    }
    let Some(object) = json.as_object() else {
        return Err(refusals::input_not_an_object());
    };
    if let Some(unknown) = object.keys().find(|key| !endpoint.params.iter().any(|(name, _)| name == *key)) {
        return Err(refusals::no_such_parameter(&endpoint.name, unknown));
    }
    // Every parameter is read, so every refused one is reported; the
    // answer's own keys describe the first, as before.
    let mut values = Vec::with_capacity(endpoint.params.len());
    let mut refused: Vec<Refused> = Vec::new();
    for ((name, ty), rule) in endpoint.params.iter().zip(&endpoint.rules) {
        // Left out is not `null`: the one reader both servers use says so.
        let given = object.get(name);
        // A value left to a calc rule is listed under this parameter, and
        // placed after the refusals of the parameters before it.
        corvid_public_json::note_refused_so_far(refused.len());
        // The parameter is read holding its own rule, so a value the rule
        // refuses is refused here, with the entry a record's field gets.
        let decoded = corvid_public_json::passing_over_under(name, || {
            corvid_vm::decode_public_json_parameter_every_refusal(given, ty, rule.as_ref(), types_by_id, UnknownFields::Reject)
        });
        match decoded {
            Ok(value) => values.push(value),
            Err(e) => refused.extend(refusals::parameter_refusals(name, &e)),
        }
    }
    refused.truncate(corvid_public_json::MOST_REFUSED);
    match RefusedInput::new(error_code(Sent::ActionParameter, WhichRules::BuiltIn), refused) {
        None => Ok(values),
        Some(refused) => Err(refused),
    }
}

/// Why text could not become an action's input.
pub(crate) enum TextInputRefusal {
    /// A parameter no single text value can carry, such as a record beside
    /// other parameters: send this action JSON.
    Unsupported(String),
    /// Fields that do not read as their types: the first's sentence and
    /// every refused field.
    RefusedFields(RefusedInput),
    /// A value a rule of the program's own refuses: the refusal's body,
    /// with the field, the rule and the author's message, as JSON input
    /// gets it. A form's page shows the message alone.
    RuleRefused(serde_json::Value),
}

/// The action's inputs from text values collected by name (form fields or
/// command-line flags), by the request-text rule: the record's fields
/// when it takes one record, otherwise one value per parameter. `sent`
/// says where the values came from ([`Sent::ActionForm`], [`Sent::Flag`]),
/// and messages name it by its word (`form`, `flag`).
pub(crate) fn decode_text_input(
    endpoint: &ActionEndpoint,
    given: &HashMap<String, Vec<String>>,
    types_by_id: &HashMap<DefId, &IrType>,
    sent: Sent,
    rules: Rules<'_>,
) -> Result<Vec<Value>, TextInputRefusal> {
    match corvid_vm::decode_all_holding_rules(rules.ir, rules.runtime, &input_places(endpoint), || text_input(endpoint, given, types_by_id, sent)) {
        // Fields that did not read: each value a calc rule refuses is
        // named among them, where the order the text is read puts it.
        Ok(decoded) => decoded.map_err(|undecoded| match undecoded.error {
            TextInputRefusal::RefusedFields(mut refused) => {
                undecoded.by_rules.add_to_input(sent, &mut refused);
                TextInputRefusal::RefusedFields(refused)
            }
            other => other,
        }),
        Err(refused) => Err(TextInputRefusal::RuleRefused(rule_refusal(sent, &refused))),
    }
}

fn text_input(
    endpoint: &ActionEndpoint,
    given: &HashMap<String, Vec<String>>,
    types_by_id: &HashMap<DefId, &IrType>,
    sent: Sent,
) -> Result<Vec<Value>, TextInputRefusal> {
    let source = sent.word();
    if let Some(ty) = &endpoint.whole_input {
        return record_from_values(given, ty, types_by_id, sent, UnknownFields::Reject)
            .map(|value| vec![value])
            .map_err(TextInputRefusal::RefusedFields);
    }
    let plain = |ty: &Type| corvid_vm::public_json::has_plain_variants(ty, types_by_id);
    if let Some((name, _)) = endpoint
        .params
        .iter()
        .find(|(_, ty)| corvid_types::text_parameters::query_field_shape(ty, &plain).is_none())
    {
        return Err(TextInputRefusal::Unsupported(corvid_public_json::action_input_refusals::parameter_needs_json(&endpoint.name, name, source)));
    }
    // Every parameter is read, so every refused one is reported.
    let mut values = Vec::with_capacity(endpoint.params.len());
    let mut refusals = crate::request_text::Refusals::default();
    let declares = |name: &str| endpoint.params.iter().any(|(param, _)| param == name);
    for refused in corvid_public_json::request_text::undeclared_fields(given, sent, UnknownFields::Reject, &endpoint.name, declares) {
        refusals.add(refused);
    }
    for ((name, ty), rule) in endpoint.params.iter().zip(&endpoint.rules) {
        // A parameter has no `shown as`: its label is made from its name.
        let value = match urlencoded_value(given, name, ty, types_by_id) {
            Ok(value) => value,
            Err(why) => {
                refusals.add(crate::request_text::field_refused(given, sent, name, ty, types_by_id, why.in_a_place_held_to(rule.as_ref()), None));
                continue;
            }
        };
        // The parameter's own `where` rule, by the check and in the words
        // a record's field read from text is held to.
        let by_rule = crate::request_text::refused_by_rule(given, sent, name, ty, &value, types_by_id, |as_json| {
            corvid_public_json::parameter_refinement_violation(ty, rule.as_ref(), as_json)
        });
        match by_rule {
            Some(refused) => refusals.add(refused),
            None => values.push(value),
        }
    }
    match refusals.into_refusal(sent) {
        None => Ok(values),
        Some(refused) => Err(TextInputRefusal::RefusedFields(refused)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a durable run keeps as its job's input reads back as the same
    /// input, for both input shapes.
    #[test]
    fn an_encoded_input_decodes_to_the_same_input() {
        let ir = corvid_driver::compile_to_ir(
            "type Ticket:\n    text: String\n    urgent: Bool\n\n\
             action sort(day: String, limit: Int) -> Int requires anyone:\n    return limit\n\n\
             action file(ticket: Ticket) -> Bool requires anyone:\n    return ticket.urgent\n",
        )
        .unwrap_or_else(|d| panic!("{d:#?}"));
        let types_by_id: HashMap<DefId, &IrType> = ir.types.iter().map(|t| (t.id, t)).collect();
        let actions = catalog(&ir).unwrap();
        for (name, given) in [
            ("sort", serde_json::json!({ "day": "2026-12-01", "limit": 3 })),
            ("file", serde_json::json!({ "text": "late", "urgent": true })),
        ] {
            let endpoint = actions.iter().find(|a| a.name == name).unwrap();
            let inputs = decode_json_input(endpoint, &given, &types_by_id, Rules { ir: &ir, runtime: None }).unwrap();
            assert_eq!(encode_json_input(endpoint, &inputs, &types_by_id).unwrap(), given, "{name}");
        }
    }
}
