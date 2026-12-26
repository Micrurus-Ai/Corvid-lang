//! A built server's `/.well-known/corvid`, asked of its route runner once
//! when the server starts, with [`CONTRACT_CHECK_ENV`] set. The server
//! writes the contract the build emitted and the plan that priced it
//! (`corvid_abi::contract_cost::ContractPlan`) to the runner's input. The
//! runner prices it with this runtime's prices and default model
//! (`Runtime::price_contract`), as `corvid serve` prices the contract it
//! serves, and writes the contract to its output. When it cannot, it says
//! why and exits 1, and the server does not start: it never serves a
//! contract priced at prices it would not charge.

use corvid_abi::app_contract::ApplicationContract;
use corvid_abi::contract_cost::{reprice, ContractPlan};
use std::io::Read;

/// The server sets it to `1` to ask for the contract it serves.
pub const CONTRACT_CHECK_ENV: &str = "CORVID_CONTRACT_CHECK";

/// What the server writes to the runner's input.
#[derive(serde::Deserialize)]
struct Asked {
    contract: ApplicationContract,
    plan: ContractPlan,
}

/// When the server asked for its contract, answer and end the run.
pub(super) fn answer_when_asked() {
    if std::env::var(CONTRACT_CHECK_ENV).as_deref() != Ok("1") {
        return;
    }
    super::state::not_a_run();
    match priced() {
        Ok(contract) => {
            println!("{contract}");
            super::process_end::end_process(0)
        }
        Err(why) => {
            eprintln!("the Application Contract cannot be priced: {why}");
            super::process_end::end_process(1)
        }
    }
}

fn priced() -> Result<String, String> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).map_err(|error| error.to_string())?;
    let Asked { mut contract, plan } = serde_json::from_str(&input).map_err(|error| error.to_string())?;
    let mut pricing = plan.pricing;
    super::state::bridge().with_corvid_runtime(|runtime| runtime.price_contract(&mut pricing));
    reprice(&mut contract, &plan.costs, &pricing);
    contract.generated_at = corvid_abi::app_contract::served_generated_at();
    serde_json::to_string(&contract).map_err(|error| error.to_string())
}
