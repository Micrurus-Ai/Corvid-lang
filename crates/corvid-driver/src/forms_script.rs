//! The forms script a program's pages load, written once from its
//! application contract, for `corvid serve` and for a server
//! `corvid build --target=server` makes. Both send these bytes at
//! [`corvid_runtime::page_forms::FORMS_SCRIPT_PATH`], so a page sends its
//! forms the same way on both.

use corvid_abi::app_contract::ApplicationContract;

/// The script for `contract`: the actions a form may send and read back
/// (every action that does not answer a stream), each action's progress
/// capability, then the script's body.
pub fn forms_script_for(contract: &ApplicationContract) -> String {
    let live: Vec<&String> = contract
        .actions
        .iter()
        .filter(|action| !action.callable.capabilities.streaming)
        .map(|action| &action.callable.name)
        .collect();
    let progress: Vec<_> = contract
        .actions
        .iter()
        .filter_map(|action| action.progress.as_ref().map(|capability| (&action.callable.name, capability)))
        .collect();
    corvid_runtime::page_forms::forms_script(
        &serde_json::to_string(&live).expect("action names are JSON"),
        &serde_json::to_string(&progress).expect("progress capabilities are JSON"),
    )
}
