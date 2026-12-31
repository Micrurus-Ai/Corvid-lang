//! A prompt's images count at each model's ceiling: in the model a route
//! picks, in what a call with no reported count is charged, and in the
//! check that a provider never counted more than the ceilings allow.

use super::*;
use crate::llm::mock::MockAdapter;
use crate::llm::{LlmMessage, LlmRequest, PromptImage, TokenUsage};
use crate::models::PromptSize;
use crate::tracing::Tracer;
use serde_json::json;
use std::sync::Arc;

/// A language model declared with `provider: openai`, its id, a capability
/// and a price per million tokens in and out.
fn openai_model(name: &str, model_id: &str, input: &str, output: &str) -> crate::model_declarations::ModelDeclaration {
    crate::model_declarations::ModelDeclaration {
        name: name.into(),
        provider: Some("openai".into()),
        model_id: Some(model_id.into()),
        embeds: None,
        transcribes: false,
        speaks: None,
        voice: None,
        draws: None,
        size: None,
        quality: None,
        routing: crate::model_declarations::DeclaredRouting { capability: Some("vision".into()), ..Default::default() },
        context_window: None,
        price: Some(crate::model_declarations::DeclaredPrice {
            input_per_million: corvid_decimal::Decimal::parse(input).unwrap(),
            output_per_million: corvid_decimal::Decimal::parse(output).unwrap(),
            cache_read_per_million: None,
            cache_write_per_million: None,
            batch_per_million: None,
        }),
    }
}

/// `gpt-4o-mini` is the cheaper model for text, but it counts one image at
/// up to 48,169 tokens, where `gpt-4o` counts it at 1,445. So for a prompt
/// that sends a picture the cheaper model is `gpt-4o`, and the estimate
/// recorded for the choice counts the image.
#[test]
fn a_route_picks_the_cheapest_model_for_the_picture_too() {
    let runtime = Runtime::builder().build();
    runtime.register_model_declaration(&openai_model("small", "gpt-4o-mini", "0.15", "0.60"));
    runtime.register_model_declaration(&openai_model("large", "gpt-4o", "2.50", "10"));

    let text_only = runtime.select_cheapest_model_for_capability("vision", 20, 50).unwrap();
    assert_eq!(text_only.model, "small", "for text alone the smaller model is cheaper");

    let with_picture = runtime.select_cheapest_model_for_capability("vision", PromptSize::new(20, 1), 50).unwrap();
    assert_eq!(with_picture.model, "large", "for a picture the smaller model counts far more tokens");
    // 20 + 1,445 tokens in at $2.50 a million, 50 out at $10 a million.
    let expected = (20.0 + 1_445.0) * 2.50 / 1e6 + 50.0 * 10.0 / 1e6;
    assert!((with_picture.cost_estimate - expected).abs() < 1e-12, "{} != {expected}", with_picture.cost_estimate);
}

/// A model named as its provider knows it, with no declaration, counts an
/// image at that name's ceiling; a name with no published ceiling has none.
#[test]
fn a_model_named_by_its_provider_s_id_has_that_ceiling() {
    let runtime = Runtime::builder().build();
    runtime.register_model_declaration(&openai_model("small", "gpt-4o-mini", "0.15", "0.60"));
    assert_eq!(runtime.image_token_ceiling("small"), Some(48_169));
    assert_eq!(runtime.image_token_ceiling("gpt-4o"), Some(1_445));
    assert_eq!(runtime.image_token_ceiling("claude-opus-5-5"), Some(4_784));
    assert_eq!(runtime.image_token_ceiling("llava"), None);
}

/// A one-pixel PNG, the smallest image a provider accepts.
fn picture() -> PromptImage {
    PromptImage {
        media_type: "image/png".into(),
        data_base64: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==".into(),
    }
}

fn request_with_picture(text: &str) -> LlmRequest {
    LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "describe".into(),
        model: "gpt-4o".into(),
        rendered: text.into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: vec![LlmMessage { role: "user".into(), content: text.into(), images: vec![picture()] }],
    }
}

fn usage(prompt_tokens: u32) -> TokenUsage {
    TokenUsage { prompt_tokens, completion_tokens: 5, total_tokens: 0, cache_read_tokens: 0, cache_write_tokens: 0 }
}

/// A provider that counts more for a request than its text's bytes and its
/// image's ceiling allow has raised what it counts for an image: the trace
/// records it, naming the model and both counts, and the call is charged
/// the provider's own count.
#[tokio::test]
async fn a_provider_counting_past_the_image_ceiling_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("ceiling.jsonl");
    let runtime = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "ceiling-run"))
        .llm(Arc::new(MockAdapter::new("gpt-4o").reply_with_usage("describe", json!("a cat"), usage(9_000))))
        .build();
    runtime.call_llm(request_with_picture("Say what is in [image].")).await.unwrap();
    assert_eq!(runtime.llm_usage_records()[0].prompt_tokens, 9_000, "charged the provider's own count");
    drop(runtime);

    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    let passed = events
        .iter()
        .find_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } if name == IMAGE_CEILING_PASSED_EVENT => Some(payload.clone()),
            _ => None,
        })
        .expect("the trace records the count past the ceiling");
    assert_eq!(passed["model"], "gpt-4o");
    assert_eq!(passed["ceiling"], 1_445);
    assert_eq!(passed["reported"], 9_000);
    // The text's 23 bytes and one image at its ceiling.
    assert_eq!(passed["most"], 23 + 1_445);
}

/// A count within the ceiling records nothing.
#[tokio::test]
async fn a_count_within_the_ceiling_records_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("within.jsonl");
    let runtime = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "within-run"))
        .llm(Arc::new(MockAdapter::new("gpt-4o").reply_with_usage("describe", json!("a cat"), usage(300))))
        .build();
    runtime.call_llm(request_with_picture("Say what is in [image].")).await.unwrap();
    drop(runtime);
    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    assert!(!events.iter().any(|event| matches!(event, TraceEvent::HostEvent { name, .. } if name == IMAGE_CEILING_PASSED_EVENT)));
}

/// A provider that reports no prompt tokens is charged the most the request
/// could be: its text's bytes and its image at the ceiling, never the text
/// alone.
#[tokio::test]
async fn an_unreported_count_charges_the_picture_at_its_ceiling() {
    let runtime = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("gpt-4o").reply_with_usage("describe", json!("a cat"), usage(0))))
        .build();
    runtime.call_llm(request_with_picture("Say what is in [image].")).await.unwrap();
    assert_eq!(runtime.llm_usage_records()[0].prompt_tokens, 23 + 1_445);
}

/// A model of a known provider whose family is not in the table is charged
/// an image at the provider's largest ceiling, as it was estimated before
/// the call. It was charged the text alone, and the picture as nothing.
#[test]
fn an_unreported_count_on_an_unlisted_family_charges_the_largest_ceiling() {
    let runtime = Runtime::builder().build();
    runtime.register_model_declaration(&openai_model("newest", "gpt-99-unlisted", "0.15", "0.60"));
    assert_eq!(runtime.image_token_ceiling("newest"), None, "its family publishes no ceiling here");
    let request = request_with_picture("Say what is in [image].");
    let largest = corvid_ast::largest_image_token_ceiling("openai").unwrap();
    assert_eq!(runtime.unreported_prompt_bound(&request.as_ref(), "newest"), 23 + largest);
    assert_eq!(runtime.unreported_prompt_bound(&request.as_ref(), "llava"), 23, "a provider that publishes none has nothing to count by");
}

/// What a function-calling prompt and a structured reply add to a request
/// is text the provider counts, so it does not look like an image counted
/// past its ceiling.
#[test]
fn the_functions_and_the_schema_a_request_sends_are_counted_as_text() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("functions.jsonl");
    let runtime = Runtime::builder().tracer(Tracer::open_path(&trace_path, "functions-run")).build();
    let turn = crate::llm::ToolTurn { definitions: vec![json!("d".repeat(2_000))], history: vec![json!("h".repeat(2_000))], final_answer_only: false };
    let schema = json!("s".repeat(2_000));
    let request = request_with_picture("Say what is in [image].");
    let sent = crate::llm::LlmRequestRef { tool_turn: Some(&turn), output_schema: Some(&schema), ..request.as_ref() };
    runtime.check_image_ceiling(&sent, "gpt-4o", usage(6_500));
    runtime.check_image_ceiling(&request.as_ref(), "gpt-4o", usage(1_400));
    let passed = || {
        let text = std::fs::read_to_string(&trace_path).unwrap_or_default();
        text.matches(IMAGE_CEILING_PASSED_EVENT).count()
    };
    assert_eq!(passed(), 0, "both are within what they sent");
    runtime.check_image_ceiling(&sent, "gpt-4o", usage(9_000));
    drop(runtime);
    assert_eq!(passed(), 1, "a count past all of it is still recorded");
}
