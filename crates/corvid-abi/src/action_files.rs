//! Actions whose input holds a file. No server takes a file in an action
//! yet, so a generated client offers no call that would send one.
//!
//! The checker warns about the same actions where they are written
//! (`W0705`). It reads the program and this reads the contract, which is
//! all a generator has; a test holds the two to the same actions.

use crate::app_contract::{ApplicationContract, ContractAction, ContractField};
use crate::sdk_gen::TypeName;

/// Whether an action can be called through a generated client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileInput {
    /// Its input holds no file.
    None,
    /// It can be called, without the file.
    Optional,
    /// Every call needs a file, so none can be made.
    Required,
}

pub(crate) fn file_input(action: &ContractAction, contract: &ApplicationContract) -> FileInput {
    let inputs: Vec<TypeName> = action.callable.inputs.iter().map(|input| TypeName::parse(&input.type_name)).collect();
    if inputs.iter().any(|ty| needs_a_file(ty, contract, &mut Vec::new())) {
        FileInput::Required
    } else if inputs.iter().any(|ty| holds_a_file(ty, contract)) {
        FileInput::Optional
    } else {
        FileInput::None
    }
}

/// A sentence for each action a client cannot send a file to, for the
/// command that writes one with methods.
pub fn actions_without_their_file(contract: &ApplicationContract) -> Vec<String> {
    let said = |action: &ContractAction| {
        let left = match file_input(action, contract) {
            FileInput::None => return None,
            FileInput::Optional => "the client can call it only without the file",
            FileInput::Required => "the client has no method for it",
        };
        Some(format!("`{}` {NO_SERVER_TAKES_IT}, so {left}. {INSTEAD}", action.callable.name))
    };
    contract.actions.iter().filter_map(said).collect()
}

/// Why an action that needs a file has no method, for the place in the
/// client its method would be.
pub(crate) fn no_method(action: &ContractAction) -> String {
    format!("`{}` has no method here: it {NO_SERVER_TAKES_IT}. {INSTEAD}", action.callable.name)
}

const NO_SERVER_TAKES_IT: &str = "takes a file, and no server takes a file in an action yet";
const INSTEAD: &str = "Take the file in a route, with `body Upload<Format>`; the route can call the action.";

/// Whether a value of type `ty` can hold a file.
pub(crate) fn holds_a_file(ty: &TypeName, contract: &ApplicationContract) -> bool {
    fn walk(ty: &TypeName, contract: &ApplicationContract, seen: &mut Vec<String>) -> bool {
        if ty.head == "Upload" || ty.args.iter().any(|arg| walk(arg, contract, seen)) {
            return true;
        }
        if seen.contains(&ty.head) {
            return false;
        }
        seen.push(ty.head.clone());
        let Some(declared) = contract.types.iter().find(|declared| declared.name == ty.head) else { return false };
        let mut fields = declared.fields.iter().chain(declared.variants.iter().flat_map(|case| &case.fields));
        fields.any(|field| field.upload.is_some() || walk(&TypeName::parse(&field.type_name), contract, seen))
    }
    walk(ty, contract, &mut Vec::new())
}

/// Whether every value of type `ty` holds a file. An `Option`, a list and
/// the like can be sent with none; `within` is the records `ty` is inside.
fn needs_a_file(ty: &TypeName, contract: &ApplicationContract, within: &mut Vec<String>) -> bool {
    if ty.head == "Upload" {
        return true;
    }
    let Some(declared) = contract.types.iter().find(|declared| declared.name == ty.head) else { return false };
    if within.contains(&ty.head) {
        return false;
    }
    within.push(ty.head.clone());
    let mut any = |fields: &[ContractField]| fields.iter().any(|field| needs_a_file(&TypeName::parse(&field.type_name), contract, within));
    let needs = any(&declared.fields) || (!declared.variants.is_empty() && declared.variants.iter().all(|case| any(&case.fields)));
    within.pop();
    needs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk_gen::tests::contract_for;

    const PROGRAM: &str = r#"public type Scan:
    note: String
    @upload(max_bytes: 32, mime: "text/csv")
    sheet: Upload<Csv>

public type Batch:
    scans: List<Scan>

public choice Source:
    Sheet(scan: Scan)
    Typed(text: String)

action direct(sheet: Upload<Csv>) -> Int requires anyone:
    return 1

action record(scan: Scan) -> Int requires anyone:
    return 1

action maybe(text: String, sheet: Option<Upload<Csv>>) -> Int requires anyone:
    return 1

action many(batch: Batch) -> Int requires anyone:
    return 1

action either(source: Source) -> Int requires anyone:
    return 1

action ping(text: String) -> Int requires anyone:
    return 1

traces: none
"#;

    #[test]
    fn an_action_needs_its_file_only_when_no_call_can_leave_it_out() {
        let contract = contract_for(PROGRAM);
        let is = |name: &str| file_input(contract.actions.iter().find(|action| action.callable.name == name).unwrap(), &contract);
        assert_eq!((is("direct"), is("record")), (FileInput::Required, FileInput::Required));
        assert_eq!((is("maybe"), is("many"), is("either")), (FileInput::Optional, FileInput::Optional, FileInput::Optional));
        assert_eq!(is("ping"), FileInput::None);
    }

    /// The checker's warning and the generated client name the same actions.
    #[test]
    fn the_actions_are_those_the_checker_warns_about() {
        let tokens = corvid_syntax::lex(PROGRAM).unwrap();
        let (file, _) = corvid_syntax::parse_file(&tokens);
        let checked = corvid_types::typecheck(&file, &corvid_resolve::resolve(&file));
        let named = |said: &str| said.split('`').nth(1).unwrap().to_string();
        let mut warned: Vec<String> = checked.warnings.iter().filter(|w| w.kind.code() == "W0705").map(|w| named(&w.kind.message())).collect();
        let mut said: Vec<String> = actions_without_their_file(&contract_for(PROGRAM)).iter().map(|said| named(said)).collect();
        warned.sort();
        said.sort();
        assert_eq!(warned, ["direct", "either", "many", "maybe", "record"]);
        assert_eq!(said, warned);
    }

    #[test]
    fn a_client_has_no_method_for_an_action_that_needs_a_file() {
        let contract = contract_for(PROGRAM);
        let api = crate::ts_client::emit_ts_client(&contract).unwrap().into_iter().find(|file| file.filename == "api.ts").unwrap().contents;
        let python = crate::sdk_gen::emit_sdk(&contract, crate::sdk_gen::SdkLanguage::Python).unwrap().remove(0).contents;
        for name in ["direct", "record"] {
            assert!(!api.contains(&format!("  {name}(")) && api.contains(&format!("// `{name}` has no method here: it takes a file")), "{api}");
            assert!(!python.contains(&format!("def {name}(")) && python.contains(&format!("# `{name}` has no method here: it takes a file")), "{python}");
        }
        for name in ["maybe", "many", "either", "ping"] {
            assert!(api.contains(&format!("  {name}(")), "{api}");
            assert!(python.contains(&format!("def {name}(")), "{python}");
        }
    }
}
