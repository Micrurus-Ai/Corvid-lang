//! Types an SDK generator cannot write yet, refused by name before any
//! code is generated, so no generated client fails to compile.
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
        writeln!(f, "this contract holds types no generated SDK can write yet, so no SDK was generated:")?;
        for place in &self.places {
            writeln!(f, "  - {place}")?;
        }
        write!(
            f,
            "tensors and a model's outputs record reach the SDKs in a later step; return the values a client needs, such as `tensor.to_list()`, instead"
        )
    }
}

impl std::error::Error for SdkRefusal {}

/// Refuse `contract` if any place in it holds a type no SDK writes yet.
pub fn refuse_unwritable(contract: &ApplicationContract) -> Result<(), SdkRefusal> {
    let mut places = Vec::new();
    let mut check = |place: String, type_name: &str| {
        if let Some(problem) = unwritable(type_name) {
            places.push(format!("{place}: `{type_name}` {problem}"));
        }
    };
    let fields = |check: &mut dyn FnMut(String, &str), owner: &str, fields: &[ContractField]| {
        for field in fields {
            check(format!("field `{}` of `{owner}`", field.name), &field.type_name);
        }
    };
    let params = |check: &mut dyn FnMut(String, &str), owner: &str, params: &[ContractParam]| {
        for param in params {
            check(format!("input `{}` of {owner}", param.name), &param.type_name);
        }
    };
    let callable = |check: &mut dyn FnMut(String, &str), kind: &str, callable: &ContractCallable| {
        let owner = format!("{kind} `{}`", callable.name);
        params(check, &owner, &callable.inputs);
        check(format!("the result of {owner}"), &callable.output_type);
        if let Some(page) = &callable.capabilities.pagination {
            check(format!("the items of {owner}"), &page.item_type);
        }
    };
    for ty in &contract.types {
        check(format!("the type `{}`", ty.name), &ty.name);
        fields(&mut check, &ty.name, &ty.fields);
        for variant in &ty.variants {
            fields(&mut check, &format!("{}.{}", ty.name, variant.name), &variant.fields);
        }
    }
    for route in &contract.routes {
        let owner = format!("route `{} {}`", route.method, route.path);
        params(&mut check, &owner, &route.path_params);
        for (part, ty) in [("query", &route.query_type), ("body", &route.body_type)] {
            if let Some(ty) = ty {
                check(format!("the {part} of {owner}"), ty);
            }
        }
        check(format!("the response of {owner}"), &route.response_type);
        if let Some(page) = &route.pagination {
            check(format!("the items of {owner}"), &page.item_type);
        }
    }
    for live in &contract.live {
        let owner = format!("live `{}`", live.name);
        params(&mut check, &owner, &live.path_params);
        check(format!("the rows of {owner}"), &live.row_type);
    }
    for action in &contract.actions {
        callable(&mut check, "action", &action.callable);
        if let Some(input) = &action.input_type {
            check(format!("the input of action `{}`", action.callable.name), input);
        }
    }
    for agent in &contract.agents {
        callable(&mut check, "agent", agent);
    }
    for prompt in &contract.prompts {
        callable(&mut check, "prompt", prompt);
    }
    if places.is_empty() {
        Ok(())
    } else {
        Err(SdkRefusal { places })
    }
}

/// Why no SDK writes `type_name` yet, or `None` when every SDK does.
fn unwritable(type_name: &str) -> Option<&'static str> {
    let names = type_name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.')).filter(|name| !name.is_empty());
    let mut dotted = false;
    for name in names {
        if name == "Tensor" {
            return Some("holds a tensor, which no SDK has a type for yet");
        }
        dotted |= name.contains('.');
    }
    dotted.then_some("names a model's outputs record, whose dotted name no SDK can declare yet")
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
