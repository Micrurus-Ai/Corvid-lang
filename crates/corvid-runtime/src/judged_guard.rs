//! The LLM judge behind `assert judged` and a prompt's `with judged`
//! guard: one scoring call and one failure message, used by the
//! interpreter and by the native prompt bridge, so a guarded prompt asks
//! the judge the same question and fails with the same words on either
//! tier.

use crate::llm::LlmRequest;
use crate::Runtime;

/// The name the judge's call is traced and replayed under.
pub const JUDGE_PROMPT_NAME: &str = "__corvid_eval_judge";

/// Score how well `rendered_value` satisfies `criteria`, from 0.0 to 1.0.
/// The judge's call goes through the ordinary model path, on the default
/// model: traced, charged and replayed like any other.
pub async fn judge_score(runtime: &Runtime, criteria: &str, rendered_value: &str) -> Result<f64, String> {
    let req = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: JUDGE_PROMPT_NAME.to_string(),
        model: String::new(),
        rendered: format!(
            "You are an evaluation judge. Score how well the VALUE satisfies the CRITERIA on a scale from 0.0 (not at all) to 1.0 (perfectly).\n\nCRITERIA: {criteria}\n\nVALUE:\n{rendered_value}\n\nRespond with the score."
        ),
        args: vec![serde_json::json!(criteria), serde_json::json!(rendered_value)],
        output_schema: Some(serde_json::json!({
            "type": "object",
            "properties": {"score": {"type": "number"}},
            "required": ["score"],
        })),
        sampling: Default::default(),
        messages: Vec::new(),
    };
    let resp = runtime.call_llm(req).await.map_err(|e| format!("judge call failed: {e}"))?;
    resp.value["score"]
        .as_f64()
        .or_else(|| resp.value.as_f64())
        .ok_or_else(|| format!("judge returned no numeric score: {}", resp.value))
}

/// Why an answer the judge scored below a prompt's floor is unusable: the
/// feedback a `with repair N` retry carries, and the failure when no
/// attempt passes.
pub fn judged_guard_failure(prompt: &str, score: f64, min: f64, criteria: &str) -> String {
    format!("prompt `{prompt}`: judged guard failed — score {score:.2} is below min {min} for criteria {criteria:?}")
}

/// Why a judge's guard that could not be asked stops the call. It is never
/// read as a pass.
pub fn judged_guard_could_not_run(prompt: &str, reason: &str) -> String {
    format!("judged guard on `{prompt}` could not run: {reason}")
}
