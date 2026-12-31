use super::*;
use crate::llm::mock::MockAdapter;
use crate::llm::LlmRequest;
use serde_json::json;
use std::sync::Arc;
#[tokio::test]
async fn call_llm_uses_default_model_when_request_blank() {
    let r = super::tests::rt();
    let resp = r
        .call_llm(LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "greet".into(),
            model: String::new(),
            rendered: "say hi".into(),
            args: vec![],
            output_schema: None,
        sampling: Default::default(),
            messages: Vec::new(),
        })
        .await
        .unwrap();
    assert_eq!(resp.value, json!("hi"));
}

#[tokio::test]
async fn call_llm_fails_over_to_its_declared_fallback_and_traces_provider_events() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("failover.jsonl");
    let r = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "failover-run"))
        .llm(Arc::new(MockAdapter::new("primary")))
        .llm(Arc::new(
            MockAdapter::new("fallback").reply("greet", json!("from fallback")),
        ))
        .default_model("primary")
        .model(
            RegisteredModel::new("primary")
                .fall_back_to(["fallback"])
                .provider("openai")
                .capability("standard")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .structured_output(true)
                .cost_per_token_in(0.000002),
        )
        .model(
            RegisteredModel::new("fallback")
                .provider("anthropic")
                .capability("expert")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .structured_output(true)
                .cost_per_token_in(0.000001),
        )
        .build();

    let resp = r
        .call_llm(LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "greet".into(),
            model: String::new(),
            rendered: "say hi".into(),
            args: vec![],
            output_schema: None,
        sampling: Default::default(),
            messages: Vec::new(),
        })
        .await
        .unwrap();
    assert_eq!(resp.value, json!("from fallback"));

    let health = r.provider_health();
    let primary = health
        .iter()
        .find(|entry| entry.adapter == "primary")
        .expect("primary health");
    assert_eq!(primary.consecutive_failures, 1);
    assert!(primary.degraded);

    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::HostEvent { name, payload, .. }
            if name == "llm.provider_degraded" && payload["model"] == "primary"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::HostEvent { name, payload, .. }
            if name == "llm.provider_failover"
                && payload["from_model"] == "primary"
                && payload["to_model"] == "fallback"
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::LlmResult { model, result, .. }
            if model.as_deref() == Some("fallback") && result == &json!("from fallback")
    )));
}

#[tokio::test]
async fn call_llm_records_normalized_usage_by_provider() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("usage.jsonl");
    let r = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "usage-run"))
        .llm(Arc::new(MockAdapter::new("gpt").reply_with_usage(
            "greet",
            json!("hi"),
            crate::llm::TokenUsage {
                prompt_tokens: 10,
                completion_tokens: 4,
                total_tokens: 0,
                cache_read_tokens: 6,
                cache_write_tokens: 2,
            },
        )))
        .default_model("gpt")
        .model(
            RegisteredModel::new("gpt")
                .provider("openai")
                .privacy_tier("hosted")
                .cost_per_token_in(0.01)
                .cost_per_token_out(0.02),
        )
        .build();

    let resp = r
        .call_llm(LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "greet".into(),
            model: String::new(),
            rendered: "say hi".into(),
            args: vec![],
            output_schema: None,
        sampling: Default::default(),
            messages: Vec::new(),
        })
        .await
        .unwrap();
    assert_eq!(resp.value, json!("hi"));

    let records = r.llm_usage_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].provider.as_deref(), Some("openai"));
    assert_eq!(records[0].adapter.as_deref(), Some("gpt"));
    assert_eq!(records[0].total_tokens, 14);
    assert_eq!((records[0].cache_read_tokens, records[0].cache_write_tokens), (6, 2));
    assert_eq!(records[0].cost_usd, corvid_decimal::Decimal::parse("0.18").unwrap(), "exactly");

    let totals = r.llm_usage_totals_by_provider();
    assert_eq!(totals["openai"].calls, 1);
    assert_eq!(totals["openai"].total_tokens, 14);
    assert_eq!(totals["openai"].cost_usd, corvid_decimal::Decimal::parse("0.18").unwrap());

    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::HostEvent { name, payload, .. }
            if name == "llm.usage"
                && payload["provider"] == "openai"
                && payload["total_tokens"] == 14
                && payload["cache_read_tokens"] == 6
                && payload["cache_write_tokens"] == 2
                && payload["currency"] == "USD"
    )));

    // Lineage from real runs (L1c): the run's derived lineage carries the
    // same usage the ledger holds, on the prompt's span.
    let lineage = crate::lineage_from_trace(&events);
    let prompt = lineage
        .iter()
        .find(|span| span.kind == crate::LineageKind::Prompt)
        .expect("the model call is a prompt span");
    assert_eq!(prompt.name, "greet");
    assert_eq!((prompt.tokens_in, prompt.tokens_out), (10, 4));
    assert_eq!(prompt.cost_usd, records[0].cost_usd, "lineage cost matches the ledger, exactly");
    assert_eq!(prompt.model_id, "gpt");
}

/// Lineage from real runs (L1d): a streamed call records its usage when
/// the stream ends, through the same path as a whole call, so the ledger,
/// the trace and derived lineage count it. Before, a streamed call's
/// tokens and cost were dropped.
#[tokio::test]
async fn a_streamed_call_records_its_usage_when_the_stream_ends() {
    use futures::StreamExt;
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("stream-usage.jsonl");
    let r = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "stream-usage-run"))
        .llm(Arc::new(MockAdapter::new("gpt").reply_with_usage(
            "draft",
            json!("streamed text"),
            crate::llm::TokenUsage { prompt_tokens: 12, completion_tokens: 30, total_tokens: 0, cache_read_tokens: 0, cache_write_tokens: 0 },
        )))
        .default_model("gpt")
        .model(RegisteredModel::new("gpt").provider("openai").cost_per_token_in(0.01).cost_per_token_out(0.02))
        .build();

    let mut stream = r
        .call_llm_stream(LlmRequest {
            output_type: None,
            cache_point: None,
            declared_in: None,
            prompt: "draft".into(),
            model: String::new(),
            rendered: "write".into(),
            args: vec![],
            output_schema: None,
            sampling: Default::default(),
            messages: Vec::new(),
        })
        .await
        .expect("the stream starts");
    let mut text = String::new();
    while let Some(chunk) = stream.next().await {
        text.push_str(&chunk.expect("a chunk").delta);
    }
    assert_eq!(text, "streamed text");

    let records = r.llm_usage_records();
    assert_eq!(records.len(), 1, "a streamed call is in the usage ledger");
    assert_eq!((records[0].prompt_tokens, records[0].completion_tokens, records[0].total_tokens), (12, 30, 42));
    assert_eq!(records[0].cost_usd, corvid_decimal::Decimal::parse("0.72").unwrap(), "priced like a whole call, exactly");
    assert_eq!(records[0].adapter.as_deref(), Some("gpt"));

    drop(r);
    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    let usage_at = events
        .iter()
        .position(|e| matches!(e, TraceEvent::HostEvent { name, .. } if name == "llm.usage"))
        .expect("the trace records the streamed call's usage");
    let result_at = events.iter().position(|e| matches!(e, TraceEvent::LlmResult { .. })).expect("result");
    assert!(usage_at < result_at, "usage comes just before the result, as for a whole call");
    let lineage = crate::lineage_from_trace(&events);
    let prompt = lineage.iter().find(|s| s.kind == crate::LineageKind::Prompt).expect("prompt span");
    assert_eq!((prompt.tokens_in, prompt.tokens_out), (12, 30));
    assert_eq!(prompt.cost_usd, corvid_decimal::Decimal::parse("0.72").unwrap());
}

#[tokio::test]
async fn observation_summary_aggregates_usage_and_provider_health() {
    let dir = tempfile::tempdir().unwrap();
    let trace_path = dir.path().join("observe.jsonl");
    let r = Runtime::builder()
        .tracer(Tracer::open_path(&trace_path, "observe-run"))
        .llm(Arc::new(MockAdapter::new("gpt").reply_with_usage(
            "summarize",
            json!("ok"),
            crate::llm::TokenUsage {
                prompt_tokens: 8,
                completion_tokens: 4,
                total_tokens: 12,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
        )))
        .model(
            RegisteredModel::new("gpt")
                .provider("openai")
                .privacy_tier("hosted")
                .cost_per_token_in(0.001)
                .cost_per_token_out(0.002),
        )
        .build();

    r.call_llm(LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "summarize".into(),
        model: "gpt".into(),
        rendered: "Summarize.".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
            messages: Vec::new(),
    })
    .await
    .unwrap();

    let summary = r.emit_observation_summary();
    assert_eq!(summary.llm_calls, 1);
    assert_eq!(summary.local_llm_calls, 0);
    assert_eq!(summary.total_tokens, 12);
    assert_eq!(summary.cost_usd, corvid_decimal::Decimal::parse("0.016").unwrap());
    assert_eq!(summary.provider_count, 1);
    assert_eq!(summary.degraded_provider_count, 0);

    let events = corvid_trace_schema::read_events_from_path(&trace_path).unwrap();
    let event = events
        .iter()
        .find_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } if name == "std.observe.summary" => {
                Some(payload)
            }
            _ => None,
        })
        .expect("std.observe summary event");
    assert_eq!(event["llm_calls"], json!(1));
    assert_eq!(event["total_tokens"], json!(12));
    assert_eq!(event["provider_count"], json!(1));
    assert_eq!(event["degraded_provider_count"], json!(0));
}

/// A provider that streams its answer in two chunks and counts how many
/// times it is asked.
struct TwoChunkStream {
    asked: Arc<std::sync::atomic::AtomicUsize>,
    /// The second chunk is a failure instead of the rest of the answer.
    breaks: bool,
}

impl crate::llm::LlmAdapter for TwoChunkStream {
    fn name(&self) -> &str {
        "two-chunk"
    }
    /// Serves as OpenAI's adapter would, so its calls are billed.
    fn serving_adapter_name(&self) -> &str {
        "openai"
    }
    fn handles(&self, model: &str) -> bool {
        model == "gpt"
    }
    fn call<'a>(&'a self, _req: &'a crate::llm::LlmRequestRef<'a>) -> futures::future::BoxFuture<'a, Result<crate::llm::LlmResponse, RuntimeError>> {
        Box::pin(async { Err(RuntimeError::Other("this provider only streams".into())) })
    }
    fn stream<'a>(&'a self, _req: &'a crate::llm::LlmRequestRef<'a>) -> futures::future::BoxFuture<'a, Result<crate::llm::LlmChunkStream, RuntimeError>> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let usage = crate::llm::TokenUsage { prompt_tokens: 5, completion_tokens: 3, total_tokens: 8, cache_read_tokens: 0, cache_write_tokens: 0 };
        let chunks = vec![
            Ok(crate::llm::LlmStreamChunk { delta: "Dear ".into(), done: false, usage: None, confidence: None }),
            if self.breaks {
                Err(RuntimeError::Other("the connection dropped".into()))
            } else {
                Ok(crate::llm::LlmStreamChunk { delta: "Ana".into(), done: true, usage: Some(usage), confidence: None })
            },
        ];
        Box::pin(async move { Ok(Box::pin(futures::stream::iter(chunks)) as crate::llm::LlmChunkStream) })
    }
}

/// Batch requests BR-1, widened to streams: in a durable job a streamed
/// answer is journaled when its stream ends, and a job that runs again is
/// served the same chunks without asking the provider again. A stream
/// that fails part-way records nothing.
#[tokio::test]
async fn a_streamed_answer_in_a_durable_job_is_journaled_and_served_in_its_chunks() {
    use futures::StreamExt;
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let queue = Arc::new(crate::queue::DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("draft", json!([]), 0, 0.0, None, None).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let traced = dir.path().join("served.jsonl");
    let attempt_traced = |breaks: bool, trace: Option<&std::path::Path>| {
        let builder = Runtime::builder()
            .llm(Arc::new(TwoChunkStream { asked: asked.clone(), breaks }))
            .default_model("gpt")
            .model(RegisteredModel::new("gpt").provider("openai").cost_per_token_in(0.01).cost_per_token_out(0.02));
        let builder = match trace {
            Some(path) => builder.tracer(Tracer::open_path(path, "served-run")),
            None => builder,
        };
        builder.build().with_durable_job(queue.clone(), job.id.clone())
    };
    let attempt_with = |breaks: bool| attempt_traced(breaks, None);
    let request = || LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "draft".into(),
        model: String::new(),
        rendered: "write to Ana".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: Vec::new(),
    };
    async fn chunks(runtime: &Runtime, req: LlmRequest) -> Vec<(String, bool)> {
        let mut stream = runtime.call_llm_stream(req).await.expect("the stream starts");
        let mut seen = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.expect("a chunk");
            seen.push((chunk.delta, chunk.done));
        }
        seen
    }

    let attempt = || attempt_with(false);

    // A stream that fails part-way records nothing: the next attempt asks again.
    let broken = attempt_with(true);
    let mut stream = broken.call_llm_stream(request()).await.expect("the stream starts");
    assert!(stream.next().await.unwrap().is_ok());
    assert!(stream.next().await.unwrap().is_err());
    drop(stream);
    asked.store(0, std::sync::atomic::Ordering::SeqCst);

    let first = attempt();
    let live = chunks(&first, request()).await;
    assert_eq!(live, vec![("Dear ".to_string(), false), ("Ana".to_string(), true)]);
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);

    // The job runs again: the answer is served, in the chunks it arrived in.
    let second = attempt_traced(false, Some(&traced));
    assert_eq!(chunks(&second, request()).await, live, "the same chunks");
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1, "the provider is not asked again");
    // A served call reached no provider and cost nothing this run: it is
    // not in the usage ledger, and its trace event costs $0, marked
    // journaled, with what it first cost beside it.
    assert!(second.llm_usage_records().is_empty(), "a served call is not provider usage");
    let events = corvid_trace_schema::read_events_from_path(&traced).unwrap();
    let served = events
        .iter()
        .find_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } if name == "llm.usage" => Some(payload.clone()),
            _ => None,
        })
        .expect("the served call's usage event");
    assert_eq!((served["journaled"].clone(), served["cost_usd"].clone()), (json!(true), json!(0.0)), "{served}");
    assert!((served["journal_cost_usd"].as_f64().unwrap() - 0.11).abs() < 1e-12, "5 x $0.01 + 3 x $0.02 first paid: {served}");

    // A second, identical call in the same run is its own occurrence.
    chunks(&second, request()).await;
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2);
}

/// A stream its reader leaves before the end is recorded when it is
/// dropped: what was received, with its chunk boundaries, as the call's
/// result, so the run replays; and a ledger entry with no tokens, which
/// for a billed provider is a call whose cost is unknown. The trace once
/// held a call with no result, and the ledger nothing.
#[tokio::test]
async fn a_stream_left_before_its_end_is_recorded_when_dropped() {
    use futures::StreamExt;
    let dir = tempfile::tempdir().unwrap();
    let traced = dir.path().join("left.jsonl");
    let runtime = Runtime::builder()
        .llm(Arc::new(TwoChunkStream { asked: Arc::new(std::sync::atomic::AtomicUsize::new(0)), breaks: false }))
        .default_model("gpt")
        .model(RegisteredModel::new("gpt").provider("openai").cost_per_token_in(0.01).cost_per_token_out(0.02))
        .tracer(Tracer::open_path(&traced, "left-run"))
        .build();
    let request = LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "draft".into(),
        model: String::new(),
        rendered: "write to Ana".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: Vec::new(),
    };
    let mut stream = runtime.call_llm_stream(request).await.expect("the stream starts");
    let first = stream.next().await.expect("a chunk").expect("a chunk");
    assert_eq!((first.delta.as_str(), first.done), ("Dear ", false));
    drop(stream);

    let results: Vec<(serde_json::Value, Option<Vec<u64>>)> = corvid_trace_schema::read_events_from_path(&traced)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::LlmResult { result, chunk_boundaries, .. } => Some((result, chunk_boundaries)),
            _ => None,
        })
        .collect();
    assert_eq!(results, vec![(json!("Dear "), Some(vec![5]))], "what was received is the call's result");
    let records = runtime.llm_usage_records();
    assert_eq!(records.len(), 1, "the call is in the ledger");
    // Its tokens were never reported, so they are bounded by bytes: the
    // prompt's 12 and the 5 received (stream budgets SB-1). The cost is an
    // upper bound, recorded and marked as one, never $0.
    let record = &records[0];
    assert_eq!((record.prompt.as_str(), record.prompt_tokens, record.completion_tokens), ("draft", 12, 5));
    assert!(record.cost_bounded && !record.cost_known, "{record:?}");
    assert_eq!(record.cost_usd, corvid_decimal::Decimal::parse("0.22").unwrap(), "12 x $0.01 + 5 x $0.02");
    let usage_events: Vec<serde_json::Value> = corvid_trace_schema::read_events_from_path(&traced)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::HostEvent { name, payload, .. } if name == "llm.usage" => Some(payload),
            _ => None,
        })
        .collect();
    assert_eq!(usage_events.len(), 1);
    assert_eq!((usage_events[0]["cost_bounded"].clone(), usage_events[0]["cost_known"].clone()), (json!(true), json!(false)));
}

/// A stream whose provider reports its tokens is recorded as reported, and
/// never marked bounded.
#[test]
fn bounded_usage_keeps_reported_tokens_and_bounds_the_rest() {
    let reported = crate::llm::TokenUsage { prompt_tokens: 3, completion_tokens: 4, total_tokens: 7, ..Default::default() };
    let (usage, bounded) = crate::runtime::bounded_usage(reported, 100, 100);
    assert_eq!((usage.prompt_tokens, usage.completion_tokens, bounded), (3, 4, false));
    let (usage, bounded) = crate::runtime::bounded_usage(crate::llm::TokenUsage::default(), 12, 5);
    assert_eq!((usage.prompt_tokens, usage.completion_tokens, bounded), (12, 5, true));
    let (_, bounded) = crate::runtime::bounded_usage(crate::llm::TokenUsage::default(), 0, 0);
    assert!(!bounded, "nothing sent and nothing received bounds nothing");
}

/// A model that answers every question with the same name and counts how
/// often it was asked.
struct CountedModel {
    asked: Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::llm::LlmAdapter for CountedModel {
    fn name(&self) -> &str {
        "counted"
    }
    fn handles(&self, _model: &str) -> bool {
        true
    }
    fn call<'a>(&'a self, _req: &'a crate::llm::LlmRequestRef<'a>) -> futures::future::BoxFuture<'a, Result<crate::llm::LlmResponse, RuntimeError>> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move { Ok(crate::llm::LlmResponse::new(json!({ "name": "Ana", "age": 96 }), crate::llm::TokenUsage::default())) })
    }
}

/// A durable job that resumes on a release that words a refusal
/// differently is served its `with repair N` retry from the journal, not
/// asked again (readiness item 421): the retry is named by the prompt's
/// text and the refused reply, as replay matches it. A journal written
/// under the name earlier releases gave a retry, its exact text, is still
/// read. Another refused reply is another call, and is asked.
#[tokio::test]
async fn a_job_resumed_across_a_reworded_refusal_is_served_its_retry() {
    let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let queue = Arc::new(crate::queue::DurableQueueRuntime::open_in_memory().unwrap());
    let attempt = |job: &str| {
        Runtime::builder()
            .llm(Arc::new(CountedModel { asked: asked.clone() }))
            .default_model("gpt")
            .model(RegisteredModel::new("gpt").provider("openai").cost_per_token_in(0.01).cost_per_token_out(0.02))
            .build()
            .with_durable_job(queue.clone(), job.to_string())
    };
    let reply = json!({ "name": "Ana", "age": 969 });
    let retry = |refused: &serde_json::Value, refusal: &str| LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "guess".into(),
        model: "gpt".into(),
        rendered: crate::prompt_repair_rendered("Who is the oldest?", refused, crate::RefusedBy::Type, refusal),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: Vec::new(),
    };
    let before = "at `age`: expected a number between 0 and 150, found 969";
    let now = "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)";
    let count = || asked.load(std::sync::atomic::Ordering::SeqCst);

    // Asked once, worded one way; resumed, worded another: served.
    let job = queue.enqueue("guess", json!([]), 0, 0.0, None, None).unwrap();
    attempt(&job.id).call_llm(retry(&reply, before)).await.unwrap();
    assert_eq!(count(), 1);
    let served = attempt(&job.id).call_llm(retry(&reply, now)).await.unwrap();
    assert_eq!(served.value, json!({ "name": "Ana", "age": 96 }));
    assert_eq!(count(), 1, "the resumed job does not ask the model again");

    // Another refused reply is another call.
    attempt(&job.id).call_llm(retry(&json!({ "name": "Ana", "age": 970 }), now)).await.unwrap();
    assert_eq!(count(), 2);

    // A journal an earlier release wrote names the retry by its exact
    // text; a job it started resumes where those words are unchanged.
    let earlier_job = queue.enqueue("guess", json!([]), 0, 0.0, None, None).unwrap();
    let identity = json!({ "prompt": "guess", "model": "gpt", "rendered": crate::prompt_repair_rendered("Who is the oldest?", &reply, crate::RefusedBy::Type, now), "args": [] });
    let fingerprint = corvid_models::sha256_hex(json!({ "kind": "model", "identity": identity }).to_string().as_bytes());
    queue
        .record_checkpoint(
            &earlier_job.id,
            crate::queue::JobCheckpointKind::CallResult,
            format!("call/model/{fingerprint}/1"),
            json!({ "result": { "response": "from the earlier release", "usage": crate::llm::TokenUsage::default() } }),
            None,
        )
        .unwrap();
    let served = attempt(&earlier_job.id).call_llm(retry(&reply, now)).await.unwrap();
    assert_eq!(served.value, json!("from the earlier release"));
    assert_eq!(count(), 2);
}

/// A `cacheable` prompt answered from this process's cache is in a held
/// request's record all the same. The approval's run, on a server started
/// again since and so with an empty cache, goes on from that answer. It was
/// refused as work that had changed, and the approval could only be denied.
#[tokio::test]
async fn an_answer_from_the_cache_is_in_a_held_requests_record() {
    use crate::granted_approval::GrantedApprover;
    use crate::held_record::{HeldRecord, RecordsInMemory};
    let server = |says: &str| {
        let adapter = crate::llm::mock::MockAdapter::new("m").reply_with_confidence("summarize", serde_json::json!(says), Default::default(), 0.4);
        Runtime::builder().llm(std::sync::Arc::new(adapter)).default_model("m").build()
    };
    let ask = || LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "summarize".into(),
        model: "m".into(),
        rendered: "Summarize the order".into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: vec![],
    };
    let store = std::sync::Arc::new(RecordsInMemory::default());
    let before = server("two chairs");
    before.call_llm_cacheable(ask(), true).await.unwrap();
    let held = before.with_held_record(std::sync::Arc::new(HeldRecord::first_run(store.clone(), "k")));
    assert_eq!(held.call_llm_cacheable(ask(), true).await.unwrap().value, "two chairs", "from the cache");

    let granted = std::sync::Arc::new(GrantedApprover::steps(vec![("Ship".into(), vec![])], "next".into()));
    let after = server("three chairs").with_held_record(std::sync::Arc::new(HeldRecord::approved_run(store, "k", granted.clone())));
    let served = after.call_llm_cacheable(ask(), true).await.expect("the record holds the answer the reviewer was shown");
    assert_eq!(served.value, "two chairs");
    assert_eq!(served.confidence, Some(0.4), "as sure as the model was, so a step that asks a person below 0.9 still does");
    assert_eq!(granted.work_changed(), None);
}

/// A durable job that runs again is given each answer as sure as the model
/// was, whole and streamed. The confidence was not kept, so an answer given
/// at 0.4 came back as certain, and a step that asks a person below 0.9 went
/// on without asking.
#[tokio::test]
async fn an_answer_a_job_kept_is_as_sure_as_it_was() {
    use futures::StreamExt;
    let queue = std::sync::Arc::new(crate::queue::DurableQueueRuntime::open_in_memory().unwrap());
    let job = queue.enqueue("main", serde_json::json!([]), 0, 0.0, None, None).unwrap().id;
    let attempt = || {
        let adapter = crate::llm::mock::MockAdapter::new("m").reply_with_confidence("judge", serde_json::json!("fine"), Default::default(), 0.4);
        Runtime::builder().llm(std::sync::Arc::new(adapter)).default_model("m").build().with_durable_job(queue.clone(), job.clone())
    };
    let ask = |rendered: &str| LlmRequest {
        output_type: None,
        cache_point: None,
        declared_in: None,
        prompt: "judge".into(),
        model: "m".into(),
        rendered: rendered.into(),
        args: vec![],
        output_schema: None,
        sampling: Default::default(),
        messages: vec![],
    };
    for attempt in [attempt(), attempt()] {
        assert_eq!(attempt.call_llm(ask("whole")).await.unwrap().confidence, Some(0.4));
        let chunks: Vec<_> = attempt.call_llm_stream(ask("streamed")).await.unwrap().collect().await;
        let least = chunks.into_iter().filter_map(|chunk| chunk.unwrap().confidence).reduce(f64::min);
        assert_eq!(least, Some(0.4));
    }
}
