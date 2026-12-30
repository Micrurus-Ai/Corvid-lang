//! The actions an application offers to assistants, as the Model Context
//! Protocol's `tools/list` shows them: each one's name, what an assistant
//! reads to decide whether to call it, and its input schema.
//!
//! Worked out from the application contract, so `corvid serve` and a built
//! server, which carries the list in its runner's table, show an assistant
//! the same tools (`docs/proposals/built-servers-serve-assistants.md`).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app_contract::ApplicationContract;

/// An action offered to assistants.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssistantTool {
    pub name: String,
    /// The `assistants:` line's words, and why the action is retired when
    /// it is.
    pub description: String,
    /// Whether the line is `allow`; otherwise each call waits for the
    /// person (`confirm`).
    pub allows: bool,
    pub input_schema: Value,
}

/// Every action the contract offers to assistants, in its order.
pub fn offered(contract: &ApplicationContract) -> Vec<AssistantTool> {
    let components = json!({ "schemas": crate::openapi::component_schemas(&contract.types) });
    // A tool's input is a request: each type is described as a request
    // may send it, a plain choice by its option's name first.
    let forms = crate::openapi::request_forms(&contract.types);
    contract
        .actions
        .iter()
        .filter_map(|action| {
            let line = action.assistants.as_ref()?;
            // A retired action tells the assistant why and what to prefer.
            let description = match &action.retired {
                Some(reason) => format!("{} This action is retired: {reason}", line.description),
                None => line.description.clone(),
            };
            Some(AssistantTool {
                name: action.callable.name.clone(),
                description,
                allows: line.mode == "allow",
                input_schema: tool_input_schema(crate::openapi::action_input_schema(action, &forms), &components),
            })
        })
        .collect()
}

/// A tool's input schema, from an action's.
///
/// The Model Context Protocol says a tool's input schema is an object
/// schema at its top level, and a model's provider refuses a tool whose
/// schema is only a reference (`input_schema.type: Field required`). An
/// action that takes one record is described as a `$ref` to that record,
/// so here the record's own schema takes the reference's place.
///
/// What the schema refers to further down (a record inside the record, a
/// choice) is carried in `$defs`, where JSON Schema keeps definitions and
/// where a model's provider looks for them. The application's contract
/// keeps them under `components/schemas`, which is OpenAPI's place; a
/// reference there is not followed by a provider, and a model left
/// without a field's shape guesses it. Only the definitions the tool
/// reaches are carried, so a tool's description does not grow with the
/// application.
///
/// A type the contract describes twice, as a request sends it and as an
/// answer writes it, is carried under its own name: everything in a
/// tool's input is sent, so there is one description of each type here
/// and nothing for `.request` to tell apart.
pub fn tool_input_schema(mut schema: Value, components: &Value) -> Value {
    const IN_THE_CONTRACT: &str = "#/components/schemas/";
    let named = schema
        .get("$ref")
        .and_then(|reference| reference.as_str())
        .and_then(|reference| reference.strip_prefix(IN_THE_CONTRACT))
        .and_then(|name| components["schemas"].get(name));
    if let Some(record) = named {
        schema = record.clone();
    }
    // The name a component is carried under: its type's.
    fn carried_as(component: &str) -> &str {
        component.strip_suffix(crate::openapi::REQUEST_SUFFIX).unwrap_or(component)
    }
    // Point each reference at `$defs`, and note the component it reaches.
    fn repoint(at: &mut Value, reached: &mut Vec<String>) {
        match at {
            Value::Object(fields) => {
                if let Some(Value::String(reference)) = fields.get_mut("$ref") {
                    if let Some(component) = reference.strip_prefix(IN_THE_CONTRACT) {
                        let component = component.to_string();
                        *reference = format!("#/$defs/{}", carried_as(&component));
                        reached.push(component);
                    }
                }
                fields.values_mut().for_each(|value| repoint(value, reached));
            }
            Value::Array(items) => items.iter_mut().for_each(|item| repoint(item, reached)),
            _ => {}
        }
    }
    let mut waiting = Vec::new();
    repoint(&mut schema, &mut waiting);
    let mut carried = serde_json::Map::new();
    while let Some(component) = waiting.pop() {
        if carried.contains_key(carried_as(&component)) {
            continue;
        }
        let Some(definition) = components["schemas"].get(&component) else { continue };
        let mut definition = definition.clone();
        repoint(&mut definition, &mut waiting);
        carried.insert(carried_as(&component).to_string(), definition);
    }
    if !carried.is_empty() {
        schema["$defs"] = Value::Object(carried);
    }
    schema
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record behind a reference is inlined, and what it refers to is
    /// carried in `$defs`, once each, with nothing it does not reach.
    #[test]
    fn a_tool_schema_is_an_object_with_what_it_reaches() {
        let components = json!({ "schemas": {
            "Card": { "type": "object", "properties": { "column": { "$ref": "#/components/schemas/Column" } } },
            "Column": { "type": "string", "enum": ["todo", "done"] },
            "Unused": { "type": "string" },
        }});
        let schema = tool_input_schema(json!({ "$ref": "#/components/schemas/Card" }), &components);
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["properties"]["column"]["$ref"], "#/$defs/Column");
        assert_eq!(schema["$defs"].as_object().unwrap().keys().collect::<Vec<_>>(), ["Column"]);
    }

    /// A tool's input is all sent, so a type described twice in the
    /// contract is carried once, under its own name, as a request sends
    /// it: a plain choice by its option's name first.
    #[test]
    fn a_tool_carries_a_type_as_a_request_sends_it_under_its_own_name() {
        use crate::app_contract::{ContractField, ContractType, ContractVariant};
        let field = |name: &str, type_name: &str| ContractField {
            name: name.into(),
            type_name: type_name.into(),
            bounds: Default::default(),
            ui: Default::default(),
            upload: None,
            label: None,
            json_key: None,
        };
        let option = |name: &str| ContractVariant { name: name.into(), fields: vec![], status: None, ui: Default::default() };
        let types = [
            ContractType { name: "Season".into(), fields: vec![], variants: vec![option("Spring"), option("Summer")] },
            ContractType { name: "Trip".into(), fields: vec![field("season", "Season"), field("days", "Int")], variants: vec![] },
        ];
        let components = json!({ "schemas": crate::openapi::component_schemas(&types) });
        let schema = tool_input_schema(json!({ "$ref": "#/components/schemas/Trip.request" }), &components);
        assert_eq!(schema["properties"]["season"]["$ref"], "#/$defs/Season", "{schema}");
        assert_eq!(schema["$defs"].as_object().unwrap().keys().collect::<Vec<_>>(), ["Season"], "{schema}");
        assert_eq!(schema["$defs"]["Season"]["oneOf"][0], json!({ "type": "string", "enum": ["Spring", "Summer"] }), "{schema}");
        assert!(!schema.to_string().contains(crate::openapi::REQUEST_SUFFIX), "{schema}");
    }
}
