//! Types the Kotlin SDK generator cannot write yet, refused by name before
//! any code is generated, so no generated client fails to compile. The
//! TypeScript client, and the Swift and Python SDKs, write them (review
//! item 15); Kotlin waits for a Kotlin compiler in CI to prove its form.
//!
//! A `Tensor<Element, [dims]>` has a JSON form (`{element, shape, data}`),
//! but no SDK emitter has a tensor type, and the type-name parser does not
//! read a shape. A model's outputs record is named `detector.Outputs`,
//! which none of TypeScript, Kotlin, Python or Swift can declare. Both are
//! planned on the roadmap; until they ship, the generators refuse.

use crate::app_contract::{ApplicationContract, ContractCallable, ContractField, ContractParam};

/// Why a contract cannot be written as an SDK: each place that holds a
/// type no generator writes yet, with that type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkRefusal {
    pub places: Vec<String>,
}

impl std::fmt::Display for SdkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "this contract holds types the Kotlin SDK cannot write yet, so it was not generated:")?;
        for place in &self.places {
            writeln!(f, "  - {place}")?;
        }
        write!(
            f,
            "the TypeScript client and the Swift and Python SDKs write them; Kotlin gains them in a later step. Meanwhile return the values a client needs, such as `tensor.to_list()`"
        )
    }
}

impl std::error::Error for SdkRefusal {}

/// Every place in `contract` that holds a type, with the type's name: a
/// type and its fields, a route's inputs and response, a live view's
/// rows, and each action, agent and prompt.
fn typed_places(contract: &ApplicationContract) -> Vec<(String, String)> {
    let mut places = Vec::new();
    let mut add = |place: String, type_name: &str| places.push((place, type_name.to_string()));
    let fields = |add: &mut dyn FnMut(String, &str), owner: &str, fields: &[ContractField]| {
        for field in fields {
            add(format!("field `{}` of `{owner}`", field.name), &field.type_name);
        }
    };
    let params = |add: &mut dyn FnMut(String, &str), owner: &str, params: &[ContractParam]| {
        for param in params {
            add(format!("input `{}` of {owner}", param.name), &param.type_name);
        }
    };
    let callable = |add: &mut dyn FnMut(String, &str), kind: &str, callable: &ContractCallable| {
        let owner = format!("{kind} `{}`", callable.name);
        params(add, &owner, &callable.inputs);
        add(format!("the result of {owner}"), &callable.output_type);
        if let Some(page) = &callable.capabilities.pagination {
            add(format!("the items of {owner}"), &page.item_type);
        }
    };
    for ty in &contract.types {
        add(format!("the type `{}`", ty.name), &ty.name);
        fields(&mut add, &ty.name, &ty.fields);
        for variant in &ty.variants {
            fields(&mut add, &format!("{}.{}", ty.name, variant.name), &variant.fields);
        }
    }
    for route in &contract.routes {
        let owner = format!("route `{} {}`", route.method, route.path);
        params(&mut add, &owner, &route.path_params);
        for (part, ty) in [("query", &route.query_type), ("body", &route.body_type)] {
            if let Some(ty) = ty {
                add(format!("the {part} of {owner}"), ty);
            }
        }
        add(format!("the response of {owner}"), &route.response_type);
        if let Some(page) = &route.pagination {
            add(format!("the items of {owner}"), &page.item_type);
        }
    }
    for live in &contract.live {
        let owner = format!("live `{}`", live.name);
        params(&mut add, &owner, &live.path_params);
        add(format!("the rows of {owner}"), &live.row_type);
    }
    for action in &contract.actions {
        callable(&mut add, "action", &action.callable);
        if let Some(input) = &action.input_type {
            add(format!("the input of action `{}`", action.callable.name), input);
        }
    }
    for agent in &contract.agents {
        callable(&mut add, "agent", agent);
    }
    for prompt in &contract.prompts {
        callable(&mut add, "prompt", prompt);
    }
    places
}

/// Refuse `contract` for the Kotlin SDK if any place in it holds a type it
/// does not write yet.
pub fn refuse_unwritable(contract: &ApplicationContract) -> Result<(), SdkRefusal> {
    let places: Vec<String> = typed_places(contract)
        .into_iter()
        .filter_map(|(place, type_name)| unwritable(&type_name).map(|problem| format!("{place}: `{type_name}` {problem}")))
        .collect();
    if places.is_empty() {
        Ok(())
    } else {
        Err(SdkRefusal { places })
    }
}

/// Whether any place in `contract` holds a tensor.
pub fn mentions_tensor(contract: &ApplicationContract) -> bool {
    typed_places(contract).iter().any(|(_, type_name)| names(type_name).any(|name| name == "Tensor"))
}

/// The names in a type's text: `List<Tensor<Int64, [n]>>` holds `List`,
/// `Tensor`, `Int64` and `n`.
fn names(type_name: &str) -> impl Iterator<Item = &str> {
    type_name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).filter(|name| !name.is_empty())
}

/// Why no SDK writes `type_name` yet, or `None` when every SDK does.
fn unwritable(type_name: &str) -> Option<&'static str> {
    let mut dotted = false;
    for name in names(type_name) {
        if name == "Tensor" {
            return Some("holds a tensor, which the Kotlin SDK has no type for yet");
        }
        dotted |= name.contains('.');
    }
    dotted.then_some("names a model's outputs record, which the Kotlin SDK cannot declare yet")
}

#[cfg(test)]
mod tests {
    use super::unwritable;

    #[test]
    fn tensors_and_dotted_names_are_unwritable_and_everything_else_is_not() {
        for name in ["Tensor<Float32, [batch, 8]>", "List<Tensor<Int64, [n]>>", "detector.Outputs", "Option<detector.Outputs>"] {
            assert!(unwritable(name).is_some(), "{name}");
        }
        for name in ["Int", "Map<String, Result<Int, Line>>", "Page<Order>", "Upload<Pdf>", "TensorStats", "Float"] {
            assert!(unwritable(name).is_none(), "{name}");
        }
    }
}
