use super::*;
use crate::llm::LlmRequestRef;


/// One structured LLM call, as the interpreter makes it: the rendered
/// prompt and the reply's public-form schema as structured output, no
/// text instructions. Returns the reply value the adapter gave (B1b), or
/// the runtime's error, which says whether it was an outage.
pub(super) fn call_llm_structured(
    state: &BridgeState,
    prompt_name: &str,
    model: &str,
    rendered: &str,
    args: &[serde_json::Value],
    schema: Option<&serde_json::Value>,
    // The name of the type the reply is read as, beside its schema.
    reply_type: Option<&str>,
    batch: bool,
    // Whether the answer may come from, and be kept in, the
    // prompt-response cache (`cacheable: true`).
    cacheable: bool,
    // Where the provider is asked to cache the prompt's fixed text
    // (`with provider_cache`).
    cache_point: Option<crate::llm::CachePoint>,
    // The prompt's role messages, for a prompt declared with them.
    messages: &[crate::llm::LlmMessage],
    sampling: crate::llm::SamplingParams,
) -> Result<crate::llm::LlmResponse, crate::RuntimeError> {
    let runtime = state.corvid_runtime();
    let req = LlmRequestRef {
        cache_point,
        declared_in: None,
        tool_turn: None,
        prompt: prompt_name,
        model,
        rendered,
        args,
        output_schema: schema,
        output_type: reply_type,
        sampling,
        messages,
    };
    // Within the deadline of any `try ... timeout` around the call.
    let resp = super::outage::within_deadline(&state.tokio_handle(), async move {
        // `with batch` takes the provider's batch API, as on the
        // interpreter (batch requests BR-5a).
        if batch {
            runtime.call_llm_ref_batch_with_trace_rendered(req, Some(rendered)).await
        } else {
            runtime.call_llm_ref_cacheable_with_trace_rendered(req, Some(rendered), cacheable).await
        }
    });
    match resp {
        Ok(r) => Ok(r),
        Err(e) => {
            panic_if_replay_runtime_error(
                &format!("corvid prompt `{prompt_name}` (model `{model}`) replay failed"),
                &e,
            );
            Err(e)
        }
    }
}

