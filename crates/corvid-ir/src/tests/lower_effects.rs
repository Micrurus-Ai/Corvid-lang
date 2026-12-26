use super::*;

    #[test]
    fn tool_effect_is_preserved_on_ir_tool() {
        let src = "\
tool send_email(to: String, body: String) -> Nothing dangerous

agent do_it(to: String) -> Nothing:
    approve SendEmail(to, to)
    return send_email(to, to)
";
        let ir = lower_src(src);
        assert_eq!(ir.tools.len(), 1);
        assert!(matches!(ir.tools[0].effect, Effect::Dangerous));
    }

    #[test]
    fn lowers_prompt_stream_metadata() {
        let src = "\
model expert:
    capability: expert

prompt generate(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with max_tokens 5000
    with backpressure bounded(100)
    with escalate_to expert
    \"Generate {ctx}\"
";
        let ir = lower_src(src);
        let prompt = &ir.prompts[0];
        assert_eq!(prompt.min_confidence, Some(0.80));
        assert_eq!(prompt.max_tokens, Some(5000));
        assert_eq!(prompt.backpressure, Some(BackpressurePolicy::Bounded(100)));
        assert_eq!(prompt.escalate_to.as_deref(), Some("expert"));
    }

    #[test]
    fn lowers_stream_resume_token_and_resume_call() {
        let src = "\
prompt draft(topic: String) -> Stream<String>:
    \"Draft {topic}\"

agent capture(topic: String) -> ResumeToken<String>:
    stream = draft(topic)
    return resume_token(stream)

agent continue_it(token: ResumeToken<String>) -> Stream<String>:
    return resume(draft, token)
";
        let ir = lower_src(src);
        let capture = ir
            .agents
            .iter()
            .find(|agent| agent.name == "capture")
            .expect("capture agent");
        match &capture.body.stmts[1] {
            IrStmt::Return {
                value: Some(value), ..
            } => {
                assert!(matches!(value.kind, IrExprKind::StreamResumeToken { .. }));
            }
            other => panic!("expected resume-token return, got {other:?}"),
        }

        let continue_it = ir
            .agents
            .iter()
            .find(|agent| agent.name == "continue_it")
            .expect("continue_it agent");
        match &continue_it.body.stmts[0] {
            IrStmt::Return {
                value: Some(value), ..
            } => match &value.kind {
                IrExprKind::ResumeStream { prompt_name, .. } => {
                    assert_eq!(prompt_name, "draft");
                }
                other => panic!("expected resume stream, got {other:?}"),
            },
            other => panic!("expected resume return, got {other:?}"),
        }
    }

    #[test]
    fn lowers_stream_split_merge_with_order_policy() {
        let src = "\
type Event:
    kind: String
    body: String

agent source() -> Stream<Event>:
    yield Event(\"b\", \"two\")
    yield Event(\"a\", \"one\")

agent fanout() -> Stream<Event>:
    return merge(source().split_by(\"kind\")).ordered_by(\"fair_round_robin\")
";
        let ir = lower_src(src);
        let fanout = ir
            .agents
            .iter()
            .find(|agent| agent.name == "fanout")
            .expect("fanout agent");
        match &fanout.body.stmts[0] {
            IrStmt::Return {
                value: Some(value), ..
            } => match &value.kind {
                IrExprKind::StreamMerge { groups, policy } => {
                    assert_eq!(*policy, StreamMergePolicy::FairRoundRobin);
                    assert!(matches!(groups.kind, IrExprKind::StreamSplitBy { .. }));
                }
                other => panic!("expected stream merge, got {other:?}"),
            },
            other => panic!("expected fanout return, got {other:?}"),
        }
    }

    #[test]
    fn lowers_calibrated_prompt_modifier() {
        let src = "\
prompt classify(ctx: String) -> String:
    calibrated
    \"Classify {ctx}.\"
";
        let ir = lower_src(src);
        assert!(ir.prompts[0].calibrated);
    }

    #[test]
    fn lowers_cacheable_prompt_modifier() {
        let src = "\
prompt classify(ctx: String) -> String:
    cacheable: true
    \"Classify {ctx}.\"
";
        let ir = lower_src(src);
        assert!(ir.prompts[0].cacheable);
    }

    #[test]
    fn lowers_prompt_cites_strictly_param_index() {
        let src = "\
prompt answer(question: String, ctx: Grounded<String>) -> Grounded<String>:
    cites ctx strictly
    \"Answer from {ctx}\"
";
        let ir = lower_src(src);
        let prompt = &ir.prompts[0];
        assert_eq!(prompt.cites_strictly_param, Some(1));
    }

    #[test]
    fn grounded_unwrap_lowers_to_explicit_ir_node() {
        let src = "\
effect retrieval:
    data: grounded

tool fetch_doc(id: String) -> Grounded<String> uses retrieval

agent load(id: String) -> String:
    doc = fetch_doc(id)
    return doc.unwrap_discarding_sources()
";
        let ir = lower_src(src);
        let agent = ir.agents.iter().find(|a| a.name == "load").unwrap();
        let ret = agent
            .body
            .stmts
            .iter()
            .find_map(|stmt| match stmt {
                IrStmt::Return {
                    value: Some(value), ..
                } => Some(value),
                _ => None,
            })
            .expect("return value");
        assert!(
            matches!(ret.kind, IrExprKind::UnwrapGrounded { .. }),
            "expected UnwrapGrounded, got {:?}",
            ret.kind
        );
        assert_eq!(ret.ty, corvid_types::Type::String);
    }

    // Provenance Propagation slice 3 — the IR-tier checkpoint. Slice 2
    // taught the typechecker the contagion law (`g + 1` where `g` is
    // grounded has checker type `Grounded<Int>`). `lower_expr` copies
    // the checker's per-span type into `IrExpr.ty`, so that contagion
    // result must flow end-to-end into the IR: the `BinOp` node's
    // `ty` is `Grounded<Int>`. This is the field slices 4 (interpreter)
    // and 5 (native codegen) read to know an operator result is
    // grounded — without re-deriving it. The mechanism already exists;
    // these tests prove it and guard it against regression.

    #[test]
    fn contagious_operator_carries_grounded_result_type_into_the_ir() {
        let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Int uses retrieval

agent add_to_grounded(id: String) -> Grounded<Int>:
    g = fetch_n(id)
    return g + 1
";
        let ir = lower_src(src);
        let agent = ir
            .agents
            .iter()
            .find(|a| a.name == "add_to_grounded")
            .expect("add_to_grounded agent");
        let ret = agent
            .body
            .stmts
            .iter()
            .find_map(|stmt| match stmt {
                IrStmt::Return {
                    value: Some(value), ..
                } => Some(value),
                _ => None,
            })
            .expect("return value");
        assert!(
            matches!(ret.kind, IrExprKind::BinOp { .. }),
            "expected BinOp, got {:?}",
            ret.kind
        );
        assert_eq!(
            ret.ty,
            corvid_types::Type::Grounded(Box::new(corvid_types::Type::Int)),
            "the contagious operator's IR node must carry Grounded<Int>"
        );
    }

    #[test]
    fn ordinary_operator_carries_plain_result_type_into_the_ir() {
        // Regression guard: a non-contagious operator's IR node carries
        // the plain inner type — no spurious `Grounded` wrapper.
        let src = "\
agent ordinary() -> Int:
    return 2 + 3
";
        let ir = lower_src(src);
        let agent = ir
            .agents
            .iter()
            .find(|a| a.name == "ordinary")
            .expect("ordinary agent");
        let ret = agent
            .body
            .stmts
            .iter()
            .find_map(|stmt| match stmt {
                IrStmt::Return {
                    value: Some(value), ..
                } => Some(value),
                _ => None,
            })
            .expect("return value");
        assert!(
            matches!(ret.kind, IrExprKind::BinOp { .. }),
            "expected BinOp, got {:?}",
            ret.kind
        );
        assert_eq!(ret.ty, corvid_types::Type::Int);
    }

    #[test]
    fn wrapping_agent_with_grounded_int_lowers_to_wrapping_binop() {
        // Provenance Propagation slice 5 — native value-correctness.
        // Under `@wrapping`, a grounded-`Int` operator must still lower
        // to `WrappingBinOp` (the wrapping path), not `BinOp` (the
        // overflow-trapping path). `is_wrapping_int_binop` must see
        // through `Grounded<>` — a `Grounded<Int>` is operationally an
        // `Int`. Without the slice-5 fix this lowers to `BinOp` and a
        // `@wrapping` agent's grounded-int arithmetic would trap on
        // overflow instead of wrapping.
        let src = "\
effect retrieval:
    data: grounded

tool fetch_n(id: String) -> Int uses retrieval

@wrapping
agent add_grounded(id: String) -> Grounded<Int>:
    g = fetch_n(id)
    return g + 1
";
        let ir = lower_src(src);
        let agent = ir
            .agents
            .iter()
            .find(|a| a.name == "add_grounded")
            .expect("add_grounded agent");
        let ret = agent
            .body
            .stmts
            .iter()
            .find_map(|stmt| match stmt {
                IrStmt::Return {
                    value: Some(value), ..
                } => Some(value),
                _ => None,
            })
            .expect("return value");
        assert!(
            matches!(ret.kind, IrExprKind::WrappingBinOp { .. }),
            "expected WrappingBinOp under @wrapping, got {:?}",
            ret.kind
        );
    }
