//! `corvid approver simulate`: what an approver loaded from source decides
//! for one approval, on the same engine a host's library runs it on.

use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct SimulatedApproverDecision {
    pub accepted: bool,
    pub rationale: String,
}

pub fn simulate_approver_source(
    source_path: &Path,
    site_label: &str,
    args_json: &str,
    max_budget_usd_per_call: f64,
) -> Result<SimulatedApproverDecision, ApproverLoadError> {
    let compiled = compile_approver_source(source_path)?;
    validate_approver_safety(&compiled.policy, max_budget_usd_per_call)?;
    let args = parse_args_array(args_json).map_err(|message| ApproverLoadError {
        status: CorvidApproverLoadStatus::BadSignature,
        message,
    })?;
    let values: Vec<String> = args.iter().map(|value| value.to_string()).collect();
    let verdict = engine::approver_engine()?
        .decide(&compiled.ir, &ApprovalSiteInput::fallback(site_label), &values)
        .map_err(|message| ApproverLoadError {
            status: CorvidApproverLoadStatus::BadSignature,
            message,
        })?;
    Ok(SimulatedApproverDecision {
        accepted: verdict.accepted,
        rationale: verdict.rationale,
    })
}

fn parse_args_array(args_json: &str) -> Result<Vec<Value>, String> {
    let parsed: Value = serde_json::from_str(args_json)
        .map_err(|err| format!("args_json is not valid JSON: {err}"))?;
    match parsed {
        Value::Array(values) => Ok(values),
        _ => Err("args_json must be a JSON array".to_string()),
    }
}
