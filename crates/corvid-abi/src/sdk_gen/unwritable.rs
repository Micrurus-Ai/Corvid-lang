//! Where a contract's types are, for the SDK generators: which places hold
//! a tensor, so an SDK writes its tensor type only when one is used, and
//! the refusal an SDK returns, naming each place, for a type it cannot
//! write. Every SDK now writes every public type (the Kotlin SDK gained
//! tensors and model outputs records once CI compiled Kotlin), so no
//! generator refuses today.

use crate::app_contract::{ApplicationContract, ContractCallable, ContractField, ContractParam};

/// Why a contract cannot be written as an SDK: each place that holds a
/// type no generator writes yet, with that type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdkRefusal {
    pub places: Vec<String>,
}

impl std::fmt::Display for SdkRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "this contract holds types the SDK cannot write yet, so it was not generated:")?;
        for place in &self.places {
            writeln!(f, "  - {place}")?;
        }
        Ok(())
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

/// Whether any place in `contract` holds a tensor.
pub fn mentions_tensor(contract: &ApplicationContract) -> bool {
    typed_places(contract).iter().any(|(_, type_name)| names(type_name).any(|name| name == "Tensor"))
}

/// Every distinct tensor shape in `contract`, as its canonical text
/// (`[batch, 8]`), in a fixed order, so an SDK that declares a type per
/// shape writes each once.
pub(crate) fn tensor_shapes(contract: &ApplicationContract) -> std::collections::BTreeSet<String> {
    fn walk(ty: &super::type_name::TypeName, shapes: &mut std::collections::BTreeSet<String>) {
        if ty.head == "Tensor" && ty.args.len() == 2 {
            shapes.insert(ty.arg(1).shape_text());
        }
        for argument in &ty.args {
            walk(argument, shapes);
        }
    }
    let mut shapes = std::collections::BTreeSet::new();
    for (_, type_name) in typed_places(contract) {
        walk(&super::type_name::TypeName::parse(&type_name), &mut shapes);
    }
    shapes
}

/// The names in a type's text: `List<Tensor<Int64, [n]>>` holds `List`,
/// `Tensor`, `Int64` and `n`.
fn names(type_name: &str) -> impl Iterator<Item = &str> {
    type_name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).filter(|name| !name.is_empty())
}
