use super::*;

#[tokio::test]
async fn stream_agent_yields_values_over_mpsc() {
    let src = "\
agent chunks(text: String) -> Stream<String>:
    yield text
    yield text + \"!\"
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "chunks", vec![Value::String(Arc::from("hi"))], &rt)
        .await
        .expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(
        items,
        vec![
            Value::String(Arc::from("hi")),
            Value::String(Arc::from("hi!")),
        ]
    );
}

#[tokio::test]
async fn returning_a_stream_from_a_stream_agent_forwards_its_chunks() {
    // `agent main() -> Stream<String>: return tell(...)` — the most
    // natural streaming program — silently produced an EMPTY stream
    // before 50d: the spawned stream-agent body discarded the
    // returned value. The return-stream's chunks must forward.
    let src = "agent inner(text: String) -> Stream<String>:
    yield text
    yield text + \"!\"

agent outer(text: String) -> Stream<String>:
    return inner(text)
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "outer", vec![Value::String(Arc::from("hi"))], &rt)
        .await
        .expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(
        items,
        vec![
            Value::String(Arc::from("hi")),
            Value::String(Arc::from("hi!")),
        ]
    );
}

#[tokio::test]
async fn stream_grounded_elements_update_aggregate_provenance_as_consumed() {
    let src = "\
effect retrieval:
    data: grounded

tool fetch_a() -> Grounded<String> uses retrieval
tool fetch_b() -> Grounded<String> uses retrieval

agent docs() -> Stream<Grounded<String>>:
    yield fetch_a()
    yield fetch_b()
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .tool("fetch_a", |_| async move { Ok(json!("a")) })
        .tool("fetch_b", |_| async move { Ok(json!("b")) })
        .build();
    let value = run_agent(&ir, "docs", vec![], &rt).await.expect("run");
    let Value::Stream(stream) = value else {
        panic!("expected stream");
    };

    assert!(stream.provenance().entries.is_empty());

    let first = stream
        .next()
        .await
        .expect("first")
        .expect("first ok");
    match first {
        Value::Grounded(g) => {
            assert_eq!(g.inner.get(), Value::String(Arc::from("a")));
            assert!(g.provenance.has_source("fetch_a"));
        }
        other => panic!("expected grounded first element, got {other:?}"),
    }
    let first_sources = stream.provenance();
    assert!(first_sources.has_source("fetch_a"));
    assert!(!first_sources.has_source("fetch_b"));
    assert!(render_value(&Value::Stream(stream.clone())).contains("retrieval:fetch_a"));

    let second = stream
        .next()
        .await
        .expect("second")
        .expect("second ok");
    match second {
        Value::Grounded(g) => {
            assert_eq!(g.inner.get(), Value::String(Arc::from("b")));
            assert!(g.provenance.has_source("fetch_b"));
        }
        other => panic!("expected grounded second element, got {other:?}"),
    }
    let all_sources = stream.provenance();
    assert!(all_sources.has_source("fetch_a"));
    assert!(all_sources.has_source("fetch_b"));
}

#[tokio::test]
async fn for_loop_consumes_stream_values() {
    let src = "\
agent source() -> Stream<Int>:
    yield 1
    yield 2
    yield 3

agent sum_stream() -> Int:
    total = 0
    for x in source():
        total = total + x
    return total
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let value = run_agent(&ir, "sum_stream", vec![], &rt).await.expect("run");
    assert_eq!(value, Value::Int(6));
}

#[tokio::test]
async fn stream_prompt_is_wrapped_as_singleton_stream() {
    let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with backpressure unbounded
    \"Generate {ctx}\"

agent relay(ctx: String) -> Stream<String>:
    for chunk in generate(ctx):
        yield chunk
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("generate", json!("hello"))))
        .default_model("mock-1")
        .build();
    let stream = run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt)
        .await
        .expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(items, vec![Value::String(Arc::from("hello"))]);
}

#[tokio::test]
async fn resume_token_reopens_prompt_stream_with_delivered_context() {
    let src = "\
prompt draft(topic: String) -> Stream<String>:
    \"Draft {topic}\"

agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    for chunk in stream:
        break
    return resume_token(stream)

agent continue_it(token: ResumeToken<String>) -> String:
    stream = resume(draft, token)
    for chunk in stream:
        return chunk
    return \"empty\"
";
    let ir = ir_of(src);
    let trace_dir = std::env::temp_dir().join(format!(
        "corvid-vm-stream-resume-{}",
        corvid_runtime::now_ms()
    ));
    std::fs::create_dir_all(&trace_dir).unwrap();
    let mock = Arc::new(MockAdapter::new("mock-1").reply("draft", json!("first")));
    let rt = Runtime::builder()
        .tracer(corvid_runtime::Tracer::open(&trace_dir, "run-stream-resume"))
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(mock.clone())
        .default_model("mock-1")
        .build();

    let token = run_agent(&ir, "capture", vec![Value::String(Arc::from("launch"))], &rt)
        .await
        .expect("capture");
    assert!(matches!(token, Value::ResumeToken(_)));

    mock.add_reply("draft", json!("continued"));
    let value = run_agent(&ir, "continue_it", vec![token], &rt)
        .await
        .expect("continue");
    assert_eq!(value, Value::String(Arc::from("continued")));
    drop(rt);

    let body =
        std::fs::read_to_string(trace_dir.join("run-stream-resume.jsonl")).expect("trace file");
    let events: Vec<TraceEvent> = body
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("valid trace event"))
        .collect();
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::LlmCall {
            prompt,
            rendered: Some(rendered),
            ..
        } if prompt == "draft"
            && rendered.contains("Resume after delivered elements")
            && rendered.contains("first")
    )));
}

#[tokio::test]
async fn split_by_partitions_stream_and_merge_fair_round_robins_groups() {
    let src = "\
type Event:
    kind: String
    body: String

agent source() -> Stream<Event>:
    yield Event(\"b\", \"two\")
    yield Event(\"a\", \"one\")
    yield Event(\"b\", \"three\")

agent fanout() -> Stream<Event>:
    groups = source().split_by(\"kind\")
    for event in merge(groups).ordered_by(\"fair_round_robin\"):
        yield event
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "fanout", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    let bodies = items
        .iter()
        .map(|item| struct_string_field(item, "body"))
        .collect::<Vec<_>>();
    assert_eq!(bodies, vec!["two", "one", "three"]);
}

/// `split_by` on a `Float` field groups by the value under `==`, not by a
/// text of it: `0.0` and `-0.0` are equal, so they share one group, the
/// same way a map holds them as one key.
#[tokio::test]
async fn split_by_a_float_field_groups_values_that_are_equal() {
    let src = "\
type Reading:
    level: Float
    label: String

agent source() -> Stream<Reading>:
    yield Reading(2.0, \"a\")
    yield Reading(0.0, \"b\")
    yield Reading(2.5, \"c\")
    yield Reading(0.0 * -1.0, \"d\")
    yield Reading(2.0, \"e\")

agent fanout() -> Stream<Reading>:
    groups = source().split_by(\"level\")
    for reading in merge(groups).ordered_by(\"fifo\"):
        yield reading
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "fanout", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    let labels = items
        .iter()
        .map(|item| struct_string_field(item, "label"))
        .collect::<Vec<_>>();
    assert_eq!(labels, vec!["a", "e", "b", "d", "c"], "three groups: 2.0, then 0.0 with -0.0, then 2.5");
}

/// `merge(...).ordered_by("sorted")` sorts numbers by value, in the order
/// `list.sort()` gives: `2.5`, `9.0`, `10.0`, never the text order that
/// put `10.0` first.
#[tokio::test]
async fn a_sorted_merge_orders_numbers_by_value() {
    let src = "\
agent low() -> Stream<Float>:
    yield 9.0
    yield 2.5

agent high() -> Stream<Float>:
    yield 10.0
    yield 0.0 - 1.5

agent merged() -> Stream<Float>:
    for level in merge([low(), high()]).ordered_by(\"sorted\"):
        yield level

agent as_a_list() -> List<Float>:
    levels = [9.0, 2.5, 10.0, 0.0 - 1.5]
    levels.sort()
    return levels

agent counts() -> Stream<Int>:
    for count in merge([whole(9, 100), whole(10, 2)]).ordered_by(\"sorted\"):
        yield count

agent whole(a: Int, b: Int) -> Stream<Int>:
    yield a
    yield b
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "merged", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(
        items,
        vec![Value::Float(-1.5), Value::Float(2.5), Value::Float(9.0), Value::Float(10.0)]
    );
    let sorted_list = run_agent(&ir, "as_a_list", vec![], &rt).await.expect("run");
    let Value::List(list) = sorted_list else { panic!("a list, got {sorted_list:?}") };
    assert_eq!(items, list.iter_cloned(), "the stream sorts as a list does");

    let stream = run_agent(&ir, "counts", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(items, vec![Value::Int(2), Value::Int(9), Value::Int(10), Value::Int(100)]);
}

/// A sorted stream of text sorts it as text, the way `list.sort()` does.
#[tokio::test]
async fn a_sorted_stream_orders_text_as_text() {
    let src = "\
agent names() -> Stream<String>:
    yield \"pear\"
    yield \"Apple\"
    yield \"apple\"

agent sorted_names() -> Stream<String>:
    for name in names().ordered_by(\"sorted\"):
        yield name
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "sorted_names", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    let texts = items
        .iter()
        .map(|item| match item {
            Value::String(text) => text.to_string(),
            other => panic!("text, got {other:?}"),
        })
        .collect::<Vec<_>>();
    assert_eq!(texts, vec!["Apple", "apple", "pear"]);
}

#[tokio::test]
async fn stream_prompt_confidence_floor_breaches_mid_stream() {
    let src = "\
effect shaky:
    confidence: 0.40

prompt generate(ctx: String) -> Stream<String> uses shaky:
    with min_confidence 0.80
    \"Generate {ctx}\"

agent relay(ctx: String) -> Stream<String>:
    for chunk in generate(ctx):
        yield chunk
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("generate", json!("hello"))))
        .default_model("mock-1")
        .build();
    let stream = run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt)
        .await
        .expect("run");
    let err = collect_stream(stream).await.unwrap_err();
    assert!(matches!(
        err.kind,
        InterpErrorKind::ConfidenceFloorBreached { floor, actual }
            if (floor - 0.80).abs() < 0.001 && (actual - 0.40).abs() < 0.001
    ));
}

#[tokio::test]
async fn stream_prompt_escalates_to_stronger_model_on_low_confidence() {
    let src = "\
model expert:
    capability: expert

prompt generate(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with escalate_to expert
    \"Generate {ctx}\"

agent relay(ctx: String) -> Stream<String>:
    for chunk in generate(ctx):
        yield chunk
";
    let ir = ir_of(src);
    let trace_dir = std::env::temp_dir().join(format!(
        "corvid-vm-stream-upgrade-{}",
        corvid_runtime::now_ms()
    ));
    std::fs::create_dir_all(&trace_dir).unwrap();
    let rt = Runtime::builder()
        .tracer(corvid_runtime::Tracer::open(&trace_dir, "run-stream-upgrade"))
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("cheap").reply_with_confidence(
            "generate",
            json!("draft"),
            TokenUsage::default(),
            0.40,
        )))
        .llm(Arc::new(MockAdapter::new("expert").reply_with_confidence(
            "generate",
            json!("final"),
            TokenUsage::default(),
            0.95,
        )))
        .model(RegisteredModel::new("expert").capability("expert"))
        .default_model("cheap")
        .build();
    let stream = run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt)
        .await
        .expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(items.len(), 1);
    match &items[0] {
        Value::Grounded(g) => {
            assert_eq!(g.inner.get(), Value::String(Arc::from("final")));
            assert!((g.confidence - 0.95).abs() < 0.001);
        }
        other => panic!("expected confidence-wrapped stream item, got {other:?}"),
    }
    drop(rt);

    let body =
        std::fs::read_to_string(trace_dir.join("run-stream-upgrade.jsonl")).expect("trace file");
    let events: Vec<TraceEvent> = body
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("valid trace event"))
        .collect();

    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::StreamUpgrade {
            prompt,
            to_model,
            confidence_observed,
            threshold,
            partial,
            ..
        } if prompt == "generate"
            && to_model == "expert"
            && (*confidence_observed - 0.40).abs() < 0.001
            && (*threshold - 0.80).abs() < 0.001
            // The partial output as the continuation showed it to the
            // stronger model: the value itself, in its JSON form.
            && partial == &json!("draft")
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        TraceEvent::LlmCall {
            prompt,
            model: Some(model),
            rendered: Some(rendered),
            ..
        } if prompt == "generate"
            && model == "expert"
            && rendered.contains("Continue from partial output")
            && rendered.contains("draft")
    )));
}

#[tokio::test]
async fn stream_partial_struct_fields_are_available_as_they_complete() {
    let src = "\
type Plan:
    title: String
    body: String

prompt plan(topic: String) -> Stream<Partial<Plan>>:
    \"Plan {topic}\"

agent first_title(topic: String) -> Option<String>:
    for snapshot in plan(topic):
        return snapshot.title
    return None
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply(
            "plan",
            json!({
                "title": { "tag": "complete", "value": "Ship Corvid" },
                "body": { "tag": "streaming" }
            }),
        )))
        .default_model("mock-1")
        .build();
    let value = run_agent(&ir, "first_title", vec![Value::String(Arc::from("launch"))], &rt)
        .await
        .expect("run");
    assert_eq!(
        value,
        Value::OptionSome(crate::value::BoxedValue::new(Value::String(Arc::from(
            "Ship Corvid"
        ))))
    );
}

#[tokio::test]
async fn stream_prompt_token_limit_breaches_mid_stream() {
    let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with max_tokens 10
    \"Generate {ctx}\"

agent relay(ctx: String) -> Stream<String>:
    for chunk in generate(ctx):
        yield chunk
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(
            MockAdapter::new("mock-1").reply_with_usage(
                "generate",
                json!("hello"),
                TokenUsage {
                    prompt_tokens: 4,
                    completion_tokens: 25,
                    total_tokens: 29,
                    cache_read_tokens: 0,
                    cache_write_tokens: 0,
                },
            ),
        ))
        .default_model("mock-1")
        .build();
    let stream = run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt)
        .await
        .expect("run");
    let err = collect_stream(stream).await.unwrap_err();
    assert!(matches!(
        err.kind,
        InterpErrorKind::TokenLimitExceeded { limit: 10, used: 25 }
    ));
}

#[tokio::test]
async fn stream_budget_termination_fires_before_over_budget_yield() {
    use corvid_ir::{
        IrAgent, IrBlock, IrCallKind, IrExpr, IrExprKind, IrFile, IrParam, IrPrompt,
        IrStmt,
    };
    use corvid_resolve::{DefId, LocalId};
    use corvid_types::Type;

    let sp = Span::new(0, 0);
    let prompt_id = DefId(1);
    let loop_local = LocalId(0);
    let prompt_call = IrExpr {
        kind: IrExprKind::Call {
            kind: IrCallKind::Prompt { def_id: prompt_id, route_arm: None, adversarial_of: None },
            callee_name: "generate".into(),
            args: vec![],
        },
        ty: Type::Stream(Box::new(Type::String)),
        span: sp,
    };
    let yielded_local = IrExpr {
        kind: IrExprKind::Local {
            local_id: loop_local,
            name: "chunk".into(),
        },
        ty: Type::String,
        span: sp,
    };
    let ir = IrFile {
        root_dir: None,
        source_path: None,
        agent_sources: Default::default(),
        agent_modules: Default::default(),
        declaration_sources: Default::default(),
            line_starts: Default::default(),
            sources: None,
        import_fingerprint: None,
        imports: vec![],
        types: vec![],
        tools: vec![],
        prompts: vec![IrPrompt {
            judged_guard: None,
            id: prompt_id,
            name: "generate".into(),
            declared_in: None,
            params: vec![],
            return_ty: Type::Stream(Box::new(Type::String)),
            template: "Generate".into(),
            messages: Vec::new(),
            history_param: None,
            effect_names: vec!["expensive".into()],
            effect_cost: corvid_decimal::Decimal::parse("0.75").unwrap(),
            effect_confidence: 1.0,
            produces_grounded: false,
            cites_strictly_param: None,
            min_confidence: None,
            temperature: None,
            top_p: None,
            repair_attempts: None,
            provider_cache: false,
            batch: false,
            max_tokens: None,
            backpressure: Some(BackpressurePolicy::Bounded(1)),
            escalate_to: None,
            calibrated: false,
            cacheable: false,
            capability_required: None,
            output_format_required: None,
            route: Vec::new(),
            progressive: Vec::new(),
            rollout: None,
            ensemble: None,
            adversarial: None,
            span: sp,
        }],
        agents: vec![IrAgent {
            id: DefId(2),
            name: "relay".into(),
            extern_abi: None,
            params: vec![IrParam {
                name: "ctx".into(),
                local_id: LocalId(1),
                ty: Type::String,
                refinement: None,
                span: sp,
            }],
            return_ty: Type::Stream(Box::new(Type::String)),
            cost_budget: Some(corvid_decimal::Decimal::parse("0.50").unwrap()),
            wrapping_arithmetic: false,
            is_replayable: false,
            pure_fn: false,
            retry_max_attempts: None,
            retry_backoff_ms: None,
            idempotency_key_param: None,
            body: IrBlock {
                stmts: vec![IrStmt::For {
                    var_local: loop_local,
                    var_name: "chunk".into(),
                    iter: prompt_call,
                    walks_its_own_copy: false,
                    body: IrBlock {
                        stmts: vec![IrStmt::Yield {
                            value: yielded_local,
                            span: sp,
                        }],
                        span: sp,
                    },
                    span: sp,
                }],
                span: sp,
            },
            span: sp,
            source_hash: None,
            borrow_sig: None,
        }],
        evals: vec![],
        tests: vec![],
        fixtures: vec![],
        mocks: vec![],
        servers: vec![],
        models: Vec::new(),
        connectors: vec![],
        actions: vec![],
        traces: None,
        forms: vec![],
    };
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(MockAdapter::new("mock-1").reply("generate", json!("chunk"))))
        .default_model("mock-1")
        .build();
    let stream = run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt)
        .await
        .expect("run");
    let err = collect_stream(stream).await.unwrap_err();
    assert!(matches!(
        err.kind,
        InterpErrorKind::BudgetExceeded { budget, used }
            if (budget - 0.50).abs() < 0.001 && (used - 0.75).abs() < 0.001
    ));
}

#[tokio::test]
async fn try_retry_retries_stream_when_first_element_is_err() {
    let src = "\
tool next_mode() -> Int

agent flaky_stream() -> Stream<Result<String, String>>:
    mode = next_mode()
    if mode == 0:
        yield Err(\"network\")
    yield Ok(\"done\")

agent caller() -> Stream<Result<String, String>>:
    for item in try flaky_stream() on error retry 3 times backoff exponential 1:
        yield item
";
    let ir = ir_of(src);
    let modes = Arc::new(std::sync::Mutex::new(std::collections::VecDeque::from([0_i64, 1])));
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .tool("next_mode", {
            let modes = Arc::clone(&modes);
            move |_| {
                let modes = Arc::clone(&modes);
                async move {
                    let next = modes.lock().unwrap().pop_front().unwrap_or(1);
                    Ok(json!(next))
                }
            }
        })
        .build();
    let stream = run_agent(&ir, "caller", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(
        items,
        vec![Value::ResultOk(crate::value::BoxedValue::new(Value::String(Arc::from("done"))))]
    );
}

#[tokio::test]
async fn try_retry_does_not_retry_mid_stream_err() {
    let src = "\
agent flaky_stream() -> Stream<Result<String, String>>:
    yield Ok(\"first\")
    yield Err(\"boom\")

agent caller() -> Stream<Result<String, String>>:
    for item in try flaky_stream() on error retry 3 times backoff exponential 1:
        yield item
";
    let ir = ir_of(src);
    let rt = empty_runtime();
    let stream = run_agent(&ir, "caller", vec![], &rt).await.expect("run");
    let items = collect_stream(stream).await.expect("collect");
    assert_eq!(
        items,
        vec![
            Value::ResultOk(crate::value::BoxedValue::new(Value::String(Arc::from("first")))),
            Value::ResultErr(crate::value::BoxedValue::new(Value::String(Arc::from("boom")))),
        ]
    );
}

#[tokio::test]
async fn bounded_stream_channel_round_trips_values() {
    let (sender, stream) = crate::value::StreamValue::channel(BackpressurePolicy::Bounded(2));
    assert!(sender.send(Ok(Value::Int(1))).await);
    assert!(sender.send(Ok(Value::Int(2))).await);
    drop(sender);
    let mut items = Vec::new();
    while let Some(item) = stream.next().await {
        items.push(item.expect("item"));
    }
    assert_eq!(items, vec![Value::Int(1), Value::Int(2)]);
}

#[tokio::test]
async fn unbounded_stream_channel_round_trips_values() {
    let (sender, stream) = crate::value::StreamValue::channel(BackpressurePolicy::Unbounded);
    assert!(sender.send(Ok(Value::String(Arc::from("a")))).await);
    drop(sender);
    let items = collect_stream(Value::Stream(stream)).await.expect("collect");
    assert_eq!(items, vec![Value::String(Arc::from("a"))]);
}

#[tokio::test]
async fn pulls_from_stream_channel_round_trips_with_policy_label() {
    let (sender, stream) =
        crate::value::StreamValue::channel(BackpressurePolicy::PullsFrom("producer_rate".into()));
    assert_eq!(stream.backpressure().label(), "pulls_from(producer_rate)");
    assert!(sender.send(Ok(Value::String(Arc::from("a")))).await);
    drop(sender);
    let items = collect_stream(Value::Stream(stream)).await.expect("collect");
    assert_eq!(items, vec![Value::String(Arc::from("a"))]);
}

fn struct_string_field(value: &Value, field: &str) -> String {
    let Value::Struct(value) = value else {
        panic!("expected struct, got {value:?}");
    };
    match value.get_field(field).expect("field") {
        Value::String(value) => value.to_string(),
        other => panic!("expected string field, got {other:?}"),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn history_segments_splice_and_truncate() {
    use corvid_ast::Span;
    use corvid_ir::{IrParam, IrPrompt};
    use corvid_resolve::{DefId, LocalId};
    use corvid_types::Type;
    // Slice 46c: system blocks first, history in list order, then
    // the current turn; truncation drops history oldest-first.
    use crate::interp::prompt_segments_for_test as segments_for_test;
    let prompt = IrPrompt {
        judged_guard: None,
        id: DefId(900),
        name: "chat".into(),
        declared_in: None,
        params: vec![
            IrParam {
                name: "history".into(),
                local_id: LocalId(0),
                ty: Type::List(Box::new(Type::Unknown)),
                refinement: None,
                span: Span::new(0, 0),
            },
            IrParam {
                name: "q".into(),
                local_id: LocalId(1),
                ty: Type::String,
                refinement: None,
                span: Span::new(0, 0),
            },
        ],
        return_ty: Type::String,
        template: "{q}".into(),
        messages: vec![
            corvid_ir::IrPromptMessage {
                role: "system".into(),
                template: "be terse".into(),
            },
            corvid_ir::IrPromptMessage {
                role: "user".into(),
                template: "{q}".into(),
            },
        ],
        history_param: Some(0),
        effect_names: vec![],
        effect_cost: corvid_decimal::Decimal::ZERO,
        effect_confidence: 1.0,
        produces_grounded: false,
        cites_strictly_param: None,
        min_confidence: None,
        max_tokens: None,
        temperature: None,
        top_p: None,
        repair_attempts: None,
        provider_cache: false,
        batch: false,
        backpressure: None,
        escalate_to: None,
        calibrated: false,
        cacheable: false,
        capability_required: None,
        output_format_required: None,
        route: vec![],
        progressive: vec![],
        rollout: None,
        ensemble: None,
        adversarial: None,
        span: Span::new(0, 0),
    };
    let mk = |role: &str, content: &str| {
        Value::new_struct(
            DefId(901),
            "AiMessage".to_string(),
            vec![
                ("role".to_string(), Value::String(role.into())),
                ("content".to_string(), Value::String(content.into())),
            ],
        )
    };
    let history = Value::List(crate::value::ListValue::new(vec![
        mk("user", "first turn"),
        mk("assistant", "first answer"),
    ]));
    let args = vec![history, Value::String("now?".into())];
    let segments = segments_for_test(&prompt, &args).expect("segments build");
    assert_eq!(segments.system.len(), 1);
    assert_eq!(segments.history.len(), 2);
    assert_eq!(segments.turn.len(), 1);
    let flat = segments.flatten();
    assert_eq!(
        flat.iter().map(|m| m.role.as_str()).collect::<Vec<_>>(),
        vec!["system", "user", "assistant", "user"]
    );
    assert_eq!(flat[1].content, "first turn");
    assert_eq!(flat[3].content, "\"now?\"");
}

#[tokio::test]
async fn timeout_bounds_a_slow_tool_call() {
    // `try slow() timeout 50` fails fast instead of hanging; the
    // error names the bound.
    let src = "\
tool slow() -> String

agent main() -> String:
    return try slow() timeout 50
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .tool("slow", |_| async move {
            tokio::time::sleep(std::time::Duration::from_millis(5_000)).await;
            Ok(json!("too late"))
        })
        .build();
    let err = run_agent(&ir, "main", vec![], &rt)
        .await
        .expect_err("the slow tool must time out");
    assert!(matches!(err.kind, InterpErrorKind::Timeout { milliseconds: 50 }));
    let message = err.to_string();
    assert!(
        message.contains("timed out after 50ms"),
        "the error must name the bound: {message}"
    );
}

#[tokio::test]
async fn timeout_with_retry_recovers_when_an_attempt_is_fast() {
    // First attempt sleeps past the bound; the retry's attempt
    // returns immediately — timeout + retry compose.
    let src = "\
tool flaky() -> String

agent main() -> String:
    return try flaky() timeout 100 on error retry 2 times backoff linear 1
";
    let ir = ir_of(src);
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let calls_in = std::sync::Arc::clone(&calls);
    let rt = Runtime::builder()
        .tool("flaky", move |_| {
            let n = calls_in.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move {
                if n == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(5_000)).await;
                }
                Ok(json!("recovered"))
            }
        })
        .build();
    let value = run_agent(&ir, "main", vec![], &rt)
        .await
        .expect("the second attempt must succeed");
    assert_eq!(value, Value::String(Arc::from("recovered")));
}

#[tokio::test]
async fn circuit_breaker_opens_after_consecutive_failures() {
    // `breaker 2`: two consecutive failures open the breaker; the
    // third call refuses BEFORE dispatch, naming the breaker.
    let src = "tool wobbly() -> Result<String, String> breaker 2

agent main() -> Int:
    for i in [1, 2, 3]:
        result = wobbly()
    return 0
";
    let ir = ir_of(src);
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let calls_in = std::sync::Arc::clone(&calls);
    let rt = Runtime::builder()
        .tool("wobbly", move |_| {
            calls_in.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            async move { Ok(json!({"tag": "err", "err": "provider down"})) }
        })
        .build();
    let err = run_agent(&ir, "main", vec![], &rt)
        .await
        .expect_err("the breaker must refuse once open");
    let message = format!("{err:?}");
    assert!(
        message.contains("circuit breaker open for `wobbly`"),
        "the refusal must name the breaker: {message}"
    );
    assert_eq!(
        calls.load(std::sync::atomic::Ordering::SeqCst),
        2,
        "the breaker must stop dispatch after 2 consecutive failures"
    );
}

#[tokio::test]
async fn judged_guard_rejects_below_threshold_output() {
    let src = "\
prompt summarize(text: String) -> String:
    with judged \"contains no PII\" min 0.9
    \"Summarize {text}\"

agent main() -> String:
    return summarize(\"secret data\")
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .llm(Arc::new(
            MockAdapter::new("mock-1")
                .reply("summarize", json!("Bob lives at 12 Elm St."))
                .reply("__corvid_eval_judge", json!({"score": 0.2})),
        ))
        .default_model("mock-1")
        .build();
    let err = run_agent(&ir, "main", vec![], &rt)
        .await
        .expect_err("a 0.2 score must fail a 0.9 guard");
    let message = format!("{err:?}");
    assert!(
        message.contains("judged guard failed")
            && message.contains("0.9")
            && message.contains("contains no PII"),
        "the failure must name score, threshold, and criteria: {message}"
    );
}

#[tokio::test]
async fn judged_guard_passes_above_threshold_output() {
    let src = "\
prompt summarize(text: String) -> String:
    with judged \"contains no PII\" min 0.9
    \"Summarize {text}\"

agent main() -> String:
    return summarize(\"public data\")
";
    let ir = ir_of(src);
    let rt = Runtime::builder()
        .llm(Arc::new(
            MockAdapter::new("mock-1")
                .reply("summarize", json!("A clean, anonymous summary."))
                .reply("__corvid_eval_judge", json!({"score": 0.97})),
        ))
        .default_model("mock-1")
        .build();
    let value = run_agent(&ir, "main", vec![], &rt)
        .await
        .expect("a 0.97 score must pass a 0.9 guard");
    assert_eq!(value, Value::String(Arc::from("A clean, anonymous summary.")));
}

/// Every prompt text a traced run sent a model, in order.
fn sent_texts(trace: &std::path::Path) -> Vec<(String, String)> {
    corvid_trace_schema::read_events_from_path(trace)
        .unwrap()
        .into_iter()
        .filter_map(|event| match event {
            TraceEvent::LlmCall { prompt, rendered, .. } => Some((prompt, rendered.unwrap_or_default())),
            _ => None,
        })
        .collect()
}

/// A reply a judge refused is retried saying the judge refused it, with
/// the judge's verdict, never that it failed schema validation, which did
/// not happen. A retry in the words earlier releases wrote for it still
/// replays.
#[tokio::test]
async fn a_judged_refusal_is_retried_saying_the_judge_refused_it() {
    let src = "\
prompt summarize(text: String) -> String:
    with repair 1
    with judged \"contains no PII\" min 0.9
    \"Summarize {text}\"

agent main() -> String:
    return summarize(\"secret data\")
";
    let ir = ir_of(src);
    let dir = tempfile::tempdir().unwrap();
    let rt = Runtime::builder()
        .llm(Arc::new(
            MockAdapter::new("mock-1")
                .reply("summarize", json!("Bob lives at 12 Elm St."))
                .reply("__corvid_eval_judge", json!({"score": 0.2})),
        ))
        .default_model("mock-1")
        .trace_to(dir.path())
        .build();
    let err = run_agent(&ir, "main", vec![], &rt).await.expect_err("the judge refuses both replies");
    assert!(format!("{err:?}").contains("judged guard failed"), "{err:?}");
    let trace = rt.tracer().path().to_path_buf();
    drop(rt);
    let sent = sent_texts(&trace);
    let names: Vec<&str> = sent.iter().map(|(prompt, _)| prompt.as_str()).collect();
    assert_eq!(names, ["summarize", "__corvid_eval_judge", "summarize", "__corvid_eval_judge"], "{sent:#?}");
    let retry = &sent[2].1;
    assert!(
        retry.starts_with("Summarize \"secret data\"\n\nYour previous response was:\n\"Bob lives at 12 Elm St.\"\n\nA judge refused it: prompt `summarize`: judged guard failed"),
        "{retry}"
    );
    assert!(retry.ends_with("\nRespond again, with an answer the judge will accept."), "{retry}");
    assert!(!retry.contains("schema"), "the retry does not say schema validation refused it: {retry}");

    // The retry as earlier releases wrote it, with the type's words.
    let earlier = dir.path().join("earlier.jsonl");
    let mut events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    let mut rewritten = 0;
    for event in &mut events {
        if let TraceEvent::LlmCall { rendered: Some(rendered), .. } = event {
            if rendered.contains("\n\nA judge refused it: ") {
                *rendered = rendered
                    .replace("\n\nA judge refused it: ", "\n\nIt failed schema validation: ")
                    .replace("\nRespond again, with an answer the judge will accept.", "\nRespond again, matching the required schema exactly.");
                rewritten += 1;
            }
        }
    }
    assert_eq!(rewritten, 1);
    corvid_trace_schema::write_events_to_path(&earlier, &events).unwrap();
    let replay = Runtime::builder().default_model("mock-1").replay_from(&earlier).build();
    let replayed = run_agent(&ir, "main", vec![], &replay).await.expect_err("the replay fails as the run did");
    let replayed = format!("{replayed:?}");
    assert!(replayed.contains("judged guard failed") && !replayed.contains("diverge"), "{replayed}");
}

/// A reply its type refuses is still retried saying it failed schema
/// validation, with why.
#[tokio::test]
async fn a_reply_its_type_refuses_is_retried_saying_it_failed_schema_validation() {
    let src = "\
prompt score(text: String) -> Int:
    with repair 1
    \"Score {text}\"

agent main() -> Int:
    return score(\"great\")
";
    let ir = ir_of(src);
    let dir = tempfile::tempdir().unwrap();
    let rt = Runtime::builder()
        .llm(Arc::new(MockAdapter::new("mock-1").reply("score", json!("very good"))))
        .default_model("mock-1")
        .trace_to(dir.path())
        .build();
    run_agent(&ir, "main", vec![], &rt).await.expect_err("the type refuses both replies");
    let trace = rt.tracer().path().to_path_buf();
    drop(rt);
    let sent = sent_texts(&trace);
    assert_eq!(sent.len(), 2, "{sent:#?}");
    let retry = &sent[1].1;
    assert!(retry.starts_with("Score \"great\"\n\nYour previous response was:\n\"very good\"\n\nIt failed schema validation: prompt `score`: "), "{retry}");
    assert!(retry.ends_with("\nRespond again, matching the required schema exactly."), "{retry}");
}

#[tokio::test]
async fn first_chunk_deadline_cancels_the_producer_awaiting_its_tool() {
    let ir = ir_of("tool slow() -> String\nagent chunks() -> Stream<String>:\n    yield slow()\nagent main() -> Stream<String>:\n    return try chunks() timeout 50\n");
    let (dropped, observed) = tokio::sync::oneshot::channel::<()>();
    let once = std::sync::Mutex::new(Some(dropped));
    let rt = Runtime::builder().tool("slow", move |_| {
        let guard = once.lock().unwrap().take().unwrap();
        async move {
            let _guard = guard;
            std::future::pending().await
        }
    }).build();
    let Value::Stream(stream) = run_agent(&ir, "main", vec![], &rt).await.unwrap() else {
        panic!("expected a stream");
    };
    let err = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await.expect("stream deadline was ignored").unwrap().unwrap_err();
    assert!(matches!(err.kind, InterpErrorKind::Timeout { milliseconds: 50 }));
    assert!(tokio::time::timeout(std::time::Duration::from_secs(1), observed)
        .await.expect("producer kept running after its stream timed out").is_err());
}

/// A streaming adapter for tests: `generate` arrives as three chunks, one
/// at a time; every other prompt is answered whole.
struct Chunked;

impl corvid_runtime::llm::LlmAdapter for Chunked {
    fn name(&self) -> &str {
        "chunked"
    }
    fn handles(&self, model: &str) -> bool {
        model == "chunked"
    }
    fn call<'a>(
        &'a self,
        req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> futures::future::BoxFuture<'a, Result<corvid_runtime::llm::LlmResponse, RuntimeError>> {
        let answer = if req.prompt == "generate" { "a b c".to_string() } else { format!("loud:{}", req.rendered) };
        Box::pin(async move { Ok(corvid_runtime::llm::LlmResponse::new(json!(answer), TokenUsage::default())) })
    }
    fn stream<'a>(
        &'a self,
        req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> futures::future::BoxFuture<'a, Result<corvid_runtime::llm::LlmChunkStream, RuntimeError>> {
        Box::pin(async move {
            assert_eq!(req.prompt, "generate");
            let chunks: Vec<Result<corvid_runtime::llm::LlmStreamChunk, RuntimeError>> = ["a ", "b ", "c"]
                .iter()
                .enumerate()
                .map(|(i, delta)| {
                    Ok(corvid_runtime::llm::LlmStreamChunk { delta: delta.to_string(), done: i == 2, usage: None, confidence: None })
                })
                .collect();
            let stream: corvid_runtime::llm::LlmChunkStream = Box::pin(futures::stream::iter(chunks));
            Ok(stream)
        })
    }
}

/// A loop that reads a streamed prompt calls another prompt per chunk, so
/// those calls are recorded between the stream's call and its result,
/// which is written when the stream ends; the replay still serves both.
#[tokio::test]
async fn a_streamed_prompt_whose_loop_calls_a_prompt_replays() {
    let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with backpressure bounded(1)
    \"Generate {ctx}\"

prompt shout(word: String) -> String:
    \"Shout {word}\"

agent loud(ctx: String) -> List<String>:
    said: List<String> = []
    for chunk in generate(ctx):
        said.append(shout(chunk))
    return said
";
    let ir = ir_of(src);
    let dir = tempfile::tempdir().unwrap();
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Chunked))
        .default_model("chunked")
        .trace_to(dir.path())
        .build();
    let live = run_agent(&ir, "loud", vec![Value::String(Arc::from("ctx"))], &rt).await.expect("run");
    let Value::List(said) = &live else { panic!("{live:?}") };
    assert_eq!(said.iter_cloned().len(), 3, "three chunks, three calls: {live}");
    let trace = rt.tracer().path().to_path_buf();
    drop(rt);
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    let kinds: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            TraceEvent::LlmCall { prompt, .. } => Some(format!("call {prompt}")),
            TraceEvent::LlmResult { prompt, .. } => Some(format!("result {prompt}")),
            _ => None,
        })
        .collect();
    assert_ne!(kinds.get(1).map(String::as_str), Some("result generate"), "the loop's calls come before the stream's result: {kinds:?}");
    let replay = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .default_model("chunked")
        .replay_from(&trace)
        .build();
    let replayed = run_agent(&ir, "loud", vec![Value::String(Arc::from("ctx"))], &replay).await.expect("replays");
    assert_eq!(replayed.to_string(), live.to_string());
}

/// An entry agent that returns a stream completes its run when the stream
/// ends, so the calls made while it is read come before `run_completed` in
/// the trace, and the run replays.
#[tokio::test]
async fn a_run_that_returns_a_stream_ends_with_it_and_replays() {
    let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with backpressure bounded(1)
    \"Generate {ctx}\"

prompt shout(word: String) -> String:
    \"Shout {word}\"

agent relay(ctx: String) -> Stream<String>:
    for chunk in generate(ctx):
        yield shout(chunk)
";
    let ir = ir_of(src);
    let dir = tempfile::tempdir().unwrap();
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(Chunked))
        .default_model("chunked")
        .trace_to(dir.path())
        .build();
    let live = collect_stream(run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &rt).await.expect("run"))
        .await
        .expect("collect");
    assert_eq!(live.len(), 3);
    let trace = rt.tracer().path().to_path_buf();
    drop(rt);
    let events = corvid_trace_schema::read_events_from_path(&trace).unwrap();
    assert!(matches!(events.last(), Some(TraceEvent::RunCompleted { ok: true, .. })), "the run ends last: {:?}", events.last());
    let replay = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .default_model("chunked")
        .replay_from(&trace)
        .build();
    let replayed = collect_stream(run_agent(&ir, "relay", vec![Value::String(Arc::from("ctx"))], &replay).await.expect("replays"))
        .await
        .expect("the replayed stream reaches its end");
    assert_eq!(replayed, live);
}

/// Typed prompt streams TS-2: a `Stream<T>` prompt is asked for every item
/// as `{"items": [...]}` and yields each, in order, each held to `T`.
#[tokio::test]
async fn a_typed_stream_yields_every_item_in_order() {
    let src = "\
type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    \"List the problems in {code}\"

agent lines(code: String) -> String:
    seen = \"\"
    for issue in review(code):
        seen = seen + issue.line.to_string() + \":\" + issue.message + \";\"
    return seen
";
    let ir = ir_of(src);
    let reply = |answer: serde_json::Value| {
        Runtime::builder()
            .approver(Arc::new(ProgrammaticApprover::always_yes()))
            .llm(Arc::new(MockAdapter::new("mock-1").reply("review", answer)))
            .default_model("mock-1")
            .build()
    };
    let rt = reply(json!({ "items": [
        { "line": 3, "message": "unused" },
        { "line": 7, "message": "shadowed" },
        { "line": 9, "message": "unreachable" }
    ] }));
    let value = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect("run");
    assert_eq!(value, Value::String(Arc::from("3:unused;7:shadowed;9:unreachable;")));

    let rt = reply(json!({ "items": [] }));
    let value = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect("run");
    assert_eq!(value, Value::String(Arc::from("")), "no items is a valid answer");

    // One bare item is not a list of items: refused by name, never read as one.
    let rt = reply(json!({ "line": 3, "message": "unused" }));
    let error = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect_err("refused");
    assert!(error.to_string().contains("items"), "{error}");

    // An item that is not an `Issue` is refused as any typed answer is.
    let rt = reply(json!({ "items": [{ "line": "three", "message": "unused" }] }));
    assert!(run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.is_err());
}

/// A streaming adapter for typed items: the answer's text arrives in the
/// pieces it is given, then the stream ends, or fails if `then_fail`.
struct ItemPieces {
    pieces: Vec<&'static str>,
    then_fail: bool,
    asked_for_items: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl corvid_runtime::llm::LlmAdapter for ItemPieces {
    fn name(&self) -> &str {
        "pieces"
    }
    fn handles(&self, model: &str) -> bool {
        model == "pieces"
    }
    fn call<'a>(
        &'a self,
        _req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> futures::future::BoxFuture<'a, Result<corvid_runtime::llm::LlmResponse, RuntimeError>> {
        let whole: String = self.pieces.concat();
        Box::pin(async move { Ok(corvid_runtime::llm::LlmResponse::new(serde_json::from_str(&whole).unwrap(), TokenUsage::default())) })
    }
    fn stream<'a>(
        &'a self,
        req: &'a corvid_runtime::llm::LlmRequestRef<'a>,
    ) -> futures::future::BoxFuture<'a, Result<corvid_runtime::llm::LlmChunkStream, RuntimeError>> {
        let asked = req.output_schema.is_some_and(|schema| schema["required"] == json!([corvid_prompt_format::STREAM_ITEMS_KEY]));
        self.asked_for_items.store(asked, std::sync::atomic::Ordering::SeqCst);
        let last = self.pieces.len() - 1;
        let mut chunks: Vec<Result<corvid_runtime::llm::LlmStreamChunk, RuntimeError>> = self
            .pieces
            .iter()
            .enumerate()
            .map(|(i, delta)| Ok(corvid_runtime::llm::LlmStreamChunk { delta: delta.to_string(), done: i == last && !self.then_fail, usage: None, confidence: None }))
            .collect();
        if self.then_fail {
            chunks.push(Err(RuntimeError::Other("the connection dropped".into())));
        }
        Box::pin(async move { Ok(Box::pin(futures::stream::iter(chunks)) as corvid_runtime::llm::LlmChunkStream) })
    }
}

const ISSUES: &str = "\
type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    \"List the problems in {code}\"

agent lines(code: String) -> List<String>:
    seen: List<String> = []
    for issue in try review(code) on error retry 0 times backoff linear 1:
        seen.append(issue.line.to_string())
    return seen
";

fn pieces_runtime(pieces: Vec<&'static str>, then_fail: bool) -> (Runtime, std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let asked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let rt = Runtime::builder()
        .approver(Arc::new(ProgrammaticApprover::always_yes()))
        .llm(Arc::new(ItemPieces { pieces, then_fail, asked_for_items: asked.clone() }))
        .default_model("pieces")
        .build();
    (rt, asked)
}

/// Typed prompt streams TS-2b: each item is yielded the moment its text
/// closes, while the answer is still arriving. Here the connection drops
/// after two items: both were already delivered, then the stream ends with
/// the failure.
#[tokio::test]
async fn a_typed_stream_yields_each_item_as_its_text_closes() {
    let src = "\
type Issue:
    line: Int
    message: String

prompt review(code: String) -> Stream<Issue>:
    \"List the problems in {code}\"

agent review_all(code: String) -> Stream<Issue>:
    for issue in review(code):
        yield issue
";
    let ir = ir_of(src);
    let pieces = vec![r#"{"items": [{"line": 3, "mess"#, r#"age": "unused"}, {"line""#, r#": 7, "message": "shadowed"}"#, r#", {"line": 9"#];
    let (rt, asked) = pieces_runtime(pieces, true);
    let stream = run_agent(&ir, "review_all", vec![Value::String(Arc::from("x"))], &rt).await.expect("run");
    let Value::Stream(stream) = stream else { panic!("a stream") };
    let mut lines = Vec::new();
    let mut ended = None;
    while let Some(chunk) = stream.next_chunk().await {
        match chunk {
            Ok(chunk) => lines.push(format!("{}", chunk.value)),
            Err(error) => {
                ended = Some(error.to_string());
                break;
            }
        }
    }
    assert!(asked.load(std::sync::atomic::Ordering::SeqCst), "asked for every item");
    assert_eq!(lines.len(), 2, "both whole items arrived before the failure: {lines:?}");
    assert!(lines[0].contains("unused") && lines[1].contains("shadowed"), "{lines:?}");
    assert!(ended.unwrap().contains("connection dropped"));
}

/// An item that is not of the stream's type ends the stream there, after
/// the items before it, naming which item; an answer that ends before its
/// list does fails the same way.
#[tokio::test]
async fn a_malformed_item_or_an_unfinished_list_ends_the_stream_where_it_is() {
    let src = ISSUES.replace("try review(code) on error retry 0 times backoff linear 1", "review(code)");
    let ir = ir_of(&src);
    let (rt, _) = pieces_runtime(vec![r#"{"items": [{"line": 3, "message": "a"}, {"line": "seven", "message": "b"}]}"#], false);
    let error = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect_err("refused");
    assert!(error.to_string().contains("item 2 of the answer"), "{error}");

    let (rt, _) = pieces_runtime(vec![r#"{"items": [{"line": 3, "message": "a"}"#], false);
    let error = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect_err("refused");
    assert!(error.to_string().contains("item"), "{error}");
}

/// A typed stream that must be judged whole (here, `with repair 1`) is not
/// streamed item by item: an item already delivered could not be asked
/// again. It yields its items when the answer ends.
#[tokio::test]
async fn a_typed_stream_with_repair_yields_its_items_from_the_whole_answer() {
    let src = ISSUES
        .replace("try review(code) on error retry 0 times backoff linear 1", "review(code)")
        .replace("prompt review(code: String) -> Stream<Issue>:\n", "prompt review(code: String) -> Stream<Issue>:\n    with repair 1\n");
    let ir = ir_of(&src);
    let (rt, asked) = pieces_runtime(vec![r#"{"items": [{"line": 3, "message": "a"}, {"line": 4, "message": "b"}]}"#], false);
    let value = run_agent(&ir, "lines", vec![Value::String(Arc::from("x"))], &rt).await.expect("run");
    assert_eq!(format!("{value}"), "[\"3\", \"4\"]");
    assert!(!asked.load(std::sync::atomic::Ordering::SeqCst), "answered whole, not streamed");
}

/// The reader the runtime streams with and the request the prompt format
/// builds name the same key.
#[test]
fn the_stream_reader_reads_the_key_the_request_asks_for() {
    assert_eq!(corvid_runtime::llm::stream_items::ITEMS_KEY, corvid_prompt_format::STREAM_ITEMS_KEY);
    let mut reader = corvid_runtime::llm::stream_items::StreamItemReader::new();
    let items = reader.feed(&format!("{{\"{}\": [1, 2]}}", corvid_prompt_format::STREAM_ITEMS_KEY)).unwrap();
    assert_eq!(items, vec![json!(1), json!(2)]);
    reader.finish().unwrap();
}
