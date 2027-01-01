//! OpenAPI 3.1 projection of the Application Contract (slice 51b).
//!
//! Any standard OpenAPI tool — client generators, Swagger UI, Postman
//! — consumes this without knowing anything about Corvid. It is a
//! pure transform of [`crate::app_contract::ApplicationContract`]:
//! routes become paths, public types become `components/schemas`
//! (JSON Schema, with field refinements as value constraints), and
//! the two artifacts reference the same schemas by name.
//!
//! The AI-native capabilities that OpenAPI cannot express (streaming
//! events, approvals, grounding, confidence) live in the companion
//! `corvid-ai.json` (slice 51c); this file stays a clean, standard
//! OpenAPI document so ordinary tooling never trips on Corvid-specific
//! shapes.

use crate::sdk_gen::TypeName;
use crate::app_contract::{
    ApplicationContract, ContractAction, ContractApprovalPolicy, ContractField, ContractRoutePolicy, ContractType, ContractUpload,
};
use serde_json::{json, Map, Value};

mod request_forms;

pub use request_forms::{RequestForms, REQUEST_SUFFIX};

/// Which of a type's descriptions is being written: the one for a value
/// an answer writes, or the one for a value a request sends, which names
/// the request's description of each type that has one of its own.
#[derive(Clone, Copy)]
enum Travels<'a> {
    Answered,
    Sent(&'a RequestForms),
}

impl Travels<'_> {
    /// The component a reference to the type `name` points at.
    fn component(self, name: &str) -> String {
        match self {
            Travels::Answered => name.to_string(),
            Travels::Sent(forms) => forms.request_name(name),
        }
    }
}

/// Which of `types` a request may send in a form an answer never writes,
/// and so are described twice. A type's own two descriptions are compared
/// as they are written, so nothing here decides what the server reads.
pub fn request_forms(types: &[ContractType]) -> RequestForms {
    let alone = RequestForms::default();
    RequestForms::among(types, |ty| schema_for_type(ty, Travels::Sent(&alone)) != schema_for_type(ty, Travels::Answered))
}

/// Project the application contract to an OpenAPI 3.1 document.
/// The JSON Schema of each contract type, by name: the `components`
/// `schemas` of the OpenAPI document. Public so the backend's own
/// tooling can describe types it does not publish (the connector wire
/// shapes) with exactly the schemas published types get.
///
/// A type a request may send in a form an answer never writes (a choice
/// read from its option's name, and whatever holds one) has a second
/// schema, `<Name>.request`, which a request's description refers to.
pub fn component_schemas(types: &[ContractType]) -> Map<String, Value> {
    schemas_described(types, &request_forms(types))
}

fn schemas_described(types: &[ContractType], forms: &RequestForms) -> Map<String, Value> {
    let mut schemas = Map::new();
    for ty in types {
        schemas.insert(ty.name.clone(), schema_for_type(ty, Travels::Answered));
        if forms.differs(&ty.name) {
            schemas.insert(forms.request_name(&ty.name), schema_for_type(ty, Travels::Sent(forms)));
        }
    }
    schemas
}

pub fn emit_openapi(contract: &ApplicationContract) -> Value {
    let forms = request_forms(&contract.types);
    let sent = Travels::Sent(&forms);
    let schemas = schemas_described(&contract.types, &forms);

    let mut paths = Map::new();
    for route in &contract.routes {
        let mut operation = Map::new();

        // Path + query parameters.
        let mut parameters = Vec::new();
        for p in &route.path_params {
            parameters.push(json!({
                "name": p.name,
                "in": "path",
                "required": true,
                "schema": schema_for_type_name(&p.type_name, sent),
            }));
        }
        if let Some(query) = &route.query_type {
            // A query struct's fields become individual query params
            // via a schema reference; OpenAPI tools expand it.
            parameters.push(json!({
                "name": "query",
                "in": "query",
                "required": true,
                "schema": schema_for_type_name(query, sent),
            }));
        }
        // A cursor-paginated route takes an optional forward `cursor`.
        if let Some(pagination) = &route.pagination {
            if let Some(cursor) = &pagination.cursor_param {
                parameters.push(json!({
                    "name": cursor,
                    "in": "query",
                    "required": false,
                    "schema": { "type": "string" },
                    "description": "Opaque forward cursor from a prior page's next_cursor."
                }));
            }
        }
        // A verified route documents the headers the provider signs with,
        // so a provider's tooling can send a test delivery.
        if let Some(verified) = &route.verified {
            for header in &verified.signature_headers {
                parameters.push(json!({
                    "name": header,
                    "in": "header",
                    "required": true,
                    "schema": { "type": "string" },
                    "description": format!("Signed by the provider under the `{}` scheme.", verified.scheme),
                }));
            }
        }
        if !parameters.is_empty() {
            operation.insert("parameters".into(), Value::Array(parameters));
        }

        if let Some(body) = &route.body_type {
            // A direct upload or a body carrying an upload field is
            // multipart/form-data; otherwise it is JSON. A direct
            // upload uses the route's explicit policy as its schema.
            let (media_type, schema) = if let Some(upload) = &route.upload {
                ("multipart/form-data", schema_for_upload(upload))
            } else if route.request_media_type.as_deref() == Some(crate::app_contract::RAW_BODY_MEDIA_TYPE) {
                // `body Bytes`: the bytes as sent, not a base64 string.
                (crate::app_contract::RAW_BODY_MEDIA_TYPE, json!({ "type": "string", "format": "binary" }))
            } else if let Some(media_type) = route.request_media_type.as_deref() {
                (media_type, schema_for_type_name(body, sent))
            } else if body_type_has_upload(body, contract) {
                ("multipart/form-data", schema_for_type_name(body, sent))
            } else {
                ("application/json", schema_for_type_name(body, sent))
            };
            operation.insert(
                "requestBody".into(),
                json!({
                    "required": true,
                    "content": {
                        media_type: { "schema": schema }
                    }
                }),
            );
        }

        let mut responses = Map::new();
        add_answers(
            &mut responses,
            "Success",
            route.response_media_type.as_deref().unwrap_or("application/json"),
            &route.response_type,
            route.returned_error_status,
            route.returned_error_status_by_case.as_ref(),
            contract,
        );
        add_access_and_approval(&mut responses, route.policy.as_ref(), route.approval.as_ref());
        if operation.contains_key("requestBody") || operation.contains_key("parameters") {
            add_input_refusal(&mut responses);
        }
        if crate::action_status::returns_a_refusal(&route.response_type, route.returned_error_status) {
            add_returned_refusal(&mut responses, "route");
        }
        if let Some(verified) = &route.verified {
            responses.entry("401".to_string()).or_insert(json!({
                "description": "The signature did not verify, or the signed time is outside the window (`webhook_signature_invalid`, `webhook_expired`)."
            }));
            operation.insert("x-corvid-verified".into(), json!(verified));
        }
        add_page_statuses(&mut responses, &route.page_statuses);
        add_time_limit(&mut operation, &mut responses, route.timeout_secs);
        operation.insert("responses".into(), Value::Object(responses));

        // A route requiring an approval-bearing effect OR an auth
        // policy advertises security so tools prompt for auth. An auth
        // policy's roles/permissions ride as the session's scopes.
        let mut scopes: Vec<String> = route.requires.clone();
        if let Some(policy) = &route.policy {
            for role in &policy.roles {
                scopes.push(format!("role:{role}"));
            }
            for perm in &policy.permissions {
                scopes.push(format!("permission:{perm}"));
            }
            if policy.authenticated && scopes.is_empty() {
                // Authenticated with no finer scope still needs a session.
                scopes.push("authenticated".to_string());
            }
        }
        if !scopes.is_empty() {
            operation.insert("security".into(), json!([{ "corvidSession": scopes }]));
        }

        let method = route.method.to_lowercase();
        let entry = paths
            .entry(route.path.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(map) = entry {
            map.insert(method, Value::Object(operation));
        }
    }

    for action in &contract.actions {
        paths.insert(action.path(), json!({ "post": action_operation(action, contract, &forms) }));
    }

    // Auto-exposed auth routes (slice 51h): a standard OpenAPI client
    // sees the sign-in / callback / logout / session surface derived
    // from the `identity` block.
    for identity in &contract.identities {
        for auth in &identity.auth_routes {
            let summary = match auth.purpose.as_str() {
                "login" => "Begin sign-in (Authorization Code + PKCE); redirects to the provider.",
                "callback" => "OAuth callback: verifies state/nonce and the ID-token signature, then issues a session.",
                "logout" => "Revoke the session and clear the session cookie.",
                "session" => "Return the current authenticated actor, or 401 if unauthenticated.",
                "link_start" => "Start linking this provider to the signed-in account (requires an active session); returns a pending link to confirm.",
                "link_confirm" => "Confirm ownership and complete the account link after authenticating the new provider. Never merges by email silently.",
                _ => "Auth route.",
            };
            let mut op = Map::new();
            op.insert("summary".into(), json!(summary));
            op.insert("tags".into(), json!(["auth"]));
            op.insert(
                "x-corvid-auth-safeguards".into(),
                json!(identity.safeguards),
            );
            if let Some(provider) = &auth.provider {
                op.insert("x-corvid-provider".into(), json!(provider));
            }
            let responses = match auth.purpose.as_str() {
                "login" | "callback" => json!({ "302": { "description": "Redirect" } }),
                "session" => json!({
                    "200": { "description": "The authenticated actor" },
                    "401": { "description": "Not authenticated" }
                }),
                "link_start" => json!({
                    "200": { "description": "A pending link to confirm" },
                    "401": { "description": "Not authenticated" }
                }),
                "link_confirm" => json!({
                    "200": { "description": "The account link was confirmed" },
                    "401": { "description": "Not authenticated" },
                    "409": { "description": "Ownership could not be proven; no merge performed" }
                }),
                _ => json!({ "204": { "description": "No Content" } }),
            };
            // Linking requires an active session.
            if matches!(auth.purpose.as_str(), "link_start" | "link_confirm") {
                op.insert(
                    "security".into(),
                    json!([{ "corvidSession": ["authenticated"] }]),
                );
            }
            op.insert("responses".into(), responses);
            let entry = paths
                .entry(auth.path.clone())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(map) = entry {
                map.insert(auth.method.to_lowercase(), Value::Object(op));
            }
        }
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Corvid application",
            "version": contract.compiler_version,
            "x-corvid-contract-version": contract.contract_version,
        },
        "paths": Value::Object(paths),
        "components": {
            "schemas": Value::Object(schemas),
            "securitySchemes": {
                "corvidSession": {
                    "type": "apiKey",
                    "in": "cookie",
                    "name": "corvid_session"
                }
            }
        }
    })
}

/// The JSON Schema of an action's input, by the `input_type` rule: the
/// record's schema, or an object with one property per parameter. Its
/// `$ref`s point into the OpenAPI document's `components/schemas`. The
/// OpenAPI request body and the assistant endpoint's tool list both use
/// it. An input is a request, so each type is described as a request may
/// send it (`forms`, from [`request_forms`]).
pub fn action_input_schema(action: &ContractAction, forms: &RequestForms) -> Value {
    let sent = Travels::Sent(forms);
    match &action.input_type {
        Some(whole) => schema_for_type_name(whole, sent),
        None => {
            let properties: Map<String, Value> = action
                .callable
                .inputs
                .iter()
                .map(|p| (p.name.clone(), schema_for_param(p, sent)))
                .collect();
            let required: Vec<&str> = action.callable.inputs.iter().map(|p| p.name.as_str()).collect();
            json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
        }
    }
}

/// A malformed request has only the common fields. A refusal that names
/// a value also carries the list of refused values and, beside it, the
/// keys that describe the first: some whatever refused it, some only for
/// one kind of refusal. Project the keys from the actual wire builders,
/// including list entries, each with the type the sample answer writes it
/// with: one sample for each kind of refusal, so every key any of them
/// writes is described.
fn input_refusal_schema() -> Value {
    use corvid_public_json::refused_input::VALUE_KEY;
    use corvid_public_json::{action_input_refusals as refusals, schema};

    // A key of an entry is text, or a boolean where the answer writes one.
    // The value that was sent is any JSON.
    fn written_as(key: &str, value: &Value) -> Value {
        match value {
            _ if key == VALUE_KEY => json!({}),
            Value::Bool(_) => json!({"type": "boolean"}),
            _ => json!({"type": "string"}),
        }
    }

    let common = refusals::input_not_an_object().to_json();
    let mut fields: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    for sample in sample_input_refusals() {
        for (name, value) in sample.as_object().unwrap() {
            let field_schema = if let Value::Array(entries) = value {
                let entry = entries[0].as_object().unwrap();
                schema::list(schema::record(entry.iter().map(|(key, written)| schema::RecordField {
                    name: key.clone(),
                    schema: written_as(key, written),
                    // An entry leaves out only the value that was sent.
                    optional: key == VALUE_KEY,
                }).collect()))
            } else {
                json!({"type": "string"})
            };
            fields.entry(name.clone()).or_insert(field_schema);
        }
    }
    schema::record(fields.into_iter().map(|(name, schema)| schema::RecordField { optional: common.get(&name).is_none(), name, schema }).collect())
}

/// One answer for each kind of refusal that names a value: what the
/// decoder refuses in one of an action's several parameters, what a rule
/// of the program's own refuses, and request text. Between them they
/// write every key a refused input has beside its list. Each carries the
/// value sent, so the entry's schema has the key.
fn sample_input_refusals() -> Vec<Value> {
    use corvid_public_json::refused_input::{error_code, Refused, RefusedInput, Sent, WhichRules, Why};
    use corvid_public_json::{action_input_refusals as refusals, JsonDecodeError};

    let error = JsonDecodeError::new("term", "String", "number").of_value(&json!(7));
    let by_decoder = refusals::parameter_refusals("search", &error);
    let by_own_rule = vec![Refused::by_own_rule(Sent::ActionJson, "term", "Search.term", "is_a_word", None, "\"7\"")];
    let as_text = vec![Refused::text_refused(Sent::Query, "term", Why::GivenMoreThanOnce, Some("7"), "String", None)];
    [
        (error_code(Sent::ActionParameter, WhichRules::BuiltIn), by_decoder),
        (error_code(Sent::ActionJson, WhichRules::OnlyOwn), by_own_rule),
        (error_code(Sent::Query, WhichRules::BuiltIn), as_text),
    ]
    .into_iter()
    .map(|(code, refused)| RefusedInput::new(code, refused).expect("one refused value").to_json())
    .collect()
}

/// The other statuses a route that answers a page gives: a refusal with the
/// page that says why, and `303` with the address the browser goes to. A
/// status the document already has keeps what it says and gains the page.
fn add_page_statuses(responses: &mut Map<String, Value>, statuses: &[u16]) {
    for status in statuses {
        let moves_on = *status == crate::page_answers::MOVED_ON;
        let description = if moves_on { "The browser goes on to the address in `Location`." } else { "The program refused, and the page says why." };
        let response = responses.entry(status.to_string()).or_insert_with(|| json!({}));
        response["description"] = match response["description"].as_str() {
            Some(declared) => json!(format!("{declared} Or: {description}")),
            None => json!(description),
        };
        response["content"]["text/html"] = json!({ "schema": { "type": "string" } });
        if moves_on {
            response["headers"]["Location"] = json!({ "description": "Where the browser goes.", "schema": { "type": "string" } });
        }
    }
}

/// A request's declared limit (`timeout:`): `x-corvid-timeout-seconds` on
/// the operation, so a client can wait at least that long, and the `504`
/// it is answered past it, in the shape of every failure: `error` is
/// `request_timeout` and `detail` the sentence both servers write
/// (`corvid_runtime::request_limit`).
fn add_time_limit(operation: &mut Map<String, Value>, responses: &mut Map<String, Value>, timeout_secs: Option<u64>) {
    let Some(seconds) = timeout_secs else { return };
    operation.insert("x-corvid-timeout-seconds".into(), json!(seconds));
    responses.insert("504".into(), json!({
        "description": format!("The request did not finish within its {seconds}-second limit"),
        "content": { "application/json": { "schema": {
            "type": "object",
            "required": ["error", "detail"],
            "properties": { "error": { "type": "string", "const": "request_timeout" }, "detail": { "type": "string" } }
        } } }
    }));
}

fn add_input_refusal(responses: &mut Map<String, Value>) {
    let description = "Invalid request input";
    let refusal = input_refusal_schema();
    if let Some(response) = responses.get_mut("400") {
        let declared = &mut response["content"]["application/json"]["schema"];
        *declared = json!({ "anyOf": [declared.take(), refusal] });
        response["description"] = json!(format!("{} or {description}", response["description"].as_str().unwrap()));
    } else {
        responses.insert("400".into(), json!({
            "description": description,
            "content": { "application/json": { "schema": refusal } }
        }));
    }
}

/// The `400` of an action or a route that can return a refusal: the body
/// a refused input has, naming each field the program refused. When the
/// `400` is already described for the request's own input, the two share
/// the one schema, and the description says both.
fn add_returned_refusal(responses: &mut Map<String, Value>, what: &str) {
    let returned = format!("a value the {what} refused: the body names each field, with the rule and the sentence for a person");
    match responses.get_mut("400") {
        Some(response) => {
            response["description"] = json!(format!("{}, or {returned}", response["description"].as_str().unwrap_or("Invalid request input")));
        }
        None => {
            let mut description = returned;
            if let Some(first) = description.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            responses.insert("400".into(), json!({
                "description": description,
                "content": { "application/json": { "schema": input_refusal_schema() } }
            }));
        }
    }
}

/// `POST /actions/<name>`: the input as JSON or a form, the result as JSON.
fn action_operation(action: &ContractAction, contract: &ApplicationContract, forms: &RequestForms) -> Value {
    let input = action_input_schema(action, forms);
    let mut responses = Map::new();
    add_answers(
        &mut responses,
        "The action's result",
        "application/json",
        &action.callable.output_type,
        action.returned_error_status,
        action.returned_error_status_by_case.as_ref(),
        contract,
    );
    add_access_and_approval(&mut responses, action.policy.as_ref(), action.approval.as_ref());
    add_input_refusal(&mut responses);
    if crate::action_status::returns_a_refusal(&action.callable.output_type, action.returned_error_status) {
        add_returned_refusal(&mut responses, "action");
    }
    let mut operation = Map::new();
    operation.insert("operationId".into(), json!(action.callable.name));
    operation.insert("tags".into(), json!(["actions"]));
    if let Some(assistants) = &action.assistants {
        operation.insert("description".into(), json!(assistants.description));
        operation.insert("x-corvid-assistants".into(), json!(assistants.mode));
    }
    add_time_limit(&mut operation, &mut responses, action.timeout_secs);
    operation.insert(
        "requestBody".into(),
        json!({
            "required": true,
            "content": {
                "application/json": { "schema": input },
                "application/x-www-form-urlencoded": { "schema": input },
            }
        }),
    );
    operation.insert("responses".into(), Value::Object(responses));
    // Only an action that takes a retry key lists one; a key sent to any
    // other is refused (the contract's `retry_key`).
    if let (Some(header), Some(retries)) = (&action.retry_key, &contract.retries) {
        operation.insert(
            "parameters".into(),
            json!([{
                "name": header,
                "in": "header",
                "required": false,
                "description": format!(
                    "Names this attempt. A retry with the same key and input, by the same person, within {} seconds is answered once: it gets the first answer, marked `Idempotent-Replayed: true`, and the action does not run again.",
                    retries.kept_seconds
                ),
                "schema": { "type": "string", "minLength": 1, "maxLength": 255, "pattern": "^[!-~]+$" }
            }]),
        );
    }
    if let Some(policy) = &action.policy {
        let mut scopes: Vec<String> = policy.roles.iter().map(|r| format!("role:{r}")).collect();
        scopes.extend(policy.permissions.iter().map(|p| format!("permission:{p}")));
        if scopes.is_empty() {
            scopes.push("authenticated".into());
        }
        operation.insert("security".into(), json!([{ "corvidSession": scopes }]));
    }
    Value::Object(operation)
}

fn schema_for_type(ty: &ContractType, travels: Travels) -> Value {
    use corvid_public_json::schema;
    if !ty.variants.is_empty() {
        let options = ty
            .variants
            .iter()
            .map(|variant| schema::variant(&ty.name, &variant.name, variant.fields.iter().map(|field| schema_for_field(field, travels)).collect()))
            .collect();
        return sum_as_it_travels(options, travels);
    }
    schema::record(
        ty.fields
            .iter()
            .map(|field| schema::RecordField {
                name: field.key().to_string(),
                schema: corvid_field_name(field, schema_for_field(field, travels)),
                // Corvid fields are non-optional unless the type is Option<T>.
                optional: field.type_name.starts_with("Option<"),
            })
            .collect(),
    )
}

/// A property whose JSON key differs from its Corvid field name records
/// the field name as `x-corvid-field`, so a reader can map one to the
/// other (B01).
///
/// A field's label (`shown as "Amount"`) is the property's `title`, which
/// is what JSON Schema has a title for. The `description` is left to say
/// the rule in words, as it does for the same field without a label, so
/// a person or an assistant reading the schema is told both what the
/// field is called and what to write in it.
fn corvid_field_name(field: &ContractField, schema: Value) -> Value {
    if field.json_key.is_none() && field.label.is_none() {
        return schema;
    }
    let mut property = if schema.is_object() { schema } else { json!({ "allOf": [schema] }) };
    if field.json_key.is_some() {
        property["x-corvid-field"] = json!(field.name);
    }
    if let Some(label) = &field.label {
        property["title"] = json!(label);
    }
    property
}

/// A sum type's options as one schema: what the reader takes of a request
/// (`schema::sum_sent`), or what an answer writes (`schema::sum`).
fn sum_as_it_travels(options: Vec<Value>, travels: Travels) -> Value {
    use corvid_public_json::schema;
    match travels {
        Travels::Answered => schema::sum(options),
        Travels::Sent(_) => schema::sum_sent(options),
    }
}

fn schema_for_field(field: &ContractField, travels: Travels) -> Value {
    // An `Upload<Format>` field is a binary string constrained to the
    // accepted MIME and max size — what a multipart form part carries.
    if let Some(upload) = &field.upload {
        return schema_for_upload(upload);
    }
    let mut schema = scalar_schema(&field.type_name).unwrap_or_else(|| schema_for_type_name(&field.type_name, travels));
    write_bounds(&mut schema, &field.bounds);
    schema
}

/// A parameter's schema: its type's, with its refinement's bounds, as a
/// field's (`schema_for_field`).
fn schema_for_param(param: &crate::app_contract::ContractParam, travels: Travels) -> Value {
    let mut schema = scalar_schema(&param.type_name).unwrap_or_else(|| schema_for_type_name(&param.type_name, travels));
    write_bounds(&mut schema, &param.bounds);
    schema
}

/// Add a refinement's bounds to a schema, in JSON Schema's names: a length
/// bounds a string's characters (`minLength`) or an array's items
/// (`minItems`), as the decoder counts them.
fn write_bounds(schema: &mut Value, bounds: &crate::app_contract::ContractBounds) {
    // An `Option<List<T>>` is `["array", "null"]`: still a list, whose
    // length counts its items. A bound on a nullable schema is checked
    // only when the value is not `null`, which is a rule on an `Option`.
    let array = match schema.get("type") {
        Some(Value::String(kind)) => kind == "array",
        Some(Value::Array(kinds)) => kinds.iter().any(|kind| kind == "array"),
        _ => false,
    };
    let (min_length, max_length) = if array { ("minItems", "maxItems") } else { ("minLength", "maxLength") };
    if let Value::Object(map) = schema {
        if let Some(min) = bounds.minimum {
            map.insert("minimum".into(), json!(min));
        }
        if let Some(max) = bounds.maximum {
            map.insert("maximum".into(), json!(max));
        }
        if let Some(min) = bounds.min_length {
            map.insert(min_length.into(), json!(min));
        }
        if let Some(max) = bounds.max_length {
            map.insert(max_length.into(), json!(max));
        }
        if let Some(pattern) = bounds.pattern.as_ref().filter(|_| !array) {
            map.insert("pattern".into(), json!(pattern));
        }
        // A `Decimal` travels as a string, and JSON Schema's `minimum` and
        // `maximum` hold a number only: on a string they would check
        // nothing, and as JSON numbers they would not be the exact bounds.
        // So the range is published as each bound's exact text under
        // Corvid's own keys, for a client that reads them, and in the
        // description, in the words the server refuses with, for a person
        // or a model. The server checks the range.
        if let (Some(min), Some(max)) = (&bounds.decimal_minimum, &bounds.decimal_maximum) {
            map.insert("x-corvid-minimum".into(), json!(min));
            map.insert("x-corvid-maximum".into(), json!(max));
        }
        // The places a `Decimal` may be written with are part of the
        // shape of its text, so the `pattern` above already holds them,
        // and a JSON Schema validator checks it. The number is published
        // under Corvid's own key too, for a client that reads it.
        if let Some(places) = bounds.max_decimal_places {
            map.insert("x-corvid-max-decimal-places".into(), json!(places));
        }
        // The usual example of an amount is not shown where the rule refuses
        // it: another that the rule takes is, or none.
        if let Some(rule) = bounds.decimal_rule() {
            let usual = corvid_public_json::text_scalar::USUAL_DECIMAL;
            let example = format!(", such as \"{usual}\"");
            let refused = corvid_decimal::Decimal::parse(usual).is_ok_and(|amount| !rule.on_a_decimal().admits_decimal(&amount));
            if let Some(said) = map.get("description").and_then(Value::as_str).filter(|said| refused && said.contains(&example)) {
                let instead = corvid_public_json::refusal_words::amount_such_as(Some(&rule)).map_or_else(String::new, |amount| format!(", such as \"{amount}\""));
                let described = said.replace(&example, &instead);
                map.insert("description".into(), json!(described));
            }
        }
        // The range, the places, or both, in the one sentence the server
        // refuses with: the author's own words when the rule has them, on
        // a rule of any type, and otherwise a `Decimal`'s rule in words.
        let said = bounds.rule_message.clone().or_else(|| bounds.decimal_rule().and_then(|rule| rule.in_words(corvid_ast::Measured::Number)));
        if let Some(rule) = said {
            let described = match map.get("description").and_then(Value::as_str) {
                Some(said) => format!("{said}; {rule}"),
                None => rule,
            };
            map.insert("description".into(), json!(described));
        }
    }
}

fn schema_for_upload(upload: &ContractUpload) -> Value {
    let mut map = Map::new();
    map.insert("type".into(), json!("string"));
    map.insert("format".into(), json!("binary"));
    if let Some(first) = upload.accepted_mime.first() {
        map.insert("contentMediaType".into(), json!(first));
    }
    if upload.accepted_mime.len() > 1 {
        map.insert("x-corvid-accepted-mime".into(), json!(upload.accepted_mime));
    }
    if let Some(max) = upload.max_bytes {
        map.insert("maxLength".into(), json!(max));
    }
    if let Some(days) = upload.retention_days {
        map.insert("x-corvid-retention-days".into(), json!(days));
    }
    Value::Object(map)
}

/// A JSON Schema fragment for a scalar type name, or `None` for a
/// non-scalar (named type / generic).
fn scalar_schema(name: &str) -> Option<Value> {
    Some(match name {
        "Int" => corvid_public_json::schema::int(),
        "Float" => json!({ "type": "number" }),
        "String" | "TraceId" => json!({ "type": "string" }),
        // B06 — the shared schema for each exact-text type.
        name if corvid_public_json::text_scalar::is_name(name) => {
            return corvid_public_json::text_scalar::json_schema_by_name(name)
        }
        "Bool" => json!({ "type": "boolean" }),
        "Nothing" => json!({ "type": "null" }),
        // The compiler-known `JsonError` record has no declaration to
        // publish as a component, so it is described inline.
        "JsonError" => corvid_prompt_format::json_error_schema(),
        _ => return None,
    })
}

/// JSON Schema for an arbitrary type name: scalars inline, named
/// types as `$ref`, and the common generic wrappers unwrapped to the
/// shape a JSON client actually receives.
fn schema_for_type_name(name: &str, travels: Travels) -> Value {
    schema_for_type_expression(&TypeName::parse(name), travels)
}

fn schema_for_type_expression(name: &TypeName, travels: Travels) -> Value {
    if let Some(scalar) = scalar_schema(&name.head) {
        return scalar;
    }
    if let Some(inner) = name.args.first() {
        return match name.head.as_str() {
            // Grounded<T> is delivered as { value: T, sources: [...] }.
            "Grounded" => json!({
                "type": "object",
                "properties": {
                    "value": schema_for_type_expression(inner, travels),
                    "sources": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["value"]
            }),
            // Uncertain<T> is delivered as { value: T, confidence: 0..1 }
            // (confidence on values CV-6): both are always present.
            "Uncertain" => json!({
                "type": "object",
                "properties": {
                    "value": schema_for_type_expression(inner, travels),
                    "confidence": { "type": "number", "minimum": 0, "maximum": 1 }
                },
                "required": ["value", "confidence"]
            }),
            // Stream<T> is an SSE stream of T; the JSON body schema is
            // the element type (the streaming nature is documented in
            // corvid-ai.json).
            "Stream" | "Tainted" => schema_for_type_expression(inner, travels),
            // Upload<Format> is a binary string at the JSON boundary;
            // the accepted-MIME / size constraints attach where the
            // field is projected (schema_for_field).
            "Upload" => json!({ "type": "string", "format": "binary" }),
            // Page<Item> is the cursor-pagination envelope.
            "Page" => json!({
                "type": "object",
                "properties": {
                    "items": { "type": "array", "items": schema_for_type_expression(inner, travels) },
                    "next_cursor": { "type": ["string", "null"] },
                    "has_more": { "type": "boolean" }
                },
                "required": ["items", "has_more"]
            }),
            // A table write's conflict (B09): a sum type whose cases
            // carry the row.
            "Conflict" => conflict_schema(inner, travels),
            // A search result (embeddings E2): the item and its score.
            "Ranked" => ranked_schema(inner, travels),
            // OpenAPI 3.1 is JSON Schema 2020-12, which has no
            // `nullable`; `None` is `null` in the type itself.
            "Option" => corvid_public_json::schema::nullable(schema_for_type_expression(inner, travels)),
            "List" => corvid_public_json::schema::list(schema_for_type_expression(inner, travels)),
            "Result" => {
                // Result<T, E> → `{"tag": "ok", "ok": T}` or
                // `{"tag": "err", "err": E}`; `tag` is optional on input.
                corvid_public_json::schema::result(schema_for_type_expression(inner, travels), schema_for_type_expression(name.arg(1), travels))
            }
            "Map" => {
                let value = schema_for_type_expression(name.arg(1), travels);
                if inner.head == "String" {
                    corvid_public_json::schema::text_keyed_map(value)
                } else {
                    corvid_public_json::schema::pair_map(schema_for_type_expression(inner, travels), value)
                }
            }
            _ => json!({ "$ref": format!("#/components/schemas/{}", travels.component(&name.to_string())) }),
        };
    }
    // A bare named type references its component schema.
    json!({ "$ref": format!("#/components/schemas/{}", travels.component(&name.to_string())) })
}

/// The schema of `Conflict<row>`, one alternative per case, in the shape
/// [`schema_for_type`] gives a declared sum type.
/// A search result as the record its public JSON takes, its fields from
/// `Type::ranked_fields`.
fn ranked_schema(item: &TypeName, travels: Travels) -> Value {
    let fields = corvid_types::Type::ranked_fields(&corvid_types::Type::Unknown);
    let properties: serde_json::Map<String, Value> = fields
        .iter()
        .map(|(name, ty)| {
            let schema = match ty {
                corvid_types::Type::Unknown => schema_for_type_expression(item, travels),
                other => schema_for_type_expression(&TypeName::parse(&other.display_name()), travels),
            };
            (name.to_string(), schema)
        })
        .collect();
    let required: Vec<&str> = fields.iter().map(|(name, _)| *name).collect();
    json!({ "type": "object", "properties": properties, "required": required })
}

fn conflict_schema(row: &TypeName, travels: Travels) -> Value {
    use corvid_public_json::schema;
    let cases = corvid_types::ConflictCase::ALL
        .into_iter()
        .map(|case| {
            let payload = case.field().map(|_| schema_for_type_expression(row, travels)).into_iter().collect();
            schema::variant("Conflict", case.name(), payload)
        })
        .collect();
    sum_as_it_travels(cases, travels)
}

/// Whether a route body type (or the type it directly references)
/// contains an `Upload<Format>` field — which makes the request
/// `multipart/form-data`. A bare `Upload<...>` body also counts.
fn body_type_has_upload(body: &str, contract: &ApplicationContract) -> bool {
    if body.starts_with("Upload<") {
        return true;
    }
    contract
        .types
        .iter()
        .find(|t| t.name == body)
        .is_some_and(|t| t.fields.iter().any(|f| f.upload.is_some()))
}

/// The answers a caller gets before the program has one to give: `401` and
/// `403` where the source `requires` a signed-in caller, and `202` where it
/// declares who approves. For an action whose every run reaches its
/// `approve`, the `202` is the usual answer and `200` never comes, so a
/// client made from a document without it misreads every call.
///
/// The body of the `202` is `corvid_runtime::approval_answers::queued`,
/// where a test holds it to this description.
fn add_access_and_approval(responses: &mut Map<String, Value>, policy: Option<&ContractRoutePolicy>, approval: Option<&ContractApprovalPolicy>) {
    let refused = json!({
        "type": "object",
        "properties": { "error": { "type": "string" }, "detail": { "type": "string" } },
        "required": ["error"]
    });
    let mut add = |status: &str, answer: Value| {
        // A program's own error may be answered with the same status, and
        // is told apart by its body.
        match responses.get_mut(status) {
            None => {
                responses.insert(status.to_string(), answer);
            }
            Some(declared) => {
                let own = answer["description"].as_str().unwrap_or_default().to_string();
                declared["description"] = json!(format!("{} Or: {own}", declared["description"].as_str().unwrap_or_default()));
                let schema = &mut declared["content"]["application/json"]["schema"];
                *schema = json!({ "anyOf": [schema.take(), answer["content"]["application/json"]["schema"].clone()] });
            }
        }
    };
    let asks_who = policy.is_some_and(|policy| policy.authenticated || !policy.roles.is_empty() || !policy.permissions.is_empty());
    if asks_who {
        add("401", json!({ "description": "Nobody is signed in.", "content": { "application/json": { "schema": refused } } }));
        add("403", json!({ "description": "The caller is signed in and may not do this.", "content": { "application/json": { "schema": refused } } }));
    }
    if let Some(approval) = approval {
        add(
            "202",
            json!({
                "description": format!(
                    "It waits for a person with the role `{}` to approve it, and has not run yet. Read the decision, and then the result, at `poll`.",
                    approval.role
                ),
                "headers": { "Location": { "description": "The same address as `poll`.", "schema": { "type": "string" } } },
                "content": { "application/json": { "schema": approval_queued_schema() } }
            }),
        );
    }
}

/// The body of the answer to a request whose approval was queued.
pub fn approval_queued_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "approval_id": { "type": "string" },
            "status": { "type": "string", "enum": ["pending"] },
            "poll": { "type": "string" },
            "detail": { "type": "string" }
        },
        "required": ["approval_id", "status", "poll", "detail"]
    })
}

/// The answers a route or an action is given when it runs: `200` with what
/// it returned, and, when it can return an error, the status the contract
/// carries for a returned `Err` (`returned_error_status`, read by the rule
/// both servers answer from: `422`, or `409` for a conflict). A declared
/// `Result<T, E>` is split between the two: `200` is only ever its `Ok`
/// case, `{"tag": "ok", "ok": T}`, and the error's status only its `Err`
/// case, `{"tag": "err", "err": E}`, the bodies the servers send.
///
/// A case of the error type that names its own status
/// (`returned_error_status_by_case`) is listed under that status too, with
/// the same `Err` schema: a caller tells the cases apart by the body. When
/// every case names its own, none is left to be answered with the default,
/// which is then not listed.
fn add_answers(
    responses: &mut Map<String, Value>,
    success: &str,
    media_type: &str,
    response_type: &str,
    returned_error_status: Option<u16>,
    returned_error_status_by_case: Option<&std::collections::BTreeMap<String, u16>>,
    contract: &ApplicationContract,
) {
    let declared = TypeName::parse(response_type);
    // A returned refusal is answered as a refused input, so `200` is only
    // ever the `Ok` case for it too.
    let split = (returned_error_status.is_some() || crate::action_status::returns_a_refusal(response_type, returned_error_status)) && declared.head == "Result" && declared.args.len() == 2;
    let case = |index: usize, name: &str| {
        if split {
            corvid_public_json::schema::result_case(name, schema_for_type_expression(declared.arg(index), Travels::Answered))
        } else {
            schema_for_type_name(response_type, Travels::Answered)
        }
    };
    responses.insert(
        "200".into(),
        json!({ "description": success, "content": { media_type: { "schema": case(0, "ok") } } }),
    );
    let Some(status) = returned_error_status else { return };
    let default = if status == crate::action_status::CONFLICT {
        "A conflict: the stored row had moved on. The body is the `Err` it returned.".to_string()
    } else {
        "It refused: the body is the `Err` it returned.".to_string()
    };
    let every_case_has_its_own = returned_error_status_by_case.is_some_and(|by_case| {
        split
            && contract.types.iter().find(|ty| ty.name == declared.arg(1).head).is_some_and(|error| !error.variants.is_empty() && error.variants.iter().all(|case| by_case.contains_key(&case.name)))
    });
    let mut descriptions = std::collections::BTreeMap::new();
    if !every_case_has_its_own {
        descriptions.insert(status, default);
    }
    for (name, case_status) in returned_error_status_by_case.into_iter().flatten() {
        let named = format!("`{name}`");
        descriptions
            .entry(*case_status)
            .and_modify(|description| description.push_str(&format!(" Or it returned the case {named}.")))
            .or_insert_with(|| format!("It returned the case {named}: the body is the `Err` it returned."));
    }
    for (status, description) in descriptions {
        responses.insert(
            status.to_string(),
            json!({ "description": description, "content": { "application/json": { "schema": case(1, "err") } } }),
        );
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_contract::{
        Capabilities, ContractCallable, ContractField, ContractParam, ContractRoute, ContractType,
        CONTRACT_VERSION,
    };

    #[test]
    fn nested_generic_route_schemas_preserve_keys_and_nullable_items() {
        use corvid_public_json::schema;
        let expected = schema::result(
            schema::pair_map(schema::int(), schema::list(schema::nullable(json!({"type": "boolean"})))),
            schema::text_keyed_map(json!({"type": "string"})),
        );
        assert_eq!(schema_for_type_name("Result<Map<Int, List<Option<Bool>>>, Map<String, String>>", Travels::Answered), expected);
    }

    #[test]
    fn a_length_refinement_bounds_a_strings_characters_and_a_lists_items() {
        let bounds = crate::app_contract::ContractBounds { min_length: Some(1), max_length: Some(2), ..Default::default() };
        let field = |type_name: &str| ContractField {
            name: "picks".into(),
            type_name: type_name.into(),
            bounds: bounds.clone(),
            ui: Default::default(),
            upload: None,
            label: None,
            json_key: None,
        };
        let list = schema_for_field(&field("List<String>"), Travels::Answered);
        assert_eq!((list["type"].as_str(), &list["minItems"], &list["maxItems"]), (Some("array"), &json!(1), &json!(2)));
        assert!(list.get("minLength").is_none(), "{list}");
        let text = schema_for_field(&field("String"), Travels::Answered);
        assert_eq!((&text["minLength"], &text["maxLength"]), (&json!(1), &json!(2)));
    }

    fn sample() -> ApplicationContract {
        ApplicationContract {
            contract_version: CONTRACT_VERSION,
            compiler_version: "1.0.0".into(),
            generated_at: "now".into(),
            source_path: "app.cor".into(),
            types: vec![ContractType {
                name: "RefundRequest".into(),
                fields: vec![
                    ContractField {
                        name: "amount".into(),
                        type_name: "Float".into(),
                        bounds: Default::default(),
                        ui: Default::default(),
                        upload: None,
                        label: None,
                        json_key: None,
                    },
                    ContractField {
                        name: "explanation".into(),
                        type_name: "String".into(),
                        bounds: crate::app_contract::ContractBounds { min_length: Some(20), max_length: Some(500), ..Default::default() },
                        ui: Default::default(),
                        upload: None,
                        label: None,
                        json_key: None,
                    },
                ],
                variants: vec![],
            }],
            routes: vec![ContractRoute {
                method: "POST".into(),
                path: "/refund".into(),
                path_params: vec![],
                query_type: None,
                body_type: Some("RefundRequest".into()),
                upload: None,
                approval: None,
                request_media_type: None,
                response_type: "Answer".into(),
                returned_error_status: None,
                returned_error_status_by_case: None,
                response_media_type: None,
                page_statuses: vec![],
                requires: vec!["issue_refund".into()],
                pagination: None,
                policy: None,
                verified: None,
                timeout_secs: None,
            }],
            live: vec![],
            agents: vec![ContractCallable {
                name: "chat".into(),
                inputs: vec![ContractParam { name: "m".into(), type_name: "String".into(), bounds: Default::default() }],
                output_type: "Stream<String>".into(),
                capabilities: Capabilities::default(),
            }],
            prompts: vec![],
            identities: vec![],
            connectors: vec![],
            models: Vec::new(),
            schedules: Vec::new(),
            retries: None,
            actions: vec![],
            connector_wire: Default::default(),
        }
    }

    /// A retry key is listed on an action that takes one, and on no other:
    /// not on one that answers a stream, nor on one that needs no sign-in.
    #[test]
    fn only_an_action_that_takes_a_retry_key_lists_one() {
        let contract = crate::sdk_gen::tests::contract_for(
            "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n\naction move_card(card: Int) -> String requires authenticated:\n    return \"moved\"\n\naction count(from: Int) -> Stream<Int> requires authenticated:\n    yield from\n\naction ping() -> String requires anyone:\n    return \"pong\"\n\ntraces: none\n\nserver app:\n    retries answered for: 24 hours\n",
        );
        let openapi = emit_openapi(&contract);
        let header = |action: &str| openapi["paths"][format!("/actions/{action}")]["post"]["parameters"][0].clone();
        assert_eq!(header("move_card")["name"], "Idempotency-Key");
        assert_eq!(header("move_card")["in"], "header");
        assert!(header("move_card")["description"].as_str().unwrap().contains("86400 seconds"), "{}", header("move_card"));
        assert_eq!(header("count"), Value::Null, "a streamed action takes no retry key");
        assert_eq!(header("ping"), Value::Null, "an action that needs no sign-in takes no retry key");
    }

    #[test]
    fn projects_routes_types_and_constraints() {
        let openapi = emit_openapi(&sample());
        assert_eq!(openapi["openapi"], "3.1.0");
        // Route → path.
        let op = &openapi["paths"]["/refund"]["post"];
        assert_eq!(
            op["requestBody"]["content"]["application/json"]["schema"]["$ref"],
            "#/components/schemas/RefundRequest"
        );
        assert!(op.get("security").is_some(), "approval-bearing route advertises security");
        // Refinement → JSON Schema constraint.
        let explanation =
            &openapi["components"]["schemas"]["RefundRequest"]["properties"]["explanation"];
        assert_eq!(explanation["minLength"], 20);
        assert_eq!(explanation["maxLength"], 500);
    }

    /// A program whose route and actions can return an error, read through
    /// the real contract: each lists the status both servers answer a
    /// returned `Err` with, and the body they send under it.
    const RETURNS_AN_ERROR: &str = r#"type Move:
    card: Int
    to: String

public type RefundError:
    @status(404)
    | PaymentNotFound
    | AlreadyGone

action refund(card: Int) -> Result<Int, RefundError> requires anyone:
    return Err(PaymentNotFound)

action claim(card: Int) -> Result<Move, Conflict<Move>> requires anyone:
    return Err(Taken(Move(card, "Done")))

action ping() -> String requires anyone:
    return "pong"

traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        if path.amount > 10:
            return Err("too much")
        return Ok(path.amount)

    route GET "/count" -> json Int:
        return 1
"#;

    #[test]
    fn a_returned_error_is_listed_with_the_status_both_servers_answer() {
        let contract = crate::sdk_gen::tests::contract_for(RETURNS_AN_ERROR);
        let status_of = |name: &str| contract.actions.iter().find(|a| a.callable.name == name).unwrap().returned_error_status;
        assert_eq!((status_of("refund"), status_of("claim"), status_of("ping")), (Some(422), Some(409), None));
        let route = |path: &str| contract.routes.iter().find(|r| r.path == path).unwrap().returned_error_status;
        assert_eq!((route("/spend/{amount}"), route("/count")), (Some(422), None));

        let openapi = emit_openapi(&contract);
        let spend = &openapi["paths"]["/spend/{amount}"]["get"]["responses"];
        let body = |status: &str| spend[status]["content"]["application/json"]["schema"].clone();
        assert_eq!(body("200"), corvid_public_json::schema::result_case("ok", schema_for_type_name("Int", Travels::Answered)), "{spend}");
        assert_eq!(body("422"), corvid_public_json::schema::result_case("err", schema_for_type_name("String", Travels::Answered)), "{spend}");
        assert!(spend.get("409").is_none(), "{spend}");

        let action = |name: &str| openapi["paths"][format!("/actions/{name}")]["post"]["responses"].clone();
        let refund = action("refund");
        assert_eq!(refund["422"]["content"]["application/json"]["schema"]["properties"]["err"]["$ref"], "#/components/schemas/RefundError", "{refund}");
        assert_eq!(refund["404"]["content"]["application/json"]["schema"]["properties"]["err"]["$ref"], "#/components/schemas/RefundError", "a case's own status is listed: {refund}");
        let refund_action = contract.actions.iter().find(|a| a.callable.name == "refund").unwrap();
        assert_eq!(refund_action.returned_error_status_by_case, Some(std::collections::BTreeMap::from([("PaymentNotFound".to_string(), 404)])));
        let claim = action("claim");
        assert_eq!(claim["409"]["content"]["application/json"]["schema"]["properties"]["tag"]["const"], "err", "{claim}");
        assert!(claim["409"]["description"].as_str().unwrap().contains("conflict"), "{claim}");
        assert!(claim.get("422").is_none(), "{claim}");
        let ping = action("ping");
        assert!(ping.get("422").is_none() && ping.get("409").is_none(), "an action that cannot return an error lists neither: {ping}");
        assert_eq!(ping["200"]["content"]["application/json"]["schema"]["type"], "string", "{ping}");
        assert!(openapi["paths"]["/count"]["get"]["responses"].get("422").is_none());
    }

    const ASKS_A_RULE: &str = r#"
type Person:
    name: String where len_between(2, 60)

type Refusal:
    reason: String

action add_person(name: String) -> Result<String, Refused> requires anyone:
    return Person.name.check(name.trim())

action add_people(name: String) -> Result<String, List<Refused>> requires anyone:
    return match Person.name.check(name.trim()):
        Ok(kept) -> Ok(kept)
        Err(one) -> Err([one])

action decline(name: String) -> Result<String, Refusal> requires anyone:
    return Err(Refusal(name))

traces: none

server people:
    route GET "/names/{name}" -> json Result<String, Refused>:
        return Person.name.check(path.name)

    route GET "/first" -> json Result<String, Refused>:
        return Person.name.check("Ada")
"#;

    /// An action, or a route, whose error is a `Refused` answers a
    /// returned one as a refused input: its `400` is described with the
    /// body a refused input has, `200` is only its `Ok` case, and no
    /// status is listed for a typed `Err`, so a generated client reads
    /// none from the body.
    #[test]
    fn a_returned_refusal_is_described_as_the_400_a_refused_input_gets() {
        let contract = crate::sdk_gen::tests::contract_for(ASKS_A_RULE);
        let status_of = |name: &str| contract.actions.iter().find(|a| a.callable.name == name).unwrap().returned_error_status;
        assert_eq!((status_of("add_person"), status_of("add_people"), status_of("decline")), (None, None, Some(422)));
        let refused = contract.types.iter().find(|ty| ty.name == "Refused").expect("the built-in record is described");
        let fields: Vec<&str> = refused.fields.iter().map(|field| field.name.as_str()).collect();
        assert_eq!(fields, ["field", "rule", "message", "found"]);

        let openapi = emit_openapi(&contract);
        let action = |name: &str| openapi["paths"][format!("/actions/{name}")]["post"]["responses"].clone();
        for name in ["add_person", "add_people"] {
            let answers = action(name);
            assert_eq!(
                answers["200"]["content"]["application/json"]["schema"],
                corvid_public_json::schema::result_case("ok", schema_for_type_name("String", Travels::Answered)),
                "{name}: {answers}"
            );
            assert_eq!(answers["400"]["content"]["application/json"]["schema"], input_refusal_schema(), "{name}: {answers}");
            assert_eq!(
                answers["400"]["description"],
                "Invalid request input, or a value the action refused: the body names each field, with the rule and the sentence for a person",
                "{name}: {answers}"
            );
            assert!(answers.get("422").is_none(), "{name}: {answers}");
        }
        // A program's own error type is answered with the value, as ever.
        let decline = action("decline");
        assert_eq!(decline["400"]["description"], "Invalid request input", "{decline}");
        assert_eq!(decline["422"]["content"]["application/json"]["schema"]["properties"]["err"]["$ref"], "#/components/schemas/Refusal", "{decline}");

        // A route with input shares its `400`; one with none gains it.
        let named = &openapi["paths"]["/names/{name}"]["get"]["responses"];
        assert!(named["400"]["description"].as_str().unwrap().ends_with("or a value the route refused: the body names each field, with the rule and the sentence for a person"), "{named}");
        let first = &openapi["paths"]["/first"]["get"]["responses"];
        assert_eq!(first["400"]["description"], "A value the route refused: the body names each field, with the rule and the sentence for a person", "{first}");
        assert_eq!(first["400"]["content"]["application/json"]["schema"], input_refusal_schema(), "{first}");
        assert!(first.get("422").is_none(), "{first}");
    }

    /// An action that needs a person's approval says so in its answers: a
    /// permitted caller is answered `202`, not `200`.
    #[test]
    fn an_action_lists_who_may_call_it_and_the_wait_for_approval() {
        let contract = crate::sdk_gen::tests::contract_for(
            r#"
identity shop:
    provider google
    provisioning:
        first_login: invited
        tenant: fixed("shop")
    roles:
        helper: "shifts.manage"
        manager: "shifts.manage, approvals.decide"

public type CancelError:
    @status(404)
    | NoSuchShift
    @status(409)
    | Started

@approval(role: "manager", risk: "cancels", data: "shift", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
action cancel(id: Int) -> Result<String, CancelError> requires permission("shifts.manage"):
    approve Cancel(id)
    return Ok("cancelled")

action look(id: Int) -> Int requires anyone:
    return id
"#,
        );
        let openapi = emit_openapi(&contract);
        let answers = |name: &str| openapi["paths"][format!("/actions/{name}")]["post"]["responses"].clone();
        let cancel = answers("cancel");
        let listed: Vec<&str> = cancel.as_object().unwrap().keys().map(String::as_str).collect();
        // No `422`: each case of its error names its own status.
        assert_eq!(listed, ["200", "202", "400", "401", "403", "404", "409"], "{cancel}");
        assert_eq!(cancel["202"]["content"]["application/json"]["schema"], approval_queued_schema(), "{cancel}");
        assert!(cancel["202"]["description"].as_str().unwrap().contains("role `manager`"), "{cancel}");
        assert_eq!(cancel["403"]["content"]["application/json"]["schema"]["required"], json!(["error"]), "{cancel}");
        let look = answers("look");
        assert_eq!(look.as_object().unwrap().keys().collect::<Vec<_>>(), ["200", "400"], "{look}");
    }

    #[test]
    fn a_case_that_names_its_status_is_listed_under_it_with_the_errors_body() {
        let mut contract = crate::sdk_gen::tests::contract_for(RETURNS_AN_ERROR);
        let refund = contract.actions.iter_mut().find(|a| a.callable.name == "refund").unwrap();
        refund.returned_error_status_by_case = Some(std::collections::BTreeMap::from([
            ("PaymentNotFound".to_string(), 404),
            ("Expired".to_string(), 400),
            ("Gone".to_string(), 404),
        ]));
        let openapi = emit_openapi(&contract);
        let refund = &openapi["paths"]["/actions/refund"]["post"]["responses"];
        let err = |status: &str| refund[status]["content"]["application/json"]["schema"]["properties"]["err"]["$ref"].clone();
        assert_eq!(err("404"), "#/components/schemas/RefundError", "{refund}");
        assert_eq!(err("422"), "#/components/schemas/RefundError", "a case with no status of its own keeps 422: {refund}");
        let not_found = refund["404"]["description"].as_str().unwrap();
        assert!(not_found.contains("`Gone`") && not_found.contains("`PaymentNotFound`"), "{refund}");
        // A case that names 400 shares it with a request refused before the
        // action ran: both bodies are listed, and told apart by their shape.
        let bad = &refund["400"]["content"]["application/json"]["schema"]["anyOf"];
        assert_eq!(bad[0]["properties"]["err"]["$ref"], "#/components/schemas/RefundError", "{refund}");
        assert_eq!(bad[1], input_refusal_schema(), "{refund}");
    }

    #[test]
    fn upload_field_projects_binary_and_multipart_body() {
        use crate::app_contract::ContractUpload;
        let mut c = sample();
        c.types.push(ContractType {
            name: "DocSubmission".into(),
            fields: vec![ContractField {
                label: None,
                json_key: None,
                name: "file".into(),
                type_name: "Upload<Pdf>".into(),
                bounds: Default::default(),
                ui: Default::default(),
                upload: Some(ContractUpload {
                    format: "Pdf".into(),
                    accepted_mime: vec!["application/pdf".into()],
                    max_bytes: Some(10 * 1024 * 1024),
                    retention_days: Some(7),
                }),
            }],
            variants: vec![],
        });
        c.routes.push(ContractRoute {
            method: "POST".into(),
            path: "/docs".into(),
            path_params: vec![],
            query_type: None,
            body_type: Some("DocSubmission".into()),
            upload: None,
            approval: None,
            request_media_type: None,
            response_type: "Answer".into(),
            returned_error_status: None,
            returned_error_status_by_case: None,
            response_media_type: None,
            page_statuses: vec![],
            requires: vec![],
            pagination: None,
            policy: None,
            verified: None,
            timeout_secs: None,
        });
        let openapi = emit_openapi(&c);
        // Body carrying an upload is multipart/form-data.
        let body = &openapi["paths"]["/docs"]["post"]["requestBody"]["content"];
        assert!(body.get("multipart/form-data").is_some(), "{body:?}");
        // The upload field is a size-constrained binary string.
        let file = &openapi["components"]["schemas"]["DocSubmission"]["properties"]["file"];
        assert_eq!(file["type"], "string");
        assert_eq!(file["format"], "binary");
        assert_eq!(file["contentMediaType"], "application/pdf");
        assert_eq!(file["maxLength"], 10 * 1024 * 1024);
    }

    #[test]
    fn direct_upload_route_projects_its_exact_boundary_policy() {
        let mut c = sample();
        c.routes.push(ContractRoute {
            method: "POST".into(),
            path: "/imports".into(),
            path_params: vec![],
            query_type: None,
            body_type: Some("Upload<Csv>".into()),
            upload: Some(ContractUpload {
                format: "Csv".into(),
                accepted_mime: vec!["text/csv".into()],
                max_bytes: Some(32),
                retention_days: None,
            }),
            approval: None,
            request_media_type: None,
            response_type: "Answer".into(),
            returned_error_status: None,
            returned_error_status_by_case: None,
            response_media_type: None,
            page_statuses: vec![],
            requires: vec![],
            pagination: None,
            policy: None,
            verified: None,
            timeout_secs: None,
        });
        let schema =
            &emit_openapi(&c)["paths"]["/imports"]["post"]["requestBody"]["content"]
                ["multipart/form-data"]["schema"];
        assert_eq!(schema["type"], "string");
        assert_eq!(schema["format"], "binary");
        assert_eq!(schema["contentMediaType"], "text/csv");
        assert_eq!(schema["maxLength"], 32);
    }

    #[test]
    fn page_route_projects_envelope_and_cursor_param() {
        use crate::app_contract::{Pagination, PaginationStyle};
        let mut c = sample();
        c.types.push(ContractType {
            name: "Item".into(),
            fields: vec![ContractField {
                label: None,
                json_key: None,
                name: "id".into(),
                type_name: "String".into(),
                bounds: Default::default(),
                ui: Default::default(),
                upload: None,
            }],
            variants: vec![],
        });
        c.routes.push(ContractRoute {
            method: "GET".into(),
            path: "/items".into(),
            path_params: vec![],
            query_type: None,
            body_type: None,
            upload: None,
            approval: None,
            request_media_type: None,
            response_type: "Page<Item>".into(),
            returned_error_status: None,
            returned_error_status_by_case: None,
            response_media_type: None,
            page_statuses: vec![],
            requires: vec![],
            pagination: Some(Pagination {
                style: PaginationStyle::Cursor,
                item_type: "Item".into(),
                cursor_param: Some("cursor".into()),
            }),
            policy: None,
            verified: None,
            timeout_secs: None,
        });
        let openapi = emit_openapi(&c);
        let op = &openapi["paths"]["/items"]["get"];
        // Optional cursor query parameter.
        let params = op["parameters"].as_array().unwrap();
        let cursor = params.iter().find(|p| p["name"] == "cursor").unwrap();
        assert_eq!(cursor["in"], "query");
        assert_eq!(cursor["required"], false);
        // Response is the page envelope: items array + next_cursor.
        let schema = &op["responses"]["200"]["content"]["application/json"]["schema"];
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["properties"]["items"]["type"], "array");
        assert_eq!(
            schema["properties"]["items"]["items"]["$ref"],
            "#/components/schemas/Item"
        );
        assert_eq!(schema["properties"]["next_cursor"]["type"], serde_json::json!(["string", "null"]));
    }

    #[test]
    fn identity_auth_routes_and_policy_project_to_openapi() {
        use crate::app_contract::{
            ContractAuthRoute, ContractIdentity, ContractRoutePolicy, ContractSession,
        };
        let mut c = sample();
        c.identities.push(ContractIdentity {
            name: "app_users".into(),
            providers: vec![],
            session: ContractSession {
                lifetime_secs: None,
                cookie_secure: true,
                cookie_http_only: true,
                same_site: "lax".into(),
                rotate_on_privilege_change: true,
            },
            auth_routes: vec![
                ContractAuthRoute {
                    method: "GET".into(),
                    path: "/auth/google/login".into(),
                    purpose: "login".into(),
                    provider: Some("google".into()),
                },
                ContractAuthRoute {
                    method: "GET".into(),
                    path: "/auth/session".into(),
                    purpose: "session".into(),
                    provider: None,
                },
            ],
            safeguards: vec!["authorization_code_with_pkce".into()],
            delegation_up_to_secs: None,
            linking: crate::app_contract::ContractLinking {
                confirmation_required: true,
                email_match: "never".into(),
                verified_domains: vec![],
            },
        });
        // A route with an auth policy.
        c.routes.push(ContractRoute {
            method: "GET".into(),
            path: "/admin".into(),
            path_params: vec![],
            query_type: None,
            body_type: None,
            upload: None,
            approval: None,
            request_media_type: None,
            response_type: "Answer".into(),
            returned_error_status: None,
            returned_error_status_by_case: None,
            response_media_type: None,
            page_statuses: vec![],
            requires: vec![],
            pagination: None,
            policy: Some(ContractRoutePolicy {
                authenticated: true,
                roles: vec!["admin".into()],
                permissions: vec![],
            }),
            verified: None,
            timeout_secs: None,
        });
        let openapi = emit_openapi(&c);
        // Auth login path is present and carries the safeguards.
        let login = &openapi["paths"]["/auth/google/login"]["get"];
        assert_eq!(login["tags"][0], "auth");
        assert_eq!(login["x-corvid-auth-safeguards"][0], "authorization_code_with_pkce");
        assert!(openapi["paths"]["/auth/session"]["get"].is_object());
        // The policy route advertises session security scoped to the role.
        let admin = &openapi["paths"]["/admin"]["get"];
        let scopes = &admin["security"][0]["corvidSession"];
        assert_eq!(scopes[0], "role:admin");
    }

    #[test]
    fn is_valid_json_and_declares_security_scheme() {
        let openapi = emit_openapi(&sample());
        assert_eq!(
            openapi["components"]["securitySchemes"]["corvidSession"]["type"],
            "apiKey"
        );
        // Round-trips as JSON.
        let s = serde_json::to_string(&openapi).unwrap();
        let _: Value = serde_json::from_str(&s).unwrap();
    }

    /// A refusal's schema gives each key of an entry the type the answer
    /// writes it with: `missing` is a boolean, `value` is any JSON and
    /// the one key that may be left out, the rest are text.
    #[test]
    fn a_refused_entrys_schema_types_each_key_as_it_is_written() {
        let schema = input_refusal_schema();
        let entry = &schema["properties"]["refused"]["items"]["properties"];
        assert_eq!(entry["missing"], json!({"type": "boolean"}), "{schema}");
        for text in ["path", "in", "label", "message", "found", "rule"] {
            assert_eq!(entry[text], json!({"type": "string"}), "`{text}`: {schema}");
        }
        assert_eq!(entry["value"], json!({}), "any JSON: {schema}");
        assert_eq!(entry.as_object().map(|keys| keys.len()), Some(8), "{schema}");
        let required = schema["properties"]["refused"]["items"]["required"].as_array().expect("required keys");
        assert_eq!(required.len(), 7, "{schema}");
        assert!(required.contains(&json!("label")), "`label` is always written: {schema}");
        assert!(!required.contains(&json!("value")), "`value` may be left out: {schema}");
    }

    /// The generated clients read each refused value from the error by the
    /// keys the servers write, so a key added there is added to both.
    #[test]
    fn the_clients_read_every_key_of_a_refused_value() {
        let typescript = include_str!("../../../sdk/typescript/client/src/errors.ts");
        let python = include_str!("sdk_gen/python_http.py");
        let of = |text: &str, start: &str, end: &str| text.split_once(start).unwrap().1.split_once(end).unwrap().0.to_string();
        let typescript = of(typescript, "interface RefusedEntry {", "}");
        let python = of(python, "class CorvidRefused:", "class ");
        for sample in sample_input_refusals() {
            for key in sample["refused"][0].as_object().unwrap().keys() {
                assert!(typescript.contains(&format!("readonly {key}: ")) || typescript.contains(&format!("readonly {key}?: ")), "TypeScript lacks `{key}`");
                let field = if key == "in" { "in_" } else { key };
                assert!(python.contains(&format!("    {field}: ")), "Python lacks `{key}`");
            }
        }
    }

    /// The schema describes the body that is really sent, for every kind
    /// of refusal: each key an answer writes is a property, the keys
    /// every refusal that names a value has are the ones documented
    /// (`path`, `rule` and `message`, the first entry's own), and only
    /// `error` and `detail` are required, since a refusal of the whole
    /// request has no more. A body with a rule of the program's own once
    /// had `field`, `rule` and `message`, which the schema did not allow.
    #[test]
    fn a_refusals_schema_describes_every_key_any_refusal_writes() {
        use corvid_public_json::refused_input::{BESIDE_THE_LIST, OLDER_KEYS};
        let schema = input_refusal_schema();
        let described: Vec<&str> = schema["properties"].as_object().unwrap().keys().map(String::as_str).collect();
        let samples = sample_input_refusals();
        for sample in &samples {
            for key in sample.as_object().unwrap().keys() {
                assert!(described.contains(&key.as_str()), "`{key}` is sent and not described: {sample}");
            }
            for key in BESIDE_THE_LIST {
                assert_eq!(sample[key], sample["refused"][0][key], "`{key}` beside the list: {sample}");
            }
        }
        let mut documented: Vec<&str> = ["error", "detail", "refused"].into_iter().chain(BESIDE_THE_LIST).chain(OLDER_KEYS).collect();
        documented.sort_unstable();
        assert_eq!(described, documented, "{schema}");
        // Every older key is written by one sample at least, so none is described from nothing.
        for key in OLDER_KEYS {
            assert!(samples.iter().any(|sample| sample.get(key).is_some()), "`{key}` is in no sample");
        }
        assert_eq!(schema["required"], json!(["detail", "error"]), "{schema}");
        assert_eq!(schema["additionalProperties"], json!(false), "{schema}");
    }

    /// A table write's conflict is described as the sum type it is on
    /// the wire, each case with the row as its one field, `Deleted` with
    /// none.
    #[test]
    fn a_conflict_projects_as_a_sum_type_over_its_row() {
        let schema = schema_for_type_name("Conflict<Member>", Travels::Answered);
        let cases = schema["oneOf"].as_array().expect("one alternative per case");
        let names: Vec<&str> = cases.iter().map(|c| c["properties"]["variant"]["const"].as_str().unwrap()).collect();
        assert_eq!(names, ["Changed", "Deleted", "Taken"]);
        assert_eq!(cases[0]["properties"]["type"]["const"], "Conflict");
        assert_eq!(cases[0]["properties"]["fields"]["prefixItems"][0]["$ref"], "#/components/schemas/Member");
        assert_eq!(cases[1]["properties"]["fields"]["maxItems"], 0);
    }

    const TRIPS: &str = "\
public choice Season:
    Spring
    Summer

public choice Leg:
    Rest
    Ride(far: Int)

public type Trip:
    season: Season
    legs: List<Leg>

public type Stop:
    name: String
    leg: Leg

public type Booked:
    trip: Trip
    stop: Stop

action book(trip: Trip) -> Booked requires anyone:
    return Booked(trip, Stop(\"Home\", Rest))

action turn(season: Season, stop: Stop) -> Season requires anyone:
    return season

traces: none

server trips:
    route POST \"/trips\" body Trip -> json Booked:
        return Booked(body, Stop(\"Home\", Rest))

    route POST \"/stops\" body Stop -> json Stop:
        return body

    route GET \"/seasons/{season: Season}\" -> json Season:
        return path.season
";

    /// A plain choice is read from its option's name, so a request's
    /// description gives the name first and then the object, under
    /// `<Name>.request`, and so has every type that holds one. An answer's
    /// description is the object alone, as before. A type that holds no
    /// plain choice has the one description.
    #[test]
    fn a_plain_choice_is_described_by_name_for_a_request_and_as_the_object_for_an_answer() {
        use corvid_public_json::schema;
        let contract = crate::sdk_gen::tests::contract_for(TRIPS);
        let openapi = emit_openapi(&contract);
        let schemas = &openapi["components"]["schemas"];
        let object = |name: &str| schema::variant("Season", name, vec![]);

        assert_eq!(schemas["Season"], schema::sum(vec![object("Spring"), object("Summer")]), "{schemas:#}");
        assert_eq!(
            schemas["Season.request"],
            json!({ "oneOf": [{ "type": "string", "enum": ["Spring", "Summer"] }, object("Spring"), object("Summer")] }),
            "{schemas:#}"
        );
        // A record that holds one refers to each description in its place.
        assert_eq!(schemas["Trip"]["properties"]["season"]["$ref"], "#/components/schemas/Season");
        assert_eq!(schemas["Trip.request"]["properties"]["season"]["$ref"], "#/components/schemas/Season.request");
        // A choice with an option that carries data has the one form, so
        // it and the record holding only it are described once.
        assert_eq!(schemas["Trip.request"]["properties"]["legs"], schemas["Trip"]["properties"]["legs"]);
        let named: Vec<&str> = schemas.as_object().unwrap().keys().map(String::as_str).collect();
        // `Booked` holds a `Trip`, so it has a request form too, though no
        // request here sends one: the split follows what a type holds.
        assert_eq!(named, ["Booked", "Booked.request", "Leg", "Season", "Season.request", "Stop", "Trip", "Trip.request"], "{schemas:#}");

        let body = |path: &str| openapi["paths"][path]["post"]["requestBody"]["content"]["application/json"]["schema"].clone();
        let answer = |path: &str, method: &str| openapi["paths"][path][method]["responses"]["200"]["content"]["application/json"]["schema"].clone();
        assert_eq!(body("/trips")["$ref"], "#/components/schemas/Trip.request");
        assert_eq!(answer("/trips", "post")["$ref"], "#/components/schemas/Booked");
        assert_eq!(body("/stops"), answer("/stops", "post"));
        // A path segment and an action's parameters are sent too.
        let season = &openapi["paths"]["/seasons/{season}"]["get"];
        assert_eq!(season["parameters"][0]["schema"]["$ref"], "#/components/schemas/Season.request", "{season:#}");
        assert_eq!(answer("/seasons/{season}", "get")["$ref"], "#/components/schemas/Season");
        assert_eq!(body("/actions/book")["$ref"], "#/components/schemas/Trip.request");
        assert_eq!(answer("/actions/book", "post")["$ref"], "#/components/schemas/Booked");
        let turn = body("/actions/turn");
        assert_eq!(turn["properties"]["season"]["$ref"], "#/components/schemas/Season.request", "{turn:#}");
        assert_eq!(turn["properties"]["stop"]["$ref"], "#/components/schemas/Stop", "{turn:#}");
        assert_eq!(answer("/actions/turn", "post")["$ref"], "#/components/schemas/Season");
        // A form sends the name, which the same description now allows.
        let form = &openapi["paths"]["/actions/turn"]["post"]["requestBody"]["content"]["application/x-www-form-urlencoded"]["schema"];
        assert_eq!(form, &turn);

        // Every reference reaches a description.
        fn references(at: &Value, into: &mut Vec<String>) {
            match at {
                Value::Object(fields) => {
                    if let Some(Value::String(reference)) = fields.get("$ref") {
                        into.push(reference.clone());
                    }
                    fields.values().for_each(|value| references(value, into));
                }
                Value::Array(items) => items.iter().for_each(|item| references(item, into)),
                _ => {}
            }
        }
        let mut reached = Vec::new();
        references(&openapi, &mut reached);
        for reference in reached {
            let name = reference.strip_prefix("#/components/schemas/").expect("a local reference");
            assert!(schemas[name].is_object(), "{reference} reaches nothing");
        }
    }

    /// The assistant is shown the same: a tool's input is a request, so a
    /// plain choice is its option's name first, under the type's own name.
    #[test]
    fn a_tool_is_told_a_plain_choices_name_first() {
        let signed_in = "identity users:\n    provider google\n    provisioning:\n        first_login: open\n        tenant: fixed(\"public\")\n    roles:\n        planner: \"trips.book\"\n\n";
        let offered = TRIPS.replace(
            "action book(trip: Trip) -> Booked requires anyone:\n",
            "action book(trip: Trip) -> Booked requires permission(\"trips.book\"):\n    assistants: allow \"Book a trip.\"\n",
        );
        assert_ne!(offered, TRIPS);
        let source = format!("{signed_in}{offered}");
        let contract = crate::sdk_gen::tests::contract_for(&source);
        let tools = crate::assistant_tools::offered(&contract);
        let book = &tools.iter().find(|tool| tool.name == "book").expect("the tool").input_schema;
        assert_eq!(book["properties"]["season"]["$ref"], "#/$defs/Season", "{book:#}");
        assert_eq!(book["$defs"]["Season"]["oneOf"][0], json!({ "type": "string", "enum": ["Spring", "Summer"] }), "{book:#}");
        assert_eq!(book["$defs"]["Season"]["oneOf"].as_array().map(Vec::len), Some(3), "{book:#}");
        assert!(!book.to_string().contains(REQUEST_SUFFIX), "{book:#}");
    }
}
