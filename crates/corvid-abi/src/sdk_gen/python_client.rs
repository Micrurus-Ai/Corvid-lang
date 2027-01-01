//! Python method signatures and calls share the model generator's types.
use super::{python::annotation, SdkRefusal, TypeName};
use crate::action_files::{file_input, no_method, FileInput};
use crate::app_contract::{
    ApplicationContract, ContractAction, ContractRoute, RAW_BODY_MEDIA_TYPE,
};
use std::collections::BTreeSet;

const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";
const STREAM: &str = "text/event-stream";

pub(super) fn emit(contract: &ApplicationContract) -> Result<String, SdkRefusal> {
    let mut out = format!("\n\n{}", include_str!("python_http.py"));
    let mut names = BTreeSet::new();
    let mut places = Vec::new();
    for ty in &contract.types {
        if matches!(
            ty.name.as_str(),
            "CorvidClient" | "CorvidHTTPError" | "CorvidApprovalPending" | "CorvidRefused"
        ) {
            places.push(format!(
                "type {} would replace a Python client type",
                ty.name
            ));
        }
    }
    // The OpenAPI projection already resolves uploads inside records.
    let api = crate::openapi::emit_openapi(contract);
    for route in &contract.routes {
        let endpoint = format!("{} {}", route.method, route.path);
        let name = endpoint
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("_")
            .to_ascii_lowercase();
        let operation = &api["paths"][&route.path][route.method.to_ascii_lowercase()];
        let content = &operation["requestBody"]["content"];
        if route.verified.is_some() {
            places.push(format!(
                "{endpoint} needs a provider signature, which the Python client cannot create yet"
            ));
        } else if content.get("multipart/form-data").is_some() {
            places.push(format!(
                "{endpoint} needs multipart input, which the Python client cannot send yet"
            ));
        } else if !names.insert(name.clone()) {
            places.push(format!("{endpoint} repeats Python method {name}"));
        } else {
            out.push_str(&route_method(route, &name));
        }
    }
    for action in &contract.actions {
        if file_input(action, contract) == FileInput::Required {
            out.push_str(&format!("\n    # {}\n", no_method(action)));
            continue;
        }
        let name = identifier(&action.callable.name);
        let parameters: BTreeSet<_> = action
            .callable
            .inputs
            .iter()
            .map(|p| identifier(&p.name))
            .collect();
        if parameters.len() != action.callable.inputs.len() {
            places.push(format!(
                "{} has two inputs with the same Python name",
                action.path()
            ));
        } else if action.progress.as_ref().is_some_and(|p| p.durable) {
            places.push(format!(
                "{} needs a durable run receipt, which the Python client cannot read yet",
                action.path()
            ));
        } else if !names.insert(name.clone()) {
            places.push(format!(
                "{} conflicts with Python client method {name}",
                action.path()
            ));
        } else {
            out.push_str(&action_method(action, &name));
        }
    }
    if places.is_empty() {
        Ok(out)
    } else {
        Err(SdkRefusal { places })
    }
}

fn identifier(name: &str) -> String {
    if name.starts_with('_') {
        return format!("corvid{name}");
    }
    match name {
        "False" | "None" | "True" | "and" | "as" | "assert" | "async" | "await" | "break"
        | "class" | "continue" | "def" | "del" | "elif" | "else" | "except" | "finally" | "for"
        | "from" | "global" | "if" | "import" | "in" | "is" | "lambda" | "nonlocal" | "not"
        | "or" | "pass" | "raise" | "return" | "try" | "while" | "with" | "yield" | "self"
        | "to_json" => format!("{name}_"),
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk_gen::tests::contract_for;

    #[test]
    fn a_multipart_route_is_named_in_the_refusal() {
        let contract = contract_for(
            r#"traces: none

server imports:
    @upload(max_bytes: 32, mime: "text/csv")
    route POST "/imports" body Upload<Csv> -> json Int:
        return body.size()
"#,
        );
        let refusal = emit(&contract).unwrap_err();
        assert!(refusal.to_string().contains("POST /imports"));
    }

    #[test]
    fn a_route_cannot_silently_replace_an_action() {
        let contract = contract_for(
            r#"action get_cards() -> Int requires anyone:
    return 1

traces: none

server board:
    route GET "/cards" -> json Int:
        return 2
"#,
        );
        let refusal = emit(&contract).unwrap_err();
        assert!(refusal.to_string().contains("/actions/get_cards"));
    }

    /// A call that can return an error reads the status that error is
    /// answered with from the contract, and only that status as its `Err`.
    #[test]
    fn a_call_that_can_return_an_error_names_the_status_it_is_answered_with() {
        let contract = contract_for(
            r#"action lend(days: Int) -> Result<Int, String> requires anyone:
    return Err("too long")

action ping() -> String requires anyone:
    return "pong"

traces: none

server board:
    route GET "/spend/{amount: Int}" -> json Result<Int, String>:
        return Err("too much")
"#,
        );
        let client = emit(&contract).unwrap();
        let call = |name: &str| client.lines().find(|line| line.contains("self._call(") &&line.contains(name)).unwrap_or_default().to_owned();
        assert!(call("/actions/lend").ends_with(", returned_error_status=422)"), "{client}");
        assert!(call("/spend/{amount}").ends_with(", returned_error_status=422)"), "{client}");
        assert!(!call("/actions/ping").contains("returned_error_status"), "{client}");
    }

    /// An action whose retried call is answered once takes a retry key, and
    /// no other does: the server refuses a key it cannot honour.
    #[test]
    fn only_an_action_that_takes_a_retry_key_has_a_place_for_one() {
        let client = emit(&contract_for(crate::sdk_gen::tests::RETRIED)).unwrap();
        assert!(client.contains("def move_card(self, card: int, *, retry_key: Optional[str] = None) -> str:"), "{client}");
        assert!(client.contains("def dial(self, call: str, retry_key: str, *, retry_key_: Optional[str] = None)"), "{client}");
        assert!(client.contains("retry_key=retry_key_, returned_error_status=422)"), "{client}");
        assert!(client.contains("def ping(self) -> str:"), "{client}");
        assert!(client.contains("def count(self, from_: int) -> _Iterator[int]:"), "{client}");
    }

    /// A returned `Refused` is answered as a refused input is, which the
    /// client raises, so the call returns its `Ok` alone.
    #[test]
    fn a_call_that_can_return_a_refusal_returns_its_ok_alone() {
        let client = emit(&contract_for(
            r#"type Person:
    name: String where len_between(2, 60)

action rename(name: String) -> Result<String, Refused> requires anyone:
    return Person.name.check(name.trim())

action lend(days: Int) -> Result<Int, String> requires anyone:
    return Err("too long")

traces: none

server people:
    route GET "/tidy/{name}" -> json Result<String, Refused>:
        return Person.name.check(path.name)
"#,
        ))
        .unwrap();
        assert!(client.contains("def rename(self, name: str) -> Ok[str]:"), "{client}");
        assert!(client.contains("def get_tidy_name(self, path_name: str) -> Ok[str]:"), "{client}");
        assert!(client.contains("def lend(self, days: int) -> Union[Ok[int], Err[str]]:"), "{client}");
    }

    #[test]
    fn a_call_whose_error_cases_name_their_statuses_names_each() {
        let mut contract = contract_for(
            r#"action lend(days: Int) -> Result<Int, String> requires anyone:
    return Err("too long")

traces: none
"#,
        );
        contract.actions[0].returned_error_status_by_case = Some(std::collections::BTreeMap::from([("NotFound".to_string(), 404)]));
        let client = emit(&contract).unwrap();
        let call = client.lines().find(|line| line.contains("self._call(") && line.contains("/actions/lend")).unwrap_or_default();
        assert!(call.ends_with(", returned_error_status=(404, 422))"), "{client}");
    }
}

fn route_method(route: &ContractRoute, name: &str) -> String {
    let mut args = vec!["self".to_string()];
    let mut path = serde_json::to_string(&route.path).unwrap();
    for input in &route.path_params {
        let param = format!("path_{}", input.name);
        args.push(format!(
            "{param}: {}",
            annotation(&TypeName::parse(&input.type_name))
        ));
        path.push_str(&format!(
            ".replace(\"{{{}}}\", _segment(to_json({param}, {:?})))",
            input.name, input.type_name
        ));
    }
    let mut call = format!("{:?}, {path}, {:?}", route.method, route.response_type);
    if let Some(query) = &route.query_type {
        args.push(format!("query: {}", annotation(&TypeName::parse(query))));
        call.push_str(&format!(", query=_fields(query, {query:?})"));
    }
    if let Some(body) = &route.body_type {
        let media = route.request_media_type.as_deref().unwrap_or(JSON);
        let (ty, value) = match media {
            RAW_BODY_MEDIA_TYPE => ("bytes".into(), "body".into()),
            FORM => (
                annotation(&TypeName::parse(body)),
                format!("_fields(body, {body:?})"),
            ),
            _ => (
                annotation(&TypeName::parse(body)),
                format!("to_json(body, {body:?})"),
            ),
        };
        args.push(format!("body: {ty}"));
        call.push_str(&format!(", body={value}, media={media:?}"));
    }
    call.push_str(&returned_error(route.returned_error_status, route.returned_error_status_by_case.as_ref()));
    method(
        name,
        args,
        call,
        &route.response_type,
        route.response_media_type.as_deref(),
        route.approval.is_some(),
        crate::action_status::returns_a_refusal(&route.response_type, route.returned_error_status),
    )
}

/// The status a returned `Err` is answered with, from the contract, as the
/// call's argument: that answer is read as the typed `Err`.
/// The statuses a returned `Err` is answered with, as the client is given
/// them: one number when there is one, so a program that names no case's
/// status is generated as before, or a tuple when a case names its own.
fn returned_error(status: Option<u16>, by_case: Option<&std::collections::BTreeMap<String, u16>>) -> String {
    match crate::action_status::listed_statuses(status, by_case).as_slice() {
        [] => String::new(),
        [one] => format!(", returned_error_status={one}"),
        many => format!(", returned_error_status=({})", many.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")),
    }
}

fn action_method(action: &ContractAction, name: &str) -> String {
    let callable = &action.callable;
    let mut args = vec!["self".to_string()];
    let mut values = Vec::new();
    for input in &callable.inputs {
        let param = identifier(&input.name);
        args.push(format!(
            "{param}: {}",
            annotation(&TypeName::parse(&input.type_name))
        ));
        let value = format!("to_json({param}, {:?})", input.type_name);
        if action.input_type.is_some() {
            values.push(value);
        } else {
            values.push(format!("{:?}: {value}", input.name));
        }
    }
    // Only an action the server answers once takes a retry key, by name, so
    // a key sent to any other is an error here and not a refusal there.
    let mut key = String::new();
    if action.retry_key.is_some() {
        let taken = |name: &str| callable.inputs.iter().any(|input| identifier(&input.name) == name);
        let param = crate::ts_names::free("retry_key".to_string(), taken);
        args.push(format!("*, {param}: Optional[str] = None"));
        key = format!(", retry_key={param}");
    }
    let mut body = values.join(", ");
    if action.input_type.is_none() {
        body = format!("{{{body}}}");
    }
    let call = format!(
        "\"POST\", {:?}, {:?}, body={body}, media={JSON:?}, action=True{key}{}",
        action.path(),
        callable.output_type,
        returned_error(action.returned_error_status, action.returned_error_status_by_case.as_ref())
    );
    let reply = callable.capabilities.streaming.then_some(STREAM);
    method(
        name,
        args,
        call,
        &callable.output_type,
        reply,
        action.approval.is_some(),
        crate::action_status::returns_a_refusal(&callable.output_type, action.returned_error_status),
    )
}

fn method(
    name: &str,
    args: Vec<String>,
    mut call: String,
    output: &str,
    media: Option<&str>,
    approval: bool,
    refusal: bool,
) -> String {
    let ty = TypeName::parse(output);
    let mut result = match media {
        Some(STREAM) => format!("_Iterator[{}]", annotation(&ty)),
        Some("text/html") => "str".into(),
        Some(_) => "bytes".into(),
        // A returned `Refused` is answered as a refused input is, which the
        // client raises, so the call returns its `Ok` alone.
        None if refusal => format!("Ok[{}]", annotation(ty.arg(0))),
        None => annotation(&ty),
    };
    if let Some(media) = media {
        call.push_str(&format!(", reply={media:?}"));
    }
    if approval {
        result = format!("Union[{result}, CorvidApprovalPending]");
    }
    format!(
        "\n    def {name}({}) -> {result}:\n        answer: {result} = self._call({call})\n        return answer\n",
        args.join(", ")
    )
}
