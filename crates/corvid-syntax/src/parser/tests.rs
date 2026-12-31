use super::*;
use crate::lex;
use corvid_ast::{Backoff, BackpressurePolicy, BinaryOp, Expr, Literal, ToolDecl, UnaryOp};

    fn parse(src: &str) -> Expr {
        let tokens = lex(src).expect("lex failed");
        parse_expr(&tokens).expect("parse failed")
    }

    fn try_parse(src: &str) -> Result<Expr, ParseError> {
        let tokens = lex(src).expect("lex failed");
        parse_expr(&tokens)
    }

    fn parse_repl(src: &str) -> ReplItem {
        let tokens = lex(src).expect("lex failed");
        parse_repl_input(&tokens).expect("repl parse failed")
    }

    // -------------------- literals --------------------

    #[test]
    fn int_literal() {
        assert!(matches!(
            parse("42"),
            Expr::Literal { value: Literal::Int(42), .. }
        ));
    }

    #[test]
    fn float_literal() {
        match parse("3.14") {
            Expr::Literal { value: Literal::Float { value: f, .. }, .. } => assert!((f - 3.14).abs() < 1e-9),
            other => panic!("expected float, got {other:?}"),
        }
    }

    #[test]
    fn float_literal_keeps_its_source_digits() {
        // B06 — a literal typed `Decimal` is read from these digits, so
        // trailing zeros and long fractions survive the `f64`.
        match parse("2.50") {
            Expr::Literal { value: Literal::Float { text, .. }, .. } => assert_eq!(text, "2.50"),
            other => panic!("expected float, got {other:?}"),
        }
    }

    #[test]
    fn string_literal() {
        assert!(matches!(
            parse(r#""hello""#),
            Expr::Literal { value: Literal::String(ref s), .. } if s == "hello"
        ));
    }

    #[test]
    fn bool_literals() {
        assert!(matches!(
            parse("true"),
            Expr::Literal { value: Literal::Bool(true), .. }
        ));
        assert!(matches!(
            parse("false"),
            Expr::Literal { value: Literal::Bool(false), .. }
        ));
    }

    #[test]
    fn nothing_literal() {
        assert!(matches!(
            parse("nothing"),
            Expr::Literal { value: Literal::Nothing, .. }
        ));
    }

    #[test]
    fn identifier() {
        assert!(matches!(
            parse("order"),
            Expr::Ident { ref name, .. } if name.name == "order"
        ));
    }

    // -------------------- parentheses --------------------

    #[test]
    fn parenthesized_expression() {
        // `(42)` should produce the same AST as `42`.
        assert!(matches!(
            parse("(42)"),
            Expr::Literal { value: Literal::Int(42), .. }
        ));
    }

    // -------------------- operator precedence --------------------

    #[test]
    fn multiplication_binds_tighter_than_addition() {
        // `1 + 2 * 3` parses as `1 + (2 * 3)`.
        let e = parse("1 + 2 * 3");
        match e {
            Expr::BinOp { op: BinaryOp::Add, ref left, ref right, .. } => {
                assert!(matches!(**left, Expr::Literal { value: Literal::Int(1), .. }));
                match &**right {
                    Expr::BinOp { op: BinaryOp::Mul, left: l2, right: r2, .. } => {
                        assert!(matches!(**l2, Expr::Literal { value: Literal::Int(2), .. }));
                        assert!(matches!(**r2, Expr::Literal { value: Literal::Int(3), .. }));
                    }
                    other => panic!("expected inner Mul, got {other:?}"),
                }
            }
            other => panic!("expected Add at top, got {other:?}"),
        }
    }

    #[test]
    fn parens_override_precedence() {
        // `(1 + 2) * 3` parses as `(Add(1, 2)) * 3`.
        let e = parse("(1 + 2) * 3");
        match e {
            Expr::BinOp { op: BinaryOp::Mul, ref left, ref right, .. } => {
                assert!(matches!(**left, Expr::BinOp { op: BinaryOp::Add, .. }));
                assert!(matches!(**right, Expr::Literal { value: Literal::Int(3), .. }));
            }
            other => panic!("expected Mul at top, got {other:?}"),
        }
    }

    #[test]
    fn logical_precedence_or_below_and() {
        // `a or b and c` parses as `a or (b and c)`.
        let e = parse("a or b and c");
        match e {
            Expr::BinOp { op: BinaryOp::Or, ref right, .. } => {
                assert!(matches!(**right, Expr::BinOp { op: BinaryOp::And, .. }));
            }
            other => panic!("expected Or at top, got {other:?}"),
        }
    }

    #[test]
    fn not_binds_after_and_or() {
        // `not a and b` parses as `(not a) and b`.
        let e = parse("not a and b");
        match e {
            Expr::BinOp { op: BinaryOp::And, ref left, .. } => {
                assert!(matches!(**left, Expr::UnOp { op: UnaryOp::Not, .. }));
            }
            other => panic!("expected And at top, got {other:?}"),
        }
    }

    #[test]
    fn unary_minus_stacks() {
        // `--x` parses as `Neg(Neg(x))`.
        let e = parse("--x");
        match e {
            Expr::UnOp { op: UnaryOp::Neg, ref operand, .. } => {
                assert!(matches!(**operand, Expr::UnOp { op: UnaryOp::Neg, .. }));
            }
            other => panic!("expected outer Neg, got {other:?}"),
        }
    }

    #[test]
    fn unary_minus_binds_tighter_than_binary_minus() {
        // `-x - y` parses as `(Neg(x)) - y`.
        let e = parse("-x - y");
        match e {
            Expr::BinOp { op: BinaryOp::Sub, ref left, .. } => {
                assert!(matches!(**left, Expr::UnOp { op: UnaryOp::Neg, .. }));
            }
            other => panic!("expected Sub at top, got {other:?}"),
        }
    }

    // -------------------- postfix operators --------------------

    #[test]
    fn field_access_chains() {
        // `a.b.c` parses as `FieldAccess(FieldAccess(a, b), c)`.
        let e = parse("a.b.c");
        match e {
            Expr::FieldAccess { ref target, ref field, .. } => {
                assert_eq!(field.name, "c");
                assert!(matches!(**target, Expr::FieldAccess { .. }));
            }
            other => panic!("expected outer FieldAccess, got {other:?}"),
        }
    }

    #[test]
    fn call_with_args() {
        let e = parse("f(1, 2, 3)");
        match e {
            Expr::Call { ref callee, ref args, .. } => {
                assert!(matches!(**callee, Expr::Ident { .. }));
                assert_eq!(args.len(), 3);
            }
            other => panic!("expected Call, got {other:?}"),
        }
    }

    #[test]
    fn call_with_trailing_comma() {
        let e = parse("f(1, 2,)");
        match e {
            Expr::Call { args, .. } => assert_eq!(args.len(), 2),
            other => panic!("expected Call, got {other:?}"),
        }
    }

    #[test]
    fn indexing() {
        let e = parse("xs[0]");
        assert!(matches!(e, Expr::Index { .. }));
    }

    #[test]
    fn mixed_postfix_chain() {
        // `f(x).y[z]` — call, field, index in order.
        let e = parse("f(x).y[z]");
        match e {
            Expr::Index { target, .. } => match *target {
                Expr::FieldAccess { target, .. } => {
                    assert!(matches!(*target, Expr::Call { .. }));
                }
                other => panic!("expected FieldAccess, got {other:?}"),
            },
            other => panic!("expected outer Index, got {other:?}"),
        }
    }

    // -------------------- list literals --------------------

    #[test]
    fn empty_list() {
        let e = parse("[]");
        match e {
            Expr::List { items, .. } => assert_eq!(items.len(), 0),
            other => panic!("expected List, got {other:?}"),
        }
    }

    #[test]
    fn list_with_items() {
        let e = parse("[1, 2, 3]");
        match e {
            Expr::List { items, .. } => assert_eq!(items.len(), 3),
            other => panic!("expected List, got {other:?}"),
        }
    }

    #[test]
    fn parses_postfix_try_propagate() {
        let e = parse("load_order()?");
        match e {
            Expr::TryPropagate { inner, .. } => {
                assert!(matches!(*inner, Expr::Call { .. }));
            }
            other => panic!("expected TryPropagate, got {other:?}"),
        }
    }

    #[test]
    fn parses_try_retry_with_linear_backoff() {
        let e = parse("try fetch_order(id) on error retry 3 times backoff linear 50");
        match e {
            Expr::TryRetry {
                body,
                attempts,
                backoff,
                ..
            } => {
                assert_eq!(attempts, 3);
                assert_eq!(backoff, Backoff::Linear(50));
                assert!(matches!(*body, Expr::Call { .. }));
            }
            other => panic!("expected TryRetry, got {other:?}"),
        }
    }

    /// A `traces:` item decides something consequential, so a second one
    /// is refused rather than silently replacing the first (lineage L4).
    #[test]
    fn a_repeated_traces_item_is_refused() {
        for item in ["location: \"a\"", "keep: 1 hours", "export: otlp(env(\"A\"))"] {
            let src = format!("traces:
    location: \"t\"
    keep: 2 hours
    export: otlp(env(\"B\"))
    {item}
");
            let tokens = crate::lex(&src).expect("lex");
            let (_, errors) = crate::parse_file(&tokens);
            assert!(errors.iter().any(|e| format!("{e:?}").contains("a second")), "{item}: {errors:?}");
        }
    }

    /// Collector credentials CC-1: `auth:` inside `otlp(...)` takes each
    /// connector form, by the connector rule; any other word is refused.
    #[test]
    fn an_export_takes_a_connector_credential() {
        let export_of = |clause: &str| {
            let src = format!("traces:\n    location: \"t\"\n    keep: 2 hours\n    export: otlp(env(\"E\"){clause})\n");
            let tokens = crate::lex(&src).expect("lex");
            let (file, errors) = crate::parse_file(&tokens);
            (file, errors)
        };
        let auth_of = |clause: &str| {
            let (file, errors) = export_of(clause);
            assert!(errors.is_empty(), "{clause}: {errors:?}");
            let corvid_ast::Decl::Traces(traces) = &file.decls[0] else { panic!("a traces declaration") };
            traces.recording.as_ref().unwrap().export.as_ref().unwrap().auth.clone()
        };
        assert_eq!(auth_of(""), None);
        assert!(matches!(auth_of(r#", auth: bearer(secret("T"))"#), Some(corvid_ast::ConnectorAuth::Bearer(_))));
        assert!(matches!(auth_of(r#", auth: header("x-key", secret("K"))"#), Some(corvid_ast::ConnectorAuth::Header { ref name, .. }) if name == "x-key"));
        assert!(matches!(auth_of(r#", auth: basic(secret("U"), secret("P"))"#), Some(corvid_ast::ConnectorAuth::Basic { .. })));
        let (_, errors) = export_of(r#", headers: bearer(secret("T"))"#);
        assert!(errors.iter().any(|e| format!("{e:?}").contains("`auth:`")), "{errors:?}");
    }

    #[test]
    fn parses_a_fallback_that_names_the_failure() {
        match parse("try fetch_order(id) else failure -> describe(failure)") {
            Expr::TryRetry { failure: Some(name), fallback: Some(fallback), .. } => {
                assert_eq!(name.name, "failure");
                assert!(matches!(*fallback, Expr::Call { .. }));
            }
            other => panic!("expected a named failure, got {other:?}"),
        }
        // The plain form names nothing, even when its fallback is a name.
        match parse("try fetch_order(id) else cached") {
            Expr::TryRetry { failure: None, fallback: Some(fallback), .. } => {
                assert!(matches!(*fallback, Expr::Ident { .. }));
            }
            other => panic!("expected an unnamed fallback, got {other:?}"),
        }
    }

    #[test]
    fn parses_try_retry_with_exponential_backoff() {
        let e = parse("try maybe_send() on error retry 5 times backoff exponential 125");
        match e {
            Expr::TryRetry {
                attempts,
                backoff,
                ..
            } => {
                assert_eq!(attempts, 5);
                assert_eq!(backoff, Backoff::Exponential(125));
            }
            other => panic!("expected TryRetry, got {other:?}"),
        }
    }

    // -------------------- errors --------------------

    #[test]
    fn rejects_chained_comparison() {
        let err = try_parse("a < b < c").unwrap_err();
        assert!(matches!(err.kind, ParseErrorKind::ChainedComparison));
    }

    #[test]
    fn rejects_unclosed_paren() {
        let err = try_parse("(1 + 2").unwrap_err();
        assert!(matches!(err.kind, ParseErrorKind::UnclosedParen));
    }

    #[test]
    fn rejects_unclosed_bracket() {
        let err = try_parse("[1, 2").unwrap_err();
        assert!(matches!(err.kind, ParseErrorKind::UnclosedBracket));
    }

    #[test]
    fn rejects_empty_input() {
        let err = try_parse("").unwrap_err();
        assert!(matches!(err.kind, ParseErrorKind::UnexpectedEof));
    }

    #[test]
    fn rejects_retry_without_backoff_policy_kind() {
        let err = try_parse("try fetch() on error retry 2 times backoff 100").unwrap_err();
        assert!(matches!(err.kind, ParseErrorKind::UnexpectedToken { .. }));
    }

    #[test]
    fn repl_classifies_decl_by_leading_keyword() {
        let item = parse_repl("tool greet(name: String) -> String\n");
        assert!(matches!(item, ReplItem::Decl(Decl::Tool(_))));
    }

    #[test]
    fn repl_classifies_assignment_as_stmt() {
        let item = parse_repl("x = 1\n");
        assert!(matches!(item, ReplItem::Stmt(Stmt::Let { .. })));
    }

    #[test]
    fn repl_classifies_control_flow_as_stmt() {
        let item = parse_repl("return 1\n");
        assert!(matches!(item, ReplItem::Stmt(Stmt::Return { .. })));
    }

    #[test]
    fn repl_classifies_other_input_as_expr() {
        let item = parse_repl("greet(name)\n");
        assert!(matches!(item, ReplItem::Expr(Expr::Call { .. })));
    }

    // -------------------- realistic agent snippets --------------------

    #[test]
    fn parses_field_on_call() {
        // Real Corvid pattern: tool call, then field access.
        let e = parse("get_order(ticket.order_id).amount");
        assert!(matches!(e, Expr::FieldAccess { .. }));
    }

    #[test]
    fn parses_struct_literal_via_call_syntax() {
        // `IssueRefund(order.id, order.amount)` — just a call at parse time.
        let e = parse("IssueRefund(order.id, order.amount)");
        match e {
            Expr::Call { callee, args, .. } => {
                assert!(matches!(*callee, Expr::Ident { .. }));
                assert_eq!(args.len(), 2);
            }
            other => panic!("expected Call, got {other:?}"),
        }
    }

    // =================================================================
    // Statement and block parser tests
    // =================================================================

    use corvid_ast::{Block, Stmt};

    /// Lex a source snippet and strip the leading Newline (if any) so the
    /// token stream begins at the first meaningful token. Tests below use
    /// raw strings with the first line blank for readability.
    fn lex_block_src(src: &str) -> Vec<Token> {
        let mut toks = lex(src).expect("lex failed");
        // Drop an initial Newline introduced by a leading blank line.
        while matches!(toks.first().map(|t| &t.kind), Some(TokKind::Newline)) {
            toks.remove(0);
        }
        toks
    }

    fn parse_blk(src: &str) -> Block {
        let tokens = lex_block_src(src);
        let (block, errors) = parse_block(&tokens);
        assert!(
            errors.is_empty(),
            "parse errors: {:?}\nsource:\n{src}",
            errors
        );
        block
    }

    fn parse_blk_errs(src: &str) -> (Block, Vec<ParseError>) {
        let tokens = lex_block_src(src);
        parse_block(&tokens)
    }

    // -------------------- assignment --------------------

    #[test]
    fn parses_simple_assignment() {
        let b = parse_blk("\n    x = 42\n");
        assert_eq!(b.stmts.len(), 1);
        match &b.stmts[0] {
            Stmt::Let { name, value, .. } => {
                assert_eq!(name.name, "x");
                assert!(matches!(value, Expr::Literal { value: Literal::Int(42), .. }));
            }
            other => panic!("expected Let, got {other:?}"),
        }
    }

    #[test]
    fn parses_assignment_to_call_result() {
        let b = parse_blk("\n    order = get_order(ticket.order_id)\n");
        assert!(matches!(&b.stmts[0], Stmt::Let { .. }));
    }

    #[test]
    fn parses_annotated_assignment() {
        // Slice 45a — `n: Int = 42`, the same `name: Type` shape
        // fields and params use.
        let b = parse_blk("\n    n: Int = 42\n");
        assert_eq!(b.stmts.len(), 1);
        match &b.stmts[0] {
            Stmt::Let { name, ty, value, .. } => {
                assert_eq!(name.name, "n");
                assert!(ty.is_some(), "annotation should populate Stmt::Let.ty");
                assert!(matches!(
                    value,
                    Expr::Literal {
                        value: Literal::Int(42),
                        ..
                    }
                ));
            }
            other => panic!("expected Let, got {other:?}"),
        }
    }

    #[test]
    fn parses_annotated_assignment_with_generic_type() {
        let b = parse_blk("\n    xs: List<Int> = [1, 2, 3]\n");
        match &b.stmts[0] {
            Stmt::Let { ty, .. } => assert!(ty.is_some()),
            other => panic!("expected Let, got {other:?}"),
        }
    }

    #[test]
    fn path_call_statement_is_not_mistaken_for_annotation() {
        // Regression pin (slice 45a): `Weak::upgrade(w)` begins
        // `IDENT ':' ':'` — the annotation lookahead must require
        // exactly ONE colon or path-call expression statements break.
        let b = parse_blk("\n    Weak::upgrade(w)\n");
        assert!(
            matches!(&b.stmts[0], Stmt::Expr { .. }),
            "path-call should parse as an expression statement, got {:?}",
            b.stmts[0]
        );
    }

    #[test]
    fn parses_field_assignment() {
        // Slice 45b — place assignment through a field.
        let b = parse_blk("\n    w.balance = 250.0\n");
        match &b.stmts[0] {
            Stmt::Assign { target, op, .. } => {
                assert!(matches!(target, Expr::FieldAccess { .. }));
                assert!(op.is_none());
            }
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn parses_index_assignment() {
        let b = parse_blk("\n    xs[1] = 99\n");
        match &b.stmts[0] {
            Stmt::Assign { target, op, .. } => {
                assert!(matches!(target, Expr::Index { .. }));
                assert!(op.is_none());
            }
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn parses_compound_assignments() {
        // `x += 1` on a bare local and `w.balance -= 5.0` on a field.
        let b = parse_blk("\n    x += 1\n    w.balance -= 5.0\n    xs[0] *= 2\n");
        match &b.stmts[0] {
            Stmt::Assign { op, .. } => assert!(matches!(op, Some(BinaryOp::Add))),
            other => panic!("expected Assign, got {other:?}"),
        }
        match &b.stmts[1] {
            Stmt::Assign { op, .. } => assert!(matches!(op, Some(BinaryOp::Sub))),
            other => panic!("expected Assign, got {other:?}"),
        }
        match &b.stmts[2] {
            Stmt::Assign { op, .. } => assert!(matches!(op, Some(BinaryOp::Mul))),
            other => panic!("expected Assign, got {other:?}"),
        }
    }

    #[test]
    fn parses_nested_path_assignment() {
        let b = parse_blk("\n    acct.wallet.scores[0] = 7\n");
        assert!(matches!(&b.stmts[0], Stmt::Assign { .. }));
    }

    #[test]
    fn assignment_to_non_place_is_an_error() {
        // A call result is not an assignable place.
        let (_b, errors) = parse_blk_errs("\n    get_wallet() = 5\n");
        assert!(
            !errors.is_empty(),
            "expected a parse error for assignment to a call result"
        );
    }

    #[test]
    fn annotated_assignment_without_value_is_an_error() {
        // A bare declaration `n: Int` (no initializer) is not a
        // statement form — the annotation exists only on assignment.
        let (_b, errors) = parse_blk_errs("\n    n: Int\n");
        assert!(
            !errors.is_empty(),
            "expected a parse error for an annotation without `= value`"
        );
    }

    // -------------------- expression statement --------------------

    #[test]
    fn parses_expression_statement() {
        let b = parse_blk("\n    issue_refund(id, amount)\n");
        assert!(matches!(&b.stmts[0], Stmt::Expr { .. }));
    }

    // -------------------- return --------------------

    #[test]
    fn parses_return_with_value() {
        let b = parse_blk("\n    return decision\n");
        match &b.stmts[0] {
            Stmt::Return { value: Some(_), .. } => {}
            other => panic!("expected Return Some, got {other:?}"),
        }
    }

    #[test]
    fn parses_bare_return() {
        let b = parse_blk("\n    return\n");
        match &b.stmts[0] {
            Stmt::Return { value: None, .. } => {}
            other => panic!("expected Return None, got {other:?}"),
        }
    }

    // -------------------- if / else --------------------

    #[test]
    fn parses_if_without_else() {
        let src = "\n    if x:\n        y = 1\n";
        let b = parse_blk(src);
        match &b.stmts[0] {
            Stmt::If { then_block, else_block: None, .. } => {
                assert_eq!(then_block.stmts.len(), 1);
            }
            other => panic!("expected If, got {other:?}"),
        }
    }

    #[test]
    fn parses_if_with_else() {
        let src = "\n    if x:\n        y = 1\n    else:\n        y = 2\n";
        let b = parse_blk(src);
        match &b.stmts[0] {
            Stmt::If { then_block, else_block: Some(el), .. } => {
                assert_eq!(then_block.stmts.len(), 1);
                assert_eq!(el.stmts.len(), 1);
            }
            other => panic!("expected If, got {other:?}"),
        }
    }

    // -------------------- for --------------------

    #[test]
    fn parses_for_loop() {
        let src = "\n    for item in items:\n        process(item)\n";
        let b = parse_blk(src);
        match &b.stmts[0] {
            Stmt::For { var, body, .. } => {
                assert_eq!(var.name, "item");
                assert_eq!(body.stmts.len(), 1);
            }
            other => panic!("expected For, got {other:?}"),
        }
    }

    // -------------------- approve --------------------

    #[test]
    fn parses_approve_stmt() {
        let b = parse_blk("\n    approve IssueRefund(order.id, order.amount)\n");
        match &b.stmts[0] {
            Stmt::Approve { action, .. } => {
                assert!(matches!(action, Expr::Call { .. }));
            }
            other => panic!("expected Approve, got {other:?}"),
        }
    }

    // -------------------- break / continue / pass --------------------

    #[test]
    fn parses_break_continue_pass() {
        let src = "\n    for x in xs:\n        if x:\n            break\n        if x:\n            continue\n        pass\n";
        let b = parse_blk(src);
        // Just ensure parsing succeeds. (break/continue/pass currently encoded
        // as Expr::Ident statements — will get dedicated AST variants later.)
        assert_eq!(b.stmts.len(), 1);
    }

    #[test]
    fn parses_yield_statement() {
        let src = "\n    yield chunk\n";
        let b = parse_blk(src);
        assert!(matches!(b.stmts[0], Stmt::Yield { .. }));
    }

    #[test]
    fn parses_stream_prompt_modifiers() {
        let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with min_confidence 0.80
    with max_tokens 5000
    with backpressure bounded(100)
    with escalate_to expert
    \"Generate {ctx} in chunks.\"
";
        let file = parse_file_src(src);
        let prompt = match &file.decls[0] {
            Decl::Prompt(prompt) => prompt,
            other => panic!("expected Prompt, got {other:?}"),
        };
        assert!(matches!(
            &prompt.return_ty,
            TypeRef::Generic { name, args, .. }
                if name.name == "Stream"
                    && matches!(&args[0], TypeRef::Named { name, .. } if name.name == "String")
        ));
        assert_eq!(prompt.stream.min_confidence, Some(0.80));
        assert_eq!(prompt.stream.max_tokens, Some(5000));
        assert_eq!(
            prompt.stream.backpressure,
            Some(BackpressurePolicy::Bounded(100))
        );
        assert_eq!(
            prompt.stream.escalate_to.as_ref().map(|model| model.name.as_str()),
            Some("expert")
        );
    }

    #[test]
    fn parses_pull_based_backpressure_modifier() {
        let src = "\
prompt generate(ctx: String) -> Stream<String>:
    with backpressure pulls_from(producer_rate)
    \"Generate {ctx} in chunks.\"
";
        let file = parse_file_src(src);
        let prompt = match &file.decls[0] {
            Decl::Prompt(prompt) => prompt,
            other => panic!("expected Prompt, got {other:?}"),
        };
        assert_eq!(
            prompt.stream.backpressure,
            Some(BackpressurePolicy::PullsFrom("producer_rate".into()))
        );
    }

    #[test]
    fn parses_calibrated_prompt_modifier() {
        let src = "\
prompt classify(ctx: String) -> String:
    calibrated
    \"Classify {ctx}.\"
";
        let file = parse_file_src(src);
        let prompt = match &file.decls[0] {
            Decl::Prompt(prompt) => prompt,
            other => panic!("expected Prompt, got {other:?}"),
        };
        assert!(prompt.calibrated);
    }

    #[test]
    fn parses_cacheable_prompt_modifier() {
        let src = "\
prompt classify(ctx: String) -> String:
    cacheable: true
    calibrated
    \"Classify {ctx}.\"
";
        let file = parse_file_src(src);
        let prompt = match &file.decls[0] {
            Decl::Prompt(prompt) => prompt,
            other => panic!("expected Prompt, got {other:?}"),
        };
        assert!(prompt.cacheable);
        assert!(prompt.calibrated);
    }

    // -------------------- canonical refund_bot body --------------------

    #[test]
    fn parses_refund_bot_body() {
        let src = "
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)

    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)
        issue_refund(order.id, order.amount)

    return decision
";
        let b = parse_blk(src);
        assert_eq!(b.stmts.len(), 4);
        assert!(matches!(b.stmts[0], Stmt::Let { .. }));
        assert!(matches!(b.stmts[1], Stmt::Let { .. }));
        assert!(matches!(b.stmts[2], Stmt::If { .. }));
        assert!(matches!(b.stmts[3], Stmt::Return { .. }));

        // Inner: the if body should contain approve then call.
        if let Stmt::If { then_block, .. } = &b.stmts[2] {
            assert_eq!(then_block.stmts.len(), 2);
            assert!(matches!(then_block.stmts[0], Stmt::Approve { .. }));
            assert!(matches!(then_block.stmts[1], Stmt::Expr { .. }));
        }
    }

    // -------------------- errors --------------------

    #[test]
    fn missing_colon_after_if_reports_error() {
        let src = "\n    if x\n        y = 1\n";
        let (_block, errs) = parse_blk_errs(src);
        assert!(!errs.is_empty(), "expected error for missing colon");
        assert!(
            errs.iter().any(|e| matches!(
                e.kind,
                ParseErrorKind::UnexpectedToken { .. }
            )),
            "expected UnexpectedToken, got {errs:?}"
        );
    }

    #[test]
    fn empty_block_reports_error() {
        // Block with only a blank line inside — no statements. Since the
        // lexer collapses blank lines away entirely, we simulate this with
        // a raw token sequence: Indent Dedent.
        let tokens = vec![
            Token::new(TokKind::Indent, Span::new(0, 0)),
            Token::new(TokKind::Dedent, Span::new(0, 0)),
            Token::new(TokKind::Eof, Span::new(0, 0)),
        ];
        let (_block, errs) = parse_block(&tokens);
        assert!(errs.iter().any(|e| matches!(e.kind, ParseErrorKind::EmptyBlock)));
    }

    #[test]
    fn parser_recovers_and_continues_after_bad_stmt() {
        // First statement is broken (missing `:` after `if`). Second is fine.
        // The parser should report the error but still parse the second.
        let src = "\n    if x\n    y = 42\n";
        let (block, errs) = parse_blk_errs(src);
        assert!(!errs.is_empty());
        // After recovery we should have parsed at least one good statement.
        assert!(
            !block.stmts.is_empty(),
            "expected recovery to yield statements"
        );
    }

    // =================================================================
    // File / declaration parser tests
    // =================================================================

    use corvid_ast::{AgentDecl, Decl, Effect, File, ImportSource, TypeRef, Visibility};

    fn parse_file_src(src: &str) -> File {
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert!(
            errors.is_empty(),
            "parse errors: {:?}\nsource:\n{src}",
            errors
        );
        file
    }

    fn parse_file_errs(src: &str) -> (File, Vec<ParseError>) {
        let tokens = lex(src).expect("lex failed");
        parse_file(&tokens)
    }

    #[test]
    fn nested_child_blocks_preserve_order_and_stop_at_the_next_statement() {
        let source = "fn make() -> Int:\n    items: Int = panel:\n        ui.row:\n            a()\n            b()\n        c()\n    return items\n";
        let file = parse_file_src(source);
        let Decl::Fn(f) = &file.decls[0] else { panic!("expected function") };
        let [Stmt::Let { value: Expr::Call { args, .. }, .. }, Stmt::Return { .. }] =
            f.body.stmts.as_slice() else { panic!("expected assignment then return") };
        let [Expr::List { items, .. }] = args.as_slice() else { panic!("expected list argument") };
        assert_eq!(items.len(), 2);
        let Expr::Call { args, .. } = &items[0] else { panic!("expected nested call") };
        assert!(matches!(args.as_slice(), [Expr::List { items, .. }] if items.len() == 2));
    }

    #[test]
    fn child_blocks_require_indented_expressions() {
        for source in [
            "fn make() -> Int:\n    return panel:\n    return 1\n",
            "fn make() -> Int:\n    return panel:\n        a(), b()\n",
        ] {
            assert!(!parse_file_errs(source).1.is_empty(), "{source}");
        }
    }

    // -------------------- imports --------------------

    #[test]
    fn parses_a_model_import_and_tensor_shapes() {
        let file = parse_file_src(
            "import model \"models/sentiment.onnx\" as sentiment effects: local_inference\n\nagent a(x: Tensor<Float32, [batch, 8]>, s: Tensor<Bool, []>) -> List<Tensor<Int64, [n]>>:\n    return []\n",
        );
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Model));
                assert_eq!(i.module, "models/sentiment.onnx");
                assert_eq!(i.alias.as_ref().unwrap().name, "sentiment");
            }
            other => panic!("expected a model import, got {other:?}"),
        }
        let Decl::Agent(agent) = &file.decls[1] else { panic!("expected an agent") };
        assert_eq!(agent.params[0].ty.source_text(), "Tensor<Float32, [batch, 8]>");
        assert_eq!(agent.params[1].ty.source_text(), "Tensor<Bool, []>");
        assert_eq!(agent.return_ty.source_text(), "List<Tensor<Int64, [n]>>");
    }

    #[test]
    fn parses_the_output_lines_under_a_model_import() {
        let file = parse_file_src(
            "import model \"models/detector.onnx\" as detector effects: local_inference:\n    output \"onnx::Gemm_12\" as boxes\n    output \"output.1\" as scores\n\nagent a() -> Int:\n    return 1\n",
        );
        let Decl::Import(import) = &file.decls[0] else { panic!("expected a model import") };
        let lines: Vec<(&str, &str)> =
            import.model_outputs.iter().map(|line| (line.file_name.as_str(), line.name.name.as_str())).collect();
        assert_eq!(lines, [("onnx::Gemm_12", "boxes"), ("output.1", "scores")]);
        assert!(matches!(file.decls[1], Decl::Agent(_)), "the block ends at the dedent");
    }

    #[test]
    fn an_output_line_is_written_output_name_as_name() {
        for (src, needle) in [
            ("import model \"m.onnx\" as m:\n    outputs \"a.1\" as a\n", "`output \\\"<name in the file>\\\" as <name>`"),
            ("import model \"m.onnx\" as m:\n    output a as b\n", "quoted"),
            ("import model \"m.onnx\" as m:\n    output \"a.1\"\n", "`as` before the name"),
        ] {
            let tokens = lex(src).expect("lex failed");
            let (_, errors) = parse_file(&tokens);
            assert!(errors.iter().any(|e| format!("{e:?}").contains(needle)), "{src}: {errors:?}");
        }
    }

    #[test]
    fn a_model_import_needs_a_name_and_takes_no_use_list() {
        for (src, needle) in [
            ("import model \"m.onnx\"\n", "`as <name>`"),
            ("import model \"m.onnx\" as m use thing\n", "called by its name"),
            ("agent a(x: Tensor<Float32>) -> Int:\n    return 1\n", "shape"),
        ] {
            let tokens = lex(src).expect("lex failed");
            let (_, errors) = parse_file(&tokens);
            assert!(errors.iter().any(|e| format!("{e:?}").contains(needle)), "{src}: {errors:?}");
        }
    }

    #[test]
    fn parses_import_python() {
        let file = parse_file_src(r#"import python "anthropic" as anthropic effects: network"#);
        assert_eq!(file.decls.len(), 1);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Python));
                assert_eq!(i.module, "anthropic");
                assert_eq!(i.alias.as_ref().unwrap().name, "anthropic");
                assert_eq!(i.effect_row.effects.len(), 1);
                assert_eq!(i.effect_row.effects[0].name.name, "network");
            }
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn parses_import_without_alias() {
        let file = parse_file_src(r#"import python "anthropic""#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert_eq!(i.module, "anthropic");
                assert!(i.alias.is_none());
            }
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_file_import_with_alias() {
        let file = parse_file_src(r#"import "./default_policy" as p"#);
        assert_eq!(file.decls.len(), 1);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert_eq!(i.module, "./default_policy");
                assert_eq!(i.alias.as_ref().unwrap().name, "p");
            }
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_file_import_with_parent_dir() {
        let file = parse_file_src(r#"import "../shared/types" as types"#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert_eq!(i.module, "../shared/types");
            }
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_file_import_without_alias() {
        // Grammatically accepted — the resolver will enforce
        // alias-required semantics in `lang-cor-imports-basic-resolve`.
        let file = parse_file_src(r#"import "./helpers""#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert!(i.alias.is_none());
            }
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn corvid_and_python_imports_coexist() {
        let src = "\
import python \"anthropic\" as anthropic
import \"./default_policy\" as policy
";
        let file = parse_file_src(src);
        assert_eq!(file.decls.len(), 2);
        match &file.decls[0] {
            Decl::Import(i) => assert!(matches!(i.source, ImportSource::Python)),
            other => panic!("expected Import, got {other:?}"),
        }
        match &file.decls[1] {
            Decl::Import(i) => assert!(matches!(i.source, ImportSource::Corvid)),
            other => panic!("expected Import, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unknown_import_source_identifier() {
        let (_, errs) = parse_file_errs(r#"import ruby "foo" as f"#);
        assert!(!errs.is_empty(), "expected parse error for unknown import source");
    }

    // -------------------- top-level visibility --------------------

    #[test]
    fn default_visibility_is_private() {
        let file = parse_file_src(
            "\
type Ticket:
    id: String

tool get_order(id: String) -> String

prompt ask(q: String) -> String:
    \"ask {q}\"

agent helper(q: String) -> String:
    return q
",
        );
        for decl in &file.decls {
            match decl {
                Decl::Type(t) => assert!(matches!(t.visibility, Visibility::Private)),
                Decl::Tool(t) => assert!(matches!(t.visibility, Visibility::Private)),
                Decl::Prompt(p) => assert!(matches!(p.visibility, Visibility::Private)),
                Decl::Agent(a) => assert!(matches!(a.visibility, Visibility::Private)),
                _ => {}
            }
        }
    }

    #[test]
    fn public_prefix_marks_type_decl() {
        let file = parse_file_src(
            "\
public type Receipt:
    ok: Bool
",
        );
        match &file.decls[0] {
            Decl::Type(t) => {
                assert_eq!(t.name.name, "Receipt");
                assert!(matches!(t.visibility, Visibility::Public));
            }
            other => panic!("expected Type, got {other:?}"),
        }
    }

    #[test]
    fn public_prefix_marks_agent_decl() {
        let file = parse_file_src(
            "\
public agent check(r: String) -> String:
    return r
",
        );
        match &file.decls[0] {
            Decl::Agent(a) => {
                assert_eq!(a.name.name, "check");
                assert!(matches!(a.visibility, Visibility::Public));
                assert!(a.extern_abi.is_none());
            }
            other => panic!("expected Agent, got {other:?}"),
        }
    }

    #[test]
    fn public_prefix_marks_prompt_decl() {
        let file = parse_file_src(
            "\
public prompt summarise(s: String) -> String:
    \"summarise {s}\"
",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => {
                assert_eq!(p.name.name, "summarise");
                assert!(matches!(p.visibility, Visibility::Public));
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn public_prefix_marks_tool_decl() {
        let file = parse_file_src(r#"public tool fetch(id: String) -> String"#);
        match &file.decls[0] {
            Decl::Tool(t) => {
                assert_eq!(t.name.name, "fetch");
                assert!(matches!(t.visibility, Visibility::Public));
            }
            other => panic!("expected Tool, got {other:?}"),
        }
    }

    #[test]
    fn public_package_prefix_marks_public_package() {
        let file = parse_file_src(
            "\
public(package) type Receipt:
    ok: Bool
",
        );
        match &file.decls[0] {
            Decl::Type(t) => {
                assert!(matches!(t.visibility, Visibility::PublicPackage));
            }
            other => panic!("expected Type, got {other:?}"),
        }
    }

    #[test]
    fn pub_extern_c_agent_is_implicitly_public() {
        // FFI-exported agents are public by definition — external
        // callers exist by construction, so the visibility field
        // should reflect that without requiring a redundant `public`
        // keyword.
        let file = parse_file_src(
            "\
pub extern \"c\" agent greet(name: String) -> String:
    return name
",
        );
        match &file.decls[0] {
            Decl::Agent(a) => {
                assert!(a.extern_abi.is_some());
                assert!(matches!(a.visibility, Visibility::Public));
            }
            other => panic!("expected Agent, got {other:?}"),
        }
    }

    #[test]
    fn public_before_non_top_level_decl_errors() {
        // `public import` / `public effect` / `public extend` /
        // `public @annotation ... agent` are not accepted — only
        // type / tool / prompt / agent carry module-level
        // visibility today.
        let (_, errs) = parse_file_errs(r#"public import python "x" as x"#);
        assert!(!errs.is_empty(), "expected parse error");
    }

    // -------------------- types --------------------

    #[test]
    fn parses_type_decl() {
        let src = "\
type Ticket:
    order_id: String
    user_id: String
    message: String
";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Type(t) => {
                assert_eq!(t.name.name, "Ticket");
                assert_eq!(t.fields.len(), 3);
                assert_eq!(t.fields[0].name.name, "order_id");
            }
            other => panic!("expected Type, got {other:?}"),
        }
    }

    #[test]
    fn parses_result_and_option_type_refs() {
        let src = "\
agent load(id: String) -> Result<Option<Order>, String>:
    return fetch(id)
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        match &agent.return_ty {
            TypeRef::Generic { name, args, .. } => {
                assert_eq!(name.name, "Result");
                assert_eq!(args.len(), 2);
                assert!(matches!(
                    &args[0],
                    TypeRef::Generic { name, args, .. }
                    if name.name == "Option" && args.len() == 1
                ));
                assert!(matches!(
                    &args[1],
                    TypeRef::Named { name, .. } if name.name == "String"
                ));
            }
            other => panic!("expected generic Result return type, got {other:?}"),
        }
    }

    #[test]
    fn parses_weak_type_ref_with_effect_row() {
        let src = "\
agent watch(name: String) -> Weak<String, {tool_call, llm, human}>:
    return Weak::new(name)
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        match &agent.return_ty {
            TypeRef::Weak {
                inner,
                effects: Some(effects),
                ..
            } => {
                assert!(matches!(
                    inner.as_ref(),
                    TypeRef::Named { name, .. } if name.name == "String"
                ));
                assert!(effects.tool_call);
                assert!(effects.llm);
                assert!(!effects.approve);
                assert!(effects.human);
            }
            other => panic!("expected Weak return type, got {other:?}"),
        }
    }

    #[test]
    fn parses_weak_builtin_calls() {
        let e = parse("Weak::upgrade(Weak::new(name))");
        match e {
            Expr::Call { callee, args, .. } => {
                assert!(matches!(
                    callee.as_ref(),
                    Expr::Ident { name, .. } if name.name == "Weak::upgrade"
                ));
                assert_eq!(args.len(), 1);
                assert!(matches!(
                    &args[0],
                    Expr::Call { callee, .. }
                    if matches!(
                        callee.as_ref(),
                        Expr::Ident { name, .. } if name.name == "Weak::new"
                    )
                ));
            }
            other => panic!("expected Weak builtin call, got {other:?}"),
        }
    }

    // -------------------- tools --------------------

    #[test]
    fn parses_safe_tool() {
        let src = "tool get_order(id: String) -> Order";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Tool(t) => {
                assert_eq!(t.name.name, "get_order");
                assert_eq!(t.params.len(), 1);
                assert_eq!(t.params[0].name.name, "id");
                assert!(matches!(t.effect, Effect::Safe));
                assert!(matches!(
                    t.return_ty,
                    TypeRef::Named { ref name, .. } if name.name == "Order"
                ));
            }
            other => panic!("expected Tool, got {other:?}"),
        }
    }

    #[test]
    fn parses_dangerous_tool() {
        let src = "tool issue_refund(id: String, amount: Float) -> Receipt dangerous";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Tool(t) => {
                assert_eq!(t.params.len(), 2);
                assert!(matches!(t.effect, Effect::Dangerous));
            }
            other => panic!("expected Tool, got {other:?}"),
        }
    }

    #[test]
    fn parses_tool_with_no_params() {
        let file = parse_file_src("tool now() -> String");
        match &file.decls[0] {
            Decl::Tool(t) => assert_eq!(t.params.len(), 0),
            other => panic!("expected Tool, got {other:?}"),
        }
    }

    // -------------------- prompts --------------------

    #[test]
    fn parses_single_line_prompt() {
        let src = "\
prompt greet(name: String) -> String:
    \"Write a short, warm greeting to {name}.\"
";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Prompt(p) => {
                assert_eq!(p.name.name, "greet");
                assert_eq!(p.params.len(), 1);
                assert!(p.template.contains("greeting"));
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn parses_triple_quoted_prompt() {
        let src = "\
prompt decide(ticket: Ticket) -> Decision:
    \"\"\"
    Decide whether this ticket deserves a refund.
    Consider the order amount and the user's complaint.
    \"\"\"
";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Prompt(p) => {
                assert!(p.template.contains("refund"));
                assert!(p.template.contains("complaint"));
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    // -------------------- agents --------------------

    #[test]
    fn parses_agent_with_body() {
        let src = "\
agent hello(name: String) -> String:
    message = greet(name)
    return message
";
        let file = parse_file_src(src);
        match &file.decls[0] {
            Decl::Agent(a) => {
                assert_eq!(a.name.name, "hello");
                assert_eq!(a.params.len(), 1);
                assert_eq!(a.body.stmts.len(), 2);
                assert!(a.attributes.is_empty());
                assert!(a.constraints.is_empty());
            }
            other => panic!("expected Agent, got {other:?}"),
        }
    }

    #[test]
    fn parser_accepts_pub_extern_c_agent() {
        let src = "\
pub extern \"c\"
agent refund_bot(ticket_id: String, amount: Float) -> Bool:
    return true
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.extern_abi, Some(corvid_ast::ExternAbi::C));
    }

    #[test]
    fn parser_rejects_unknown_abi_string() {
        let src = "\
pub extern \"system\"
agent refund_bot() -> Bool:
    return true
";
        let tokens = lex(src).expect("lex");
        let (_file, errs) = parse_file(&tokens);
        assert!(
            !errs.is_empty(),
            "expected parse error for unsupported extern ABI"
        );
    }

    #[test]
    fn parser_preserves_extern_abi_on_ast() {
        let src = "\
@replayable
pub extern \"C\"
agent refund_bot(ticket_id: String) -> String:
    return ticket_id
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.extern_abi, Some(corvid_ast::ExternAbi::C));
        assert_eq!(agent.attributes.len(), 1);
    }

    // -------------------- Phase 21 slice inv-A: @replayable --------------------

    #[test]
    fn parses_agent_with_replayable_attribute() {
        let src = "\
@replayable
agent refund_flow(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        assert!(matches!(
            agent.attributes[0],
            corvid_ast::AgentAttribute::Replayable { .. }
        ));
        // @replayable is an attribute, not an effect constraint.
        assert!(agent.constraints.is_empty());
    }

    #[test]
    fn parses_agent_with_grounded_pure_attribute() {
        // Provenance Propagation slice 8 / D6: parse `@grounded_pure`
        // as an `AgentAttribute::GroundedPure` marker. The proof
        // obligation (no `UnwrapGrounded` reachable in the body) is
        // slice 9's work; here we only assert the front end produces
        // the right AST node.
        let src = "\
@grounded_pure
agent cite_only(ctx: Grounded<String>) -> Grounded<String>:
    return ctx
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        assert!(matches!(
            agent.attributes[0],
            corvid_ast::AgentAttribute::GroundedPure { .. }
        ));
        // `@grounded_pure` is an attribute, not an effect constraint.
        assert!(agent.constraints.is_empty());
    }

    #[test]
    fn parses_agent_with_grounded_pure_empty_parens() {
        let src = "\
@grounded_pure()
agent cite_only(ctx: Grounded<String>) -> Grounded<String>:
    return ctx
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        assert!(matches!(
            agent.attributes[0],
            corvid_ast::AgentAttribute::GroundedPure { .. }
        ));
    }

    #[test]
    fn grounded_pure_composes_with_other_attributes() {
        // Attributes are independent — `@grounded_pure` stacks with
        // `@deterministic` (and any other marker). The proof
        // obligations compose; the parser just collects them.
        let src = "\
@deterministic
@grounded_pure
agent cite_only(ctx: Grounded<String>) -> Grounded<String>:
    return ctx
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 2);
        assert!(corvid_ast::AgentAttribute::is_deterministic(
            &agent.attributes
        ));
        assert!(corvid_ast::AgentAttribute::is_grounded_pure(
            &agent.attributes
        ));
    }

    #[test]
    fn parses_agent_with_replayable_empty_parens() {
        let src = "\
@replayable()
agent refund_flow(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
    }

    #[test]
    fn parses_agent_with_replayable_and_effect_constraints() {
        // @replayable interleaves cleanly with @budget;
        // attributes go to .attributes, constraints to .constraints.
        let src = "\
@replayable
@budget($1.00)
agent refund_flow(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        // @budget($1.00) expands into one or more constraints
        // depending on the grammar; at minimum there's a cost
        // constraint.
        assert!(!agent.constraints.is_empty());
    }

    #[test]
    fn agent_without_replayable_has_no_attributes() {
        let src = "\
@budget($1.00)
agent refund_flow(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert!(agent.attributes.is_empty());
        assert!(!agent.constraints.is_empty());
    }

    // -------------------- Phase 21 slice inv-F: @deterministic --------------------

    #[test]
    fn parses_agent_with_deterministic_attribute() {
        let src = "\
@deterministic
agent pure(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        assert!(matches!(
            agent.attributes[0],
            corvid_ast::AgentAttribute::Deterministic { .. }
        ));
        assert!(agent.constraints.is_empty());
    }

    #[test]
    fn parses_agent_with_wrapping_attribute() {
        let src = "\
@wrapping
agent hash_step(n: Int) -> Int:
    return n * 1099511628211
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 1);
        assert!(matches!(
            agent.attributes[0],
            corvid_ast::AgentAttribute::Wrapping { .. }
        ));
        assert!(agent.constraints.is_empty());
    }

    #[test]
    fn parses_agent_with_both_attributes() {
        let src = "\
@replayable
@deterministic
agent pure(q: String) -> String:
    return q
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(a) => a,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.attributes.len(), 2);
        assert!(corvid_ast::AgentAttribute::is_replayable(&agent.attributes));
        assert!(corvid_ast::AgentAttribute::is_deterministic(&agent.attributes));
    }

    #[test]
    fn parses_eval_with_trace_assertions_and_statistical_modifier() {
        let src = "\
tool get_order(id: String) -> String
tool issue_refund(id: String) -> String dangerous

eval refund_process:
    order_id = \"ord_42\"
    result = get_order(order_id)
    assert called get_order before issue_refund
    assert approved IssueRefund
    assert cost < $0.50
    assert result == result with confidence 0.95 over 50 runs
";
        let file = parse_file_src(src);
        let eval = match &file.decls[2] {
            Decl::Eval(eval_decl) => eval_decl,
            other => panic!("expected Eval decl, got {other:?}"),
        };
        assert_eq!(eval.body.stmts.len(), 2);
        assert_eq!(eval.assertions.len(), 4);
        assert!(matches!(
            eval.assertions[0],
            corvid_ast::EvalAssert::Ordering { .. }
        ));
        assert!(matches!(
            eval.assertions[1],
            corvid_ast::EvalAssert::Approved { .. }
        ));
        assert!(matches!(eval.assertions[2], corvid_ast::EvalAssert::Cost { .. }));
        match &eval.assertions[3] {
            corvid_ast::EvalAssert::Value {
                confidence, runs, ..
            } => {
                assert_eq!(*confidence, Some(0.95));
                assert_eq!(*runs, Some(50));
            }
            other => panic!("expected value assertion, got {other:?}"),
        }
    }

    #[test]
    fn contextual_eval_keywords_remain_normal_identifiers_elsewhere() {
        let src = "\
agent keep_names() -> Int:
    called = 1
    approved = called
    return approved
";
        let (file, errors) = parse_file_errs(src);
        assert!(errors.is_empty(), "parse errors: {errors:?}");
        assert!(matches!(file.decls[0], Decl::Agent(_)));
    }

    #[test]
    fn parses_multi_dimensional_budget_constraints() {
        let src = "\
@budget($1.00, tokens: 10000, latency: 5s)
agent planner(query: String) -> String:
    return query
";
        let file = parse_file_src(src);
        let agent = match &file.decls[0] {
            Decl::Agent(agent) => agent,
            other => panic!("expected Agent, got {other:?}"),
        };
        assert_eq!(agent.constraints.len(), 3);
        assert_eq!(agent.constraints[0].dimension.name, "cost");
        assert_eq!(agent.constraints[1].dimension.name, "tokens");
        assert_eq!(agent.constraints[2].dimension.name, "latency_ms");
        assert_eq!(
            agent.constraints[2].value,
            Some(corvid_ast::DimensionValue::Number(5000.0))
        );
    }

    // -------------------- full refund_bot file --------------------

    #[test]
    fn parses_full_refund_bot_file() {
        let src = r#"
import python "anthropic" as anthropic

type Ticket:
    order_id: String
    user_id: String
    message: String

type Order:
    id: String
    amount: Float
    user_id: String

type Decision:
    should_refund: Bool
    reason: String

type Receipt:
    refund_id: String
    amount: Float

tool get_order(id: String) -> Order
tool issue_refund(id: String, amount: Float) -> Receipt dangerous

prompt decide_refund(ticket: Ticket, order: Order) -> Decision:
    """
    Decide whether this ticket deserves a refund.
    """

agent refund_bot(ticket: Ticket) -> Decision:
    order = get_order(ticket.order_id)
    decision = decide_refund(ticket, order)

    if decision.should_refund:
        approve IssueRefund(order.id, order.amount)
        issue_refund(order.id, order.amount)

    return decision
"#;
        let (file, errors) = parse_file_errs(src);
        assert!(errors.is_empty(), "parse errors: {errors:?}");

        // Expected structure:
        //   1 import
        //   4 types
        //   2 tools
        //   1 prompt
        //   1 agent
        assert_eq!(file.decls.len(), 9);

        let import_count = file.decls.iter().filter(|d| matches!(d, Decl::Import(_))).count();
        let type_count = file.decls.iter().filter(|d| matches!(d, Decl::Type(_))).count();
        let tool_count = file.decls.iter().filter(|d| matches!(d, Decl::Tool(_))).count();
        let prompt_count = file.decls.iter().filter(|d| matches!(d, Decl::Prompt(_))).count();
        let agent_count = file.decls.iter().filter(|d| matches!(d, Decl::Agent(_))).count();
        assert_eq!(import_count, 1);
        assert_eq!(type_count, 4);
        assert_eq!(tool_count, 2);
        assert_eq!(prompt_count, 1);
        assert_eq!(agent_count, 1);

        // Verify dangerous tool is marked, safe tool isn't.
        let tools: Vec<&ToolDecl> = file
            .decls
            .iter()
            .filter_map(|d| if let Decl::Tool(t) = d { Some(t) } else { None })
            .collect();
        assert!(tools.iter().any(|t| matches!(t.effect, Effect::Safe)));
        assert!(tools.iter().any(|t| matches!(t.effect, Effect::Dangerous)));

        // Verify the agent's body parses down to the expected shape.
        let agent: &AgentDecl = file
            .decls
            .iter()
            .find_map(|d| if let Decl::Agent(a) = d { Some(a) } else { None })
            .unwrap();
        assert_eq!(agent.name.name, "refund_bot");
        assert_eq!(agent.body.stmts.len(), 4);
        assert!(matches!(agent.body.stmts[0], Stmt::Let { .. }));
        assert!(matches!(agent.body.stmts[1], Stmt::Let { .. }));
        assert!(matches!(agent.body.stmts[2], Stmt::If { .. }));
        assert!(matches!(agent.body.stmts[3], Stmt::Return { .. }));
    }

    // -------------------- error recovery --------------------

    #[test]
    fn recovers_from_bad_tool_to_following_agent() {
        // Tool is missing `->`. Agent after should still parse.
        let src = "\
tool broken(x: String) Order
agent good(x: String) -> String:
    return x
";
        let (file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
        // We should still see the agent declaration in the recovered file.
        assert!(
            file.decls.iter().any(|d| matches!(d, Decl::Agent(_))),
            "expected agent after recovery"
        );
    }

    #[test]
    fn reports_error_on_unknown_top_level_token() {
        let (_file, errs) = parse_file_errs("xyz");
        assert!(!errs.is_empty());
        assert!(
            errs.iter()
                .any(|e| matches!(e.kind, ParseErrorKind::UnexpectedToken { .. }))
        );
    }

    #[test]
    fn reports_error_on_unknown_import_source() {
        let (_file, errs) = parse_file_errs(r#"import ruby "foo""#);
        assert!(!errs.is_empty());
    }

    // -----------------------------------------------------------------
    // `extend T:` block + visibility parsing
    // -----------------------------------------------------------------

    use corvid_ast::{ExtendDecl, ExtendMethodKind};

    fn first_extend(file: &File) -> &ExtendDecl {
        file.decls
            .iter()
            .find_map(|d| match d {
                Decl::Extend(e) => Some(e),
                _ => None,
            })
            .expect("expected an `extend` decl in the file")
    }

    #[test]
    fn parses_extend_with_one_agent_method() {
        let file = parse_file_src(
            "type Order:\n    amount: Int\n\nextend Order:\n    public agent total(o: Order) -> Int:\n        return o.amount\n",
        );
        let ext = first_extend(&file);
        assert_eq!(ext.type_name.name.as_str(), "Order");
        assert_eq!(ext.methods.len(), 1);
        let m = &ext.methods[0];
        assert_eq!(m.visibility, Visibility::Public);
        assert!(matches!(m.kind, ExtendMethodKind::Agent(_)));
        assert_eq!(m.name().name.as_str(), "total");
    }

    #[test]
    fn parses_extend_default_visibility_is_private() {
        let file = parse_file_src(
            "type Order:\n    amount: Int\n\nextend Order:\n    agent total(o: Order) -> Int:\n        return o.amount\n",
        );
        let ext = first_extend(&file);
        assert_eq!(ext.methods[0].visibility, Visibility::Private);
    }

    #[test]
    fn parses_extend_public_package_visibility() {
        let file = parse_file_src(
            "type Order:\n    amount: Int\n\nextend Order:\n    public(package) agent total(o: Order) -> Int:\n        return o.amount\n",
        );
        let ext = first_extend(&file);
        assert_eq!(ext.methods[0].visibility, Visibility::PublicPackage);
    }

    #[test]
    fn parses_extend_with_mixed_decl_kinds() {
        // The whole point of allowing methods to be any decl kind
        // — verify the parser accepts a mix of agent / prompt / tool
        // inside one `extend` block.
        let file = parse_file_src(
            "type Order:\n    amount: Int\n\nextend Order:\n    public agent total(o: Order) -> Int:\n        return o.amount\n    public prompt summarize(o: Order) -> String:\n        \"Summarize this order\"\n    public tool fetch_status(o: Order) -> Status dangerous\n",
        );
        let ext = first_extend(&file);
        assert_eq!(ext.methods.len(), 3);
        assert!(matches!(ext.methods[0].kind, ExtendMethodKind::Agent(_)));
        assert!(matches!(ext.methods[1].kind, ExtendMethodKind::Prompt(_)));
        assert!(matches!(ext.methods[2].kind, ExtendMethodKind::Tool(_)));
    }

    #[test]
    fn rejects_public_with_unknown_inner_keyword() {
        let (_file, errs) = parse_file_errs(
            "type Order:\n    amount: Int\n\nextend Order:\n    public(secret) agent total(o: Order) -> Int:\n        return o.amount\n",
        );
        assert!(
            !errs.is_empty(),
            "expected parse error for `public(secret)` — only `public(package)` is valid today"
        );
    }

    // -------------------- Phase 20h: `model` decls --------------------

    #[test]
    fn parses_minimal_model_decl() {
        let file = parse_file_src(
            "model haiku:\n    input_cost_per_million: $0.25\n    capability: basic\n",
        );
        assert_eq!(file.decls.len(), 1);
        match &file.decls[0] {
            Decl::Model(m) => {
                assert_eq!(m.name.name, "haiku");
                assert_eq!(m.fields.len(), 2);
                assert_eq!(m.fields[0].name.name, "input_cost_per_million");
                assert!(matches!(
                    m.fields[0].value,
                    corvid_ast::DimensionValue::Cost(_)
                ));
                assert_eq!(m.fields[1].name.name, "capability");
                assert!(matches!(
                    m.fields[1].value,
                    corvid_ast::DimensionValue::Name(ref s) if s == "basic"
                ));
            }
            other => panic!("expected Model, got {other:?}"),
        }
    }

    /// A provider's model id has dashes and dots, so a model field takes it
    /// quoted, read as the name it spells (embeddings E1).
    #[test]
    fn a_model_field_takes_a_quoted_name() {
        let file = parse_file_src("model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 1536\n");
        let Decl::Model(m) = &file.decls[0] else { panic!("expected Model") };
        assert!(matches!(m.fields[1].value, corvid_ast::DimensionValue::Name(ref s) if s == "text-embedding-3-small"));
        assert!(matches!(m.fields[0].value, corvid_ast::DimensionValue::Name(ref s) if s == "openai"));
        assert!(matches!(m.fields[2].value, corvid_ast::DimensionValue::Number(n) if n == 1536.0));
    }

    #[test]
    fn parses_model_with_mixed_value_types() {
        let file = parse_file_src(
            "model opus:\n    input_cost_per_million: $15\n    capability: expert\n    max_context: 200000\n    streaming: true\n",
        );
        let m = match &file.decls[0] {
            Decl::Model(m) => m,
            other => panic!("expected Model, got {other:?}"),
        };
        assert_eq!(m.fields.len(), 4);
        // Bool value parses.
        assert!(
            m.fields
                .iter()
                .any(|f| f.name.name == "streaming"
                    && matches!(f.value, corvid_ast::DimensionValue::Bool(true)))
        );
        // Number value parses (200000 without duration suffix).
        assert!(m.fields.iter().any(|f| f.name.name == "max_context"
            && matches!(f.value, corvid_ast::DimensionValue::Number(n) if (n - 200000.0).abs() < 1e-6)));
    }

    #[test]
    fn parses_multiple_model_decls_in_one_file() {
        let file = parse_file_src(
            "model haiku:\n    capability: basic\n\nmodel opus:\n    capability: expert\n",
        );
        assert_eq!(file.decls.len(), 2);
        assert!(file
            .decls
            .iter()
            .all(|d| matches!(d, Decl::Model(_))));
    }

    #[test]
    fn parses_session_and_memory_store_decls() {
        let file = parse_file_src(
            "session Conversation:\n    user_id: String\n    cart: List<String>\n    policy retention: ttl_24h\n\nmemory Profile:\n    facts: Grounded<String>\n    policy approval_required: true\n",
        );
        assert_eq!(file.decls.len(), 2);
        match &file.decls[0] {
            Decl::Store(store) => {
                assert_eq!(store.kind, corvid_ast::StoreKind::Session);
                assert_eq!(store.name.name, "Conversation");
                assert_eq!(store.fields.len(), 2);
                assert_eq!(store.policies.len(), 1);
            }
            other => panic!("expected session store, got {other:?}"),
        }
        match &file.decls[1] {
            Decl::Store(store) => {
                assert_eq!(store.kind, corvid_ast::StoreKind::Memory);
                assert_eq!(store.name.name, "Profile");
                assert_eq!(store.fields.len(), 1);
                assert_eq!(store.policies.len(), 1);
            }
            other => panic!("expected memory store, got {other:?}"),
        }
    }

    #[test]
    fn rejects_model_decl_without_block() {
        let (_file, errs) = parse_file_errs("model haiku:\n");
        assert!(
            !errs.is_empty(),
            "expected parse error — `model` requires at least one field in the indented block"
        );
    }

    #[test]
    fn rejects_model_field_without_value() {
        let (_file, errs) = parse_file_errs(
            "model haiku:\n    capability:\n",
        );
        assert!(
            !errs.is_empty(),
            "expected parse error — field without a value should be rejected"
        );
    }

    // -------------------- Phase 20h: `requires:` on prompts --------------------

    #[test]
    fn parses_prompt_with_requires_clause() {
        let file = parse_file_src(
            "prompt classify(t: String) -> String:\n    requires: basic\n    \"Classify {t}\"\n",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => {
                let req = p.capability_required.as_ref().expect("requires clause");
                assert_eq!(req.name, "basic");
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn parses_prompt_with_requires_and_stream_settings_in_either_order() {
        // `requires:` must appear before `with ...` per the grammar.
        let file = parse_file_src(
            "prompt generate(ctx: String) -> String:\n    requires: expert\n    with max_tokens 500\n    \"Generate {ctx}\"\n",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => {
                assert_eq!(p.capability_required.as_ref().unwrap().name, "expert");
                assert_eq!(p.stream.max_tokens, Some(500));
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn prompt_without_requires_defaults_to_none() {
        let file = parse_file_src(
            "prompt classify(t: String) -> String:\n    \"Classify {t}\"\n",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => assert!(p.capability_required.is_none()),
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn parses_test_with_value_and_trace_assertions() {
        let src = "\
tool get_order(id: String) -> String

test refund_contract:
    order = get_order(\"ord_42\")
    assert called get_order
    assert_snapshot order
    assert order == \"ord_42\"

test refund_trace from_trace \"traces/refund.jsonl\":
    assert called get_order
";
        let file = parse_file_src(src);
        let test = match &file.decls[1] {
            Decl::Test(test_decl) => test_decl,
            other => panic!("expected Test decl, got {other:?}"),
        };
        assert_eq!(test.body.stmts.len(), 1);
        assert_eq!(test.assertions.len(), 3);
        assert!(matches!(
            test.assertions[0],
            corvid_ast::EvalAssert::Called { .. }
        ));
        assert!(matches!(
            test.assertions[1],
            corvid_ast::EvalAssert::Snapshot { .. }
        ));
        assert!(matches!(
            test.assertions[2],
            corvid_ast::EvalAssert::Value { .. }
        ));
        let trace_test = match &file.decls[2] {
            Decl::Test(test_decl) => test_decl,
            other => panic!("expected Test decl, got {other:?}"),
        };
        assert_eq!(
            trace_test.trace_fixture.as_deref(),
            Some("traces/refund.jsonl")
        );
    }

    #[test]
    fn parses_fixture_decl() {
        let file = parse_file_src(
            r#"
fixture sample_id(prefix: String) -> String:
    return prefix
"#,
        );
        match &file.decls[0] {
            Decl::Fixture(fixture) => {
                assert_eq!(fixture.name.name, "sample_id");
                assert_eq!(fixture.params.len(), 1);
                assert!(matches!(fixture.return_ty, TypeRef::Named { .. }));
                assert_eq!(fixture.body.stmts.len(), 1);
            }
            other => panic!("expected Fixture, got {other:?}"),
        }
    }

    #[test]
    fn parses_mock_decl_with_effect_row() {
        let file = parse_file_src(
            r#"
mock lookup(id: String) -> String uses retrieval:
    return id
"#,
        );
        match &file.decls[0] {
            Decl::Mock(mock) => {
                assert_eq!(mock.target.name, "lookup");
                assert_eq!(mock.params.len(), 1);
                assert_eq!(mock.effect_row.effects.len(), 1);
                assert_eq!(mock.effect_row.effects[0].name.name, "retrieval");
                assert_eq!(mock.body.stmts.len(), 1);
            }
            other => panic!("expected Mock, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_file_import_use_list_with_alias() {
        let file = parse_file_src(r#"import "./policy" use Review, Receipt as ReviewReceipt"#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert_eq!(i.module, "./policy");
                assert_eq!(i.use_items.len(), 2);
                assert_eq!(i.use_items[0].name.name, "Review");
                assert!(i.use_items[0].alias.is_none());
                assert_eq!(i.use_items[1].name.name, "Receipt");
                assert_eq!(
                    i.use_items[1].alias.as_ref().map(|alias| alias.name.as_str()),
                    Some("ReviewReceipt")
                );
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_import_requires_deterministic_with_alias() {
        let file = parse_file_src(r#"import "./policy" requires @deterministic as p"#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert_eq!(i.module, "./policy");
                assert_eq!(i.alias.as_ref().map(|alias| alias.name.as_str()), Some("p"));
                assert_eq!(i.required_attributes.len(), 1);
                assert!(matches!(
                    i.required_attributes[0],
                    corvid_ast::AgentAttribute::Deterministic { .. }
                ));
                assert!(i.required_constraints.is_empty());
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_import_requires_budget_with_use_list() {
        let file = parse_file_src(r#"import "./policy" requires @budget($0.50) use Review"#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                assert!(i.required_attributes.is_empty());
                assert!(!i.required_constraints.is_empty());
                assert_eq!(i.use_items.len(), 1);
                assert_eq!(i.use_items[0].name.name, "Review");
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_import_hash_pin_before_alias() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let file = parse_file_src(&format!(r#"import "./policy" hash:sha256:{digest} as p"#));
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::Corvid));
                let pin = i.content_hash.as_ref().expect("hash pin");
                assert_eq!(pin.algorithm, "sha256");
                assert_eq!(pin.hex, digest);
                assert_eq!(i.alias.as_ref().map(|alias| alias.name.as_str()), Some("p"));
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn parses_corvid_import_hash_pin_with_requires_and_use_list() {
        let digest = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";
        let file = parse_file_src(&format!(
            r#"import "./policy" requires @deterministic hash:sha256:{digest} use Review"#
        ));
        match &file.decls[0] {
            Decl::Import(i) => {
                assert_eq!(i.required_attributes.len(), 1);
                assert_eq!(i.content_hash.as_ref().map(|pin| pin.hex.as_str()), Some(digest));
                assert_eq!(i.use_items.len(), 1);
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn rejects_short_corvid_import_hash_pin() {
        let (_file, errs) = parse_file_errs(r#"import "./policy" hash:sha256:abc as p"#);
        assert!(!errs.is_empty(), "expected short hash to fail");
    }

    #[test]
    fn rejects_hash_pin_on_python_import() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let (_file, errs) = parse_file_errs(&format!(
            r#"import python "anthropic" hash:sha256:{digest} as anthropic"#
        ));
        assert!(!errs.is_empty(), "expected non-Corvid hash pin to fail");
    }

    #[test]
    fn parses_remote_corvid_import_only_with_hash_pin() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let file = parse_file_src(&format!(
            r#"import "https://example.com/policy.cor" hash:sha256:{digest} as policy"#
        ));
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::RemoteCorvid));
                assert_eq!(i.module, "https://example.com/policy.cor");
                assert_eq!(i.content_hash.as_ref().map(|pin| pin.hex.as_str()), Some(digest));
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unpinned_remote_corvid_import() {
        let (_file, errs) =
            parse_file_errs(r#"import "https://example.com/policy.cor" as policy"#);
        assert!(!errs.is_empty(), "remote imports must be hash-pinned");
    }

    #[test]
    fn parses_package_corvid_import_without_inline_hash() {
        let file = parse_file_src(r#"import "corvid://@anthropic/safety-baseline/v2.3" as safety"#);
        match &file.decls[0] {
            Decl::Import(i) => {
                assert!(matches!(i.source, ImportSource::PackageCorvid));
                assert_eq!(i.module, "corvid://@anthropic/safety-baseline/v2.3");
                assert!(i.content_hash.is_none());
            }
            other => panic!("expected import, got {other:?}"),
        }
    }

    #[test]
    fn rejects_inline_hash_on_package_corvid_import() {
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let (_file, errs) = parse_file_errs(&format!(
            r#"import "corvid://@anthropic/safety-baseline/v2.3" hash:sha256:{digest} as safety"#
        ));
        assert!(
            !errs.is_empty(),
            "package imports must get hashes from Corvid.lock"
        );
    }

    #[test]
    fn parses_public_annotated_agent() {
        let file = parse_file_src(
            "\
public @deterministic
agent safe() -> Bool:
    return true
",
        );
        match &file.decls[0] {
            Decl::Agent(agent) => {
                assert!(matches!(agent.visibility, corvid_ast::Visibility::Public));
                assert_eq!(agent.attributes.len(), 1);
                assert!(matches!(
                    agent.attributes[0],
                    corvid_ast::AgentAttribute::Deterministic { .. }
                ));
            }
            other => panic!("expected agent, got {other:?}"),
        }
    }

    #[test]
    fn parses_prompt_with_output_format_clause() {
        let file = parse_file_src(
            "prompt classify(t: String) -> String:\n    output_format: strict_json\n    \"Classify {t}\"\n",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => {
                assert_eq!(
                    p.output_format_required.as_ref().unwrap().name,
                    "strict_json"
                );
            }
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn parses_prompt_with_cites_strictly_clause() {
        let file = parse_file_src(
            "prompt answer(ctx: Grounded<String>) -> Grounded<String>:\n    cites ctx strictly\n    \"Answer from {ctx}\"\n",
        );
        match &file.decls[0] {
            Decl::Prompt(p) => assert_eq!(p.cites_strictly.as_deref(), Some("ctx")),
            other => panic!("expected Prompt, got {other:?}"),
        }
    }

    #[test]
    fn rejects_requires_without_value() {
        let (_file, errs) = parse_file_errs(
            "prompt classify(t: String) -> String:\n    requires:\n    \"Classify {t}\"\n",
        );
        assert!(!errs.is_empty());
    }

    // -------------------- Phase 20h: `route:` on prompts --------------------

    #[test]
    fn parses_prompt_with_route_block() {
        let src = "\
model fast_model:
    capability: basic

model slow_model:
    capability: expert

prompt answer(question: String) -> String:
    route:
        length(question) > 1000 -> slow_model
        _ -> fast_model
    \"Answer {question}\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .expect("prompt");
        let rt = p.route.as_ref().expect("route block");
        assert_eq!(rt.arms.len(), 2);
        assert!(matches!(
            rt.arms[0].pattern,
            corvid_ast::RoutePattern::Guard(_)
        ));
        assert!(matches!(
            rt.arms[1].pattern,
            corvid_ast::RoutePattern::Wildcard { .. }
        ));
        assert_eq!(rt.arms[0].model.name, "slow_model");
        assert_eq!(rt.arms[1].model.name, "fast_model");
    }

    #[test]
    fn parses_route_with_requires_above_it() {
        // Grammar is requires -> route -> with -> template.
        let src = "\
model m1:
    capability: basic

prompt answer(q: String) -> String:
    requires: basic
    route:
        _ -> m1
    \"Answer\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        assert_eq!(p.capability_required.as_ref().unwrap().name, "basic");
        assert_eq!(p.route.as_ref().unwrap().arms.len(), 1);
    }

    #[test]
    fn rejects_empty_route_block() {
        let src = "\
model m1:
    capability: basic

prompt answer(q: String) -> String:
    route:
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(
            !errs.is_empty(),
            "empty `route:` block must fail to parse"
        );
    }

    #[test]
    fn rejects_arm_missing_arrow() {
        let src = "\
model m1:
    capability: basic

prompt answer(q: String) -> String:
    route:
        _ m1
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    // -------------------- Phase 20h slice D: model fields for
    // jurisdiction / compliance / privacy_tier parse cleanly

    // -------------------- Phase 20h slice E: `progressive:` --------------------

    #[test]
    fn parses_progressive_chain_with_two_stages() {
        let src = "\
model cheap:
    capability: basic

model expensive:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        cheap below 0.95
        expensive
    \"Classify\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let chain = p.progressive.as_ref().expect("progressive block");
        assert_eq!(chain.stages.len(), 2);
        assert_eq!(chain.stages[0].model.name, "cheap");
        assert_eq!(chain.stages[0].threshold, Some(0.95));
        assert_eq!(chain.stages[1].model.name, "expensive");
        assert_eq!(chain.stages[1].threshold, None);
    }

    #[test]
    fn parses_progressive_chain_with_three_stages() {
        let src = "\
model a:
    capability: basic

model b:
    capability: standard

model c:
    capability: expert

prompt classify(q: String) -> String:
    progressive:
        a below 0.90
        b below 0.98
        c
    \"Classify\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let chain = p.progressive.as_ref().unwrap();
        assert_eq!(chain.stages.len(), 3);
        assert_eq!(chain.stages[2].threshold, None);
    }

    #[test]
    fn rejects_progressive_with_single_stage() {
        let src = "\
model only:
    capability: basic

prompt classify(q: String) -> String:
    progressive:
        only
    \"Classify\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(
            !errs.is_empty(),
            "progressive with <2 stages must fail to parse"
        );
    }

    #[test]
    fn rejects_progressive_last_stage_with_threshold() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt classify(q: String) -> String:
    progressive:
        a below 0.90
        b below 0.99
    \"Classify\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(
            !errs.is_empty(),
            "last stage must be a terminal fallback without `below`"
        );
    }

    #[test]
    fn rejects_progressive_non_last_stage_without_threshold() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt classify(q: String) -> String:
    progressive:
        a
        b
    \"Classify\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(
            !errs.is_empty(),
            "non-terminal stages must declare `below <threshold>`"
        );
    }

    // -------------------- Phase 20h slice I: `rollout` --------------------

    #[test]
    fn parses_basic_rollout() {
        let src = "\
model opus_v1:
    capability: expert

model opus_v2:
    capability: expert

prompt summarize(doc: String) -> String:
    rollout 10% opus_v2, else opus_v1
    \"Summarize\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let spec = p.rollout.as_ref().expect("rollout");
        assert!((spec.variant_percent - 10.0).abs() < 1e-9);
        assert_eq!(spec.variant.name, "opus_v2");
        assert_eq!(spec.baseline.name, "opus_v1");
    }

    #[test]
    fn parses_rollout_with_fractional_percent() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt p(q: String) -> String:
    rollout 2.5% a, else b
    \"X\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        assert!((p.rollout.as_ref().unwrap().variant_percent - 2.5).abs() < 1e-9);
    }

    #[test]
    fn rejects_rollout_without_percent_sign() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt p(q: String) -> String:
    rollout 10 a, else b
    \"X\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_rollout_without_else_clause() {
        let src = "\
model a:
    capability: basic

prompt p(q: String) -> String:
    rollout 10% a
    \"X\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    // -------------------- Phase 20h slice F: `ensemble` --------------------

    #[test]
    fn parses_basic_ensemble_majority() {
        let src = "\
model haiku:
    capability: basic

model sonnet:
    capability: standard

model opus:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [haiku, sonnet, opus] vote majority
    \"Answer {q}\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let spec = p.ensemble.as_ref().expect("ensemble");
        assert_eq!(spec.models.len(), 3);
        assert_eq!(spec.models[0].name, "haiku");
        assert_eq!(spec.models[1].name, "sonnet");
        assert_eq!(spec.models[2].name, "opus");
        assert_eq!(spec.vote, corvid_ast::VoteStrategy::Majority);
    }

    #[test]
    fn parses_ensemble_with_two_models_minimum() {
        let src = "\
model a:
    capability: basic

model b:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [a, b] vote majority
    \"Answer\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        assert_eq!(p.ensemble.as_ref().unwrap().models.len(), 2);
    }

    #[test]
    fn parses_weighted_ensemble_with_disagreement_escalation() {
        let src = "\
model a:
    capability: basic

model b:
    capability: standard

model judge:
    capability: expert

prompt answer(q: String) -> String:
    ensemble [a, b] vote majority weighted_by accuracy_history on disagreement escalate_to judge
    \"Answer\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let spec = p.ensemble.as_ref().expect("ensemble");
        assert_eq!(
            spec.weighting,
            Some(corvid_ast::EnsembleWeighting::AccuracyHistory)
        );
        assert_eq!(
            spec.disagreement_escalation.as_ref().unwrap().name,
            "judge"
        );
    }

    #[test]
    fn rejects_ensemble_with_single_model() {
        let src = "\
model only:
    capability: basic

prompt answer(q: String) -> String:
    ensemble [only] vote majority
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_ensemble_without_vote_strategy() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt answer(q: String) -> String:
    ensemble [a, b]
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_unknown_vote_strategy() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt answer(q: String) -> String:
    ensemble [a, b] vote plurality
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    // -------------------- Phase 20h slice G: `adversarial:` --------------------

    #[test]
    fn parses_basic_adversarial_block() {
        let src = "\
model haiku:
    capability: basic

model sonnet:
    capability: standard

model opus:
    capability: expert

prompt verify(q: String) -> String:
    adversarial:
        propose: opus
        challenge: sonnet
        adjudicate: opus
    \"Answer\"
";
        let file = parse_file_src(src);
        let p = file
            .decls
            .iter()
            .find_map(|d| match d {
                Decl::Prompt(p) => Some(p),
                _ => None,
            })
            .unwrap();
        let spec = p.adversarial.as_ref().expect("adversarial");
        assert_eq!(spec.proposer.name, "opus");
        assert_eq!(spec.challenger.name, "sonnet");
        assert_eq!(spec.adjudicator.name, "opus");
    }

    #[test]
    fn rejects_adversarial_missing_stage() {
        let src = "\
model a:
    capability: basic

model b:
    capability: expert

prompt verify(q: String) -> String:
    adversarial:
        propose: a
        challenge: b
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_adversarial_stages_out_of_order() {
        let src = "\
model a:
    capability: basic

model b:
    capability: expert

model c:
    capability: expert

prompt verify(q: String) -> String:
    adversarial:
        challenge: b
        propose: a
        adjudicate: c
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(
            !errs.is_empty(),
            "stages must appear in canonical order: propose, challenge, adjudicate"
        );
    }

    #[test]
    fn rejects_adversarial_combined_with_ensemble() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

model c:
    capability: basic

prompt verify(q: String) -> String:
    ensemble [a, b] vote majority
    adversarial:
        propose: a
        challenge: b
        adjudicate: c
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_ensemble_combined_with_route() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt answer(q: String) -> String:
    route:
        _ -> a
    ensemble [a, b] vote majority
    \"Answer\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_rollout_combined_with_route() {
        let src = "\
model a:
    capability: basic

model b:
    capability: basic

prompt p(q: String) -> String:
    route:
        _ -> a
    rollout 10% b, else a
    \"X\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn rejects_route_and_progressive_on_same_prompt() {
        let src = "\
model a:
    capability: basic

model b:
    capability: expert

prompt classify(q: String) -> String:
    route:
        _ -> a
    progressive:
        a below 0.95
        b
    \"Classify\"
";
        let (_file, errs) = parse_file_errs(src);
        assert!(!errs.is_empty());
    }

    #[test]
    fn parses_model_with_regulatory_fields() {
        let file = parse_file_src(
            "model claude_hipaa:\n    jurisdiction: us_hipaa_bva\n    compliance: hipaa\n    privacy_tier: strict\n    capability: expert\n",
        );
        let m = match &file.decls[0] {
            Decl::Model(m) => m,
            other => panic!("expected Model, got {other:?}"),
        };
        let field_by = |name: &str| -> &corvid_ast::DimensionValue {
            &m.fields
                .iter()
                .find(|f| f.name.name == name)
                .unwrap()
                .value
        };
        assert!(matches!(
            field_by("jurisdiction"),
            corvid_ast::DimensionValue::Name(n) if n == "us_hipaa_bva"
        ));
        assert!(matches!(
            field_by("compliance"),
            corvid_ast::DimensionValue::Name(n) if n == "hipaa"
        ));
        assert!(matches!(
            field_by("privacy_tier"),
            corvid_ast::DimensionValue::Name(n) if n == "strict"
        ));
    }

    // -------------------- replay expression (21-inv-E-1) --------------------

    #[test]
    fn replay_minimal_form_parses_with_only_else_arm() {
        let src = "replay \"refund-run.jsonl\":\n    else nothing\n";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        match expr {
            Expr::Replay {
                arms, else_body, ..
            } => {
                assert!(arms.is_empty(), "expected no `when` arms, got {arms:?}");
                assert!(matches!(
                    *else_body,
                    Expr::Literal { value: Literal::Nothing, .. }
                ));
            }
            other => panic!("expected Expr::Replay, got {other:?}"),
        }
    }

    #[test]
    fn replay_when_llm_arm_parses() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") -> \"refund\"
    else \"unknown\"
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        assert_eq!(arms.len(), 1);
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Llm { prompt, .. } => {
                assert_eq!(prompt, "classify");
            }
            other => panic!("expected Llm pattern, got {other:?}"),
        }
        assert!(matches!(
            &arms[0].body,
            Expr::Literal { value: Literal::String(s), .. } if s == "refund"
        ));
    }

    #[test]
    fn replay_tool_arm_with_wildcard_parses() {
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", _) -> \"fixture\"
    else \"unknown\"
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        assert_eq!(arms.len(), 1);
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Tool { tool, arg, .. } => {
                assert_eq!(tool, "get_order");
                assert!(matches!(arg, corvid_ast::ToolArgPattern::Wildcard { .. }));
            }
            other => panic!("expected Tool pattern, got {other:?}"),
        }
    }

    #[test]
    fn replay_tool_arm_with_string_arg_parses() {
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", \"ticket-42\") -> \"fixture\"
    else \"unknown\"
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Tool { arg, .. } => match arg {
                corvid_ast::ToolArgPattern::StringLit { value, .. } => {
                    assert_eq!(value, "ticket-42");
                }
                other => panic!("expected StringLit arg, got {other:?}"),
            },
            other => panic!("expected Tool pattern, got {other:?}"),
        }
    }

    #[test]
    fn replay_approve_arm_parses() {
        let src = "\
replay \"t.jsonl\":
    when approve(\"IssueRefund\") -> true
    else false
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Approve { label, .. } => {
                assert_eq!(label, "IssueRefund");
            }
            other => panic!("expected Approve pattern, got {other:?}"),
        }
    }

    #[test]
    fn replay_with_multiple_when_arms_and_else_parses_in_order() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") -> \"refund\"
    when tool(\"get_order\", _) -> \"fixture\"
    when approve(\"IssueRefund\") -> true
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        assert_eq!(arms.len(), 3);
        assert!(matches!(
            &arms[0].pattern,
            corvid_ast::ReplayPattern::Llm { .. }
        ));
        assert!(matches!(
            &arms[1].pattern,
            corvid_ast::ReplayPattern::Tool { .. }
        ));
        assert!(matches!(
            &arms[2].pattern,
            corvid_ast::ReplayPattern::Approve { .. }
        ));
    }

    #[test]
    fn replay_missing_else_arm_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") -> \"refund\"
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(msg.contains("else"), "got: {msg}");
    }

    #[test]
    fn replay_with_two_else_arms_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    else \"first\"
    else \"second\"
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(msg.contains("`else`") || msg.contains("else"), "got: {msg}");
    }

    #[test]
    fn replay_when_after_else_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    else \"fallback\"
    when llm(\"classify\") -> \"refund\"
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(msg.contains("final") || msg.contains("else"), "got: {msg}");
    }

    #[test]
    fn replay_unknown_event_kind_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    when log(\"classify\") -> \"refund\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(
            msg.contains("llm") && msg.contains("tool") && msg.contains("approve"),
            "expected listing of valid event kinds, got: {msg}"
        );
    }

    #[test]
    fn replay_missing_arrow_after_pattern_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") \"refund\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(msg.contains("->") || msg.contains("Arrow"), "got: {msg}");
    }

    #[test]
    fn replay_tool_arg_must_be_wildcard_or_string() {
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", 42) -> \"fixture\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(
            msg.contains("wildcard") || msg.contains("string literal") || msg.contains("identifier"),
            "got: {msg}"
        );
    }

    // -------------------- replay arm captures (21-inv-E-2a) --------------------

    #[test]
    fn replay_llm_arm_with_as_capture_parses() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") as result -> \"fixture\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        assert_eq!(arms.len(), 1);
        let capture = arms[0]
            .capture
            .as_ref()
            .expect("expected `as result` capture");
        assert_eq!(capture.name, "result");
    }

    #[test]
    fn replay_approve_arm_with_as_capture_parses() {
        let src = "\
replay \"t.jsonl\":
    when approve(\"IssueRefund\") as verdict -> false
    else true
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        let capture = arms[0]
            .capture
            .as_ref()
            .expect("expected `as verdict` capture");
        assert_eq!(capture.name, "verdict");
    }

    #[test]
    fn replay_tool_arg_identifier_is_a_capture_not_a_wildcard() {
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", ticket_id) -> \"fixture\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Tool { arg, .. } => match arg {
                corvid_ast::ToolArgPattern::Capture { name, .. } => {
                    assert_eq!(name.name, "ticket_id");
                }
                other => panic!("expected Capture, got {other:?}"),
            },
            other => panic!("expected Tool pattern, got {other:?}"),
        }
    }

    #[test]
    fn replay_tool_arg_underscore_still_parses_as_wildcard_not_capture() {
        // Regression: `_` is an Ident token but must remain
        // Wildcard, never Capture("_").
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", _) -> \"fixture\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Tool { arg, .. } => {
                assert!(
                    matches!(arg, corvid_ast::ToolArgPattern::Wildcard { .. }),
                    "expected Wildcard, got {arg:?}"
                );
            }
            other => panic!("expected Tool pattern, got {other:?}"),
        }
    }

    #[test]
    fn replay_arm_without_as_keeps_capture_none() {
        // Regression on the E-1 shape: no `as` tail → no capture.
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") -> \"refund\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        assert!(arms[0].capture.is_none());
    }

    #[test]
    fn replay_as_without_identifier_is_rejected() {
        let src = "\
replay \"t.jsonl\":
    when llm(\"classify\") as -> \"refund\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let err = parse_expr(&tokens).expect_err("expected parse error");
        let msg = err.to_string();
        assert!(msg.ends_with("found `->`, expected a name"), "got: {msg}");
    }

    /// A token is named as the source spells it, never by the parser's
    /// own name for it, and a keyword where a name goes says to choose
    /// another name.
    #[test]
    fn an_unexpected_token_is_named_as_it_is_written() {
        let message = |src: &str| {
            let tokens = lex(src).expect("lex failed");
            let (_, errors) = parse_file(&tokens);
            errors.first().map(|e| e.kind.to_string()).unwrap_or_default()
        };
        assert_eq!(
            message("type Roles:
    agent: String
"),
            "`agent` is a word the language keeps for itself, so it cannot be a name here"
        );
        assert_eq!(message("agent 7() -> Int:
    return 1
"), "found the number `7`, expected a name");
        assert_eq!(message("agent main() -> Int
    return 1
"), "found the end of the line, expected `:` after agent signature");
        let all: Vec<String> = ["type T:
    if: Int
", "agent main() -> Int:
    return (1 +
", "agent main(a b) -> Int:
    return 1
"]
            .iter()
            .map(|src| message(src))
            .collect();
        for said in &all {
            assert!(!said.contains("Kw") && !said.contains("LParen") && !said.contains("Newline") && !said.contains("Dedent"), "{said}");
        }
    }

    /// One mistake inside a declaration is one error: the rest of that
    /// declaration is skipped by its indentation, and the declarations
    /// after it are read as usual. A word that can start a declaration
    /// (`agent`, `@`) inside the broken one does not restart parsing
    /// there, and a declaration that starts with a contextual word
    /// (`traces`) is not skipped.
    #[test]
    fn a_broken_declaration_is_one_error_and_the_rest_is_read() {
        let src = "type Roles:
    agent: String
    manager: String
    tool: String

traces: none

type Kept:
    name: String

agent main() -> Int:
    return 1
";
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        let said: Vec<String> = errors.iter().map(|e| e.kind.to_string()).collect();
        // Two mistakes, two errors, and no others.
        assert_eq!(
            said,
            [
                "`agent` is a word the language keeps for itself, so it cannot be a name here",
                "`tool` is a word the language keeps for itself, so it cannot be a name here"
            ]
        );
        let kinds: Vec<&str> = file
            .decls
            .iter()
            .map(|decl| match decl {
                Decl::Traces(_) => "traces",
                Decl::Type(_) => "type",
                Decl::Agent(_) => "agent",
                _ => "other",
            })
            .collect();
        // The broken type is kept with its good field; nothing after it is lost.
        assert_eq!(kinds, ["type", "traces", "type", "agent"]);
    }

    /// A role that does not parse is one error. The identity block is
    /// still declared with its other roles, and what follows it is read,
    /// so nothing reports the block as missing.
    #[test]
    fn a_bad_role_keeps_the_identity_block() {
        let src = "identity staff:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"helpdesk\")
    roles:
        agent: \"tickets.use\"
        manager: \"approvals.decide\"

traces: none
";
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        let said: Vec<String> = errors.iter().map(|e| e.kind.to_string()).collect();
        assert_eq!(said, ["`agent` is a word the language keeps for itself, so it cannot be a name here"]);
        let identity = file.decls.iter().find_map(|decl| match decl {
            Decl::Identity(identity) => Some(identity),
            _ => None,
        });
        let roles: Vec<&str> = identity.expect("the identity block is declared").roles.iter().map(|role| role.name.as_str()).collect();
        // The role is read under the word written, so a use of it is known.
        assert_eq!(roles, ["agent", "manager"]);
        assert!(file.decls.iter().any(|decl| matches!(decl, Decl::Traces(_))));
    }

    /// Every word the lexer reads as a keyword, written where a field's
    /// name goes, is one error that names the word and offers a name that
    /// is not itself reserved. The field is read under the word written,
    /// so the type keeps both fields and nothing follows from the mistake.
    #[test]
    fn every_reserved_word_as_a_field_name_is_one_error_and_the_field_is_read() {
        for word in TokKind::KEYWORDS {
            let src = format!("type Roles:\n    {word}: String\n    manager: String\n");
            let tokens = lex(&src).expect("lex failed");
            let (file, errors) = parse_file(&tokens);
            assert_eq!(errors.len(), 1, "`{word}`: {errors:#?}");
            assert_eq!(errors[0].kind, ParseErrorKind::ReservedWordAsName { word }, "`{word}`");
            assert_eq!(&src[errors[0].span.start..errors[0].span.end], *word);
            assert_eq!(
                errors[0].kind.to_string(),
                format!("`{word}` is a word the language keeps for itself, so it cannot be a name here")
            );
            let offered = crate::errors::name_in_place_of(word);
            assert!(TokKind::keyword_from(&offered).is_none(), "`{offered}` is offered for `{word}` and is reserved");
            assert!(offered.contains(word), "`{offered}` is made from `{word}`");
            let hint = errors[0].kind.hint().expect("a reserved word as a name has a hint");
            assert_eq!(hint, format!("use another name, such as `{offered}`: write `{offered}` here and wherever this name is used"));
            let Some(Decl::Type(roles)) = file.decls.first() else { panic!("`{word}`: the type is declared") };
            let fields: Vec<&str> = roles.fields.iter().map(|field| field.name.name.as_str()).collect();
            assert_eq!(fields, [*word, "manager"], "`{word}`");
        }
    }

    /// A reserved word as a parameter's name, as a local's name and where
    /// the name is read: one error at each place, and the agent is read
    /// whole, so its body is checked and its other names are known.
    #[test]
    fn a_reserved_word_as_a_parameter_and_a_local_is_read_as_the_name() {
        let src = "agent lend(tool: String, borrower: String) -> String:\n    propose = tool + borrower\n    return propose.trim()\n";
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        let words: Vec<&str> = errors
            .iter()
            .map(|error| match &error.kind {
                ParseErrorKind::ReservedWordAsName { word } => *word,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(words, ["tool", "propose", "tool", "propose"]);
        let Some(Decl::Agent(agent)) = file.decls.first() else { panic!("the agent is declared") };
        assert_eq!(agent.params.iter().map(|param| param.name.name.as_str()).collect::<Vec<_>>(), ["tool", "borrower"]);
        assert!(matches!(&agent.body.stmts[0], Stmt::Let { name, .. } if name.name == "propose"), "{:#?}", agent.body.stmts[0]);
        assert_eq!(agent.body.stmts.len(), 2);
    }

    /// A word that starts a statement, used as a local's name (`if = 3`),
    /// is told it is reserved like any other reserved word, not handed to
    /// that statement's parser: one error at the name, and the binding is
    /// read, so the lines after it are read too.
    #[test]
    fn a_word_that_starts_a_statement_as_a_locals_name_is_told_it_is_reserved() {
        for word in ["if", "for", "while", "approve", "return", "yield", "break", "continue", "pass"] {
            for binding in [format!("{word} = 3"), format!("{word}: Int = 3")] {
                let src = format!("agent main() -> Int:\n    {binding}\n    return 2\n");
                let tokens = lex(&src).expect("lex failed");
                let (file, errors) = parse_file(&tokens);
                assert_eq!(errors.len(), 1, "`{binding}`: {errors:#?}");
                assert_eq!(errors[0].kind, ParseErrorKind::ReservedWordAsName { word }, "`{binding}`");
                let Some(Decl::Agent(agent)) = file.decls.first() else { panic!("the agent is declared") };
                assert!(matches!(&agent.body.stmts[0], Stmt::Let { name, .. } if name.name == word), "`{binding}`: {:#?}", agent.body.stmts[0]);
                assert_eq!(agent.body.stmts.len(), 2, "`{binding}`");
            }
        }
    }

    /// `Err(error) -> error`: a reserved word as the name a pattern binds
    /// is one error at the name and one where it is read, and the arms and
    /// the declarations after it are read. It was followed by "block is
    /// empty" and an error at the next declaration.
    #[test]
    fn a_reserved_word_bound_by_a_pattern_is_read_as_the_name() {
        let src = "agent main(r: Result<Int, String>) -> String:
    return match r:
        Ok(n) -> \"ok\"
        Err(error) -> error

agent other() -> Int:
    return 2
";
        let (file, errors) = parse_file(&lex(src).expect("lex failed"));
        assert_eq!(errors.len(), 2, "{errors:#?}");
        assert!(errors.iter().all(|one| one.kind == ParseErrorKind::ReservedWordAsName { word: "error" }), "{errors:#?}");
        assert_eq!(file.decls.len(), 2);
    }

    /// `Err(_) -> pass` is told what an arm that does nothing gives, once,
    /// and read as it. It was told that `pass` cannot be a name.
    #[test]
    fn pass_in_a_match_arm_is_told_to_be_nothing() {
        let src = "agent main(r: Result<Int, String>) -> Int:
    match r:
        Err(_) -> pass
        Ok(n) -> nothing
    return 1

agent other() -> Int:
    return 2
";
        let (file, errors) = parse_file(&lex(src).expect("lex failed"));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(errors[0].kind, ParseErrorKind::PassInMatchArm);
        assert!(errors[0].kind.hint().unwrap().contains("`Err(_) -> nothing`"));
        assert_eq!(file.decls.len(), 2);
    }

    /// `else if` is told to be `elif`, once, and read as it, so its block,
    /// the `else` after it and the next declaration bring no error.
    #[test]
    fn else_if_is_told_to_be_elif_and_nothing_follows_from_it() {
        let src = "agent main(x: Int) -> Int:
    if x == 1:
        return 1
    else if x == 2:
        return 2
    else:
        return 3

agent other() -> Int:
    return 2
";
        let (file, errors) = parse_file(&lex(src).expect("lex failed"));
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(errors[0].kind.to_string(), "found `else if`, expected `elif`, which is how Corvid writes it");
        assert_eq!(&src[errors[0].span.start..errors[0].span.end], "else if");
        let Some(Decl::Agent(agent)) = file.decls.first() else { panic!("the agent is declared") };
        let Stmt::If { else_block: Some(chained), .. } = &agent.body.stmts[0] else { panic!("{:#?}", agent.body.stmts[0]) };
        assert!(matches!(&chained.stmts[0], Stmt::If { else_block: Some(_), .. }), "the chain is kept: {chained:#?}");
        assert_eq!(file.decls.len(), 2);
    }

    /// A statement that starts with its own word is still that statement.
    #[test]
    fn a_statement_word_followed_by_its_statement_is_not_read_as_a_name() {
        let src = "agent main(ready: Bool) -> Int:\n    if ready:\n        pass\n    for n in [1]:\n        continue\n    while ready:\n        break\n    return 2\n";
        let tokens = lex(src).expect("lex failed");
        let (_, errors) = parse_file(&tokens);
        assert!(errors.is_empty(), "{errors:#?}");
    }

    /// A keyword where a name goes that is followed by another word is not
    /// read as a name: the line is some other mistake, and reading on
    /// would report it twice. It is still said in the same words.
    #[test]
    fn a_reserved_word_followed_by_a_word_is_one_error() {
        let src = "agent main() -> Int:\n    return 1\n\ntype if broken:\n    name: String\n\nagent other() -> Int:\n    return 2\n";
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert_eq!(errors[0].kind, ParseErrorKind::ReservedWordAsName { word: "if" });
        assert_eq!(file.decls.len(), 2);
    }

    /// A word that is not reserved keeps the general hint; only a reserved
    /// word is told it is reserved.
    #[test]
    fn a_number_where_a_name_goes_is_not_called_a_reserved_word() {
        let tokens = lex("agent 7() -> Int:\n    return 1\n").expect("lex failed");
        let (_, errors) = parse_file(&tokens);
        assert_eq!(errors[0].kind.to_string(), "found the number `7`, expected a name");
        assert_eq!(errors[0].kind.hint().as_deref(), Some("write a name such as `reviewer` here"));
    }

    /// An item whose error is found after its last line (a
    /// `provisioning:` with no `tenant:`) is one error too: the parser is
    /// already at the next line, so nothing more is skipped.
    #[test]
    fn an_item_that_fails_at_its_end_keeps_the_identity_block() {
        let src = "identity staff:
    provider google
    provisioning:
        first_login: open

traces: none
";
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert_eq!(errors.len(), 1, "{errors:#?}");
        assert!(file.decls.iter().any(|decl| matches!(decl, Decl::Identity(_))));
        assert!(file.decls.iter().any(|decl| matches!(decl, Decl::Traces(_))));
    }

    /// Every keyword is read from, and named by, the one table.
    #[test]
    fn every_keyword_reads_back_as_its_own_text() {
        for word in ["agent", "tool", "prompt", "if", "else", "match", "return", "not", "approve", "nothing"] {
            let kind = TokKind::keyword_from(word).unwrap_or_else(|| panic!("`{word}` is a keyword"));
            assert_eq!(kind.keyword_text(), Some(word));
            assert_eq!(kind.spelling(), Some(word));
        }
        assert_eq!(TokKind::Ident("agents".into()).keyword_text(), None);
        assert_eq!(TokKind::Arrow.spelling(), Some("->"));
        assert_eq!(TokKind::Newline.spelling(), None);
    }

    #[test]
    fn replay_tool_capture_combines_with_as_capture_on_same_arm() {
        // Both per-arg capture (tool(name, ticket)) and whole-event
        // capture (as result) can appear on the same arm.
        let src = "\
replay \"t.jsonl\":
    when tool(\"get_order\", ticket) as order -> \"fixture\"
    else nothing
";
        let tokens = lex(src).expect("lex failed");
        let expr = parse_expr(&tokens).expect("parse failed");
        let Expr::Replay { arms, .. } = expr else {
            panic!("expected Expr::Replay");
        };
        match &arms[0].pattern {
            corvid_ast::ReplayPattern::Tool { arg, .. } => match arg {
                corvid_ast::ToolArgPattern::Capture { name, .. } => {
                    assert_eq!(name.name, "ticket");
                }
                other => panic!("expected per-arg Capture, got {other:?}"),
            },
            other => panic!("expected Tool pattern, got {other:?}"),
        }
        let capture = arms[0]
            .capture
            .as_ref()
            .expect("expected whole-event `as order` capture");
        assert_eq!(capture.name, "order");
    }

    #[test]
    fn server_route_decl_parses_typed_backend_surface() {
        let src = r#"
type Order:
    id: String

type RefundQuery:
    dry_run: Bool

type RefundRequest:
    order_id: String

type RefundResponse:
    ok: Bool

effect transfer_money:
    cost: $1

traces: none

server refund_api:
    route GET "/orders/{id}" query RefundQuery -> json Order:
        return get_order(path.id)
    route POST "/refunds" body RefundRequest -> json RefundResponse uses transfer_money:
        return approve_refund(body)
"#;
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
        let server = file
            .decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Server(server) => Some(server),
                _ => None,
            })
            .expect("server decl");
        assert_eq!(server.name.name, "refund_api");
        assert_eq!(server.routes.len(), 2);
        assert_eq!(server.routes[0].method.as_str(), "GET");
        assert_eq!(server.routes[0].path, "/orders/{id}");
        assert_eq!(server.routes[0].path_params[0].name.name, "id");
        assert!(server.routes[0].query_ty.is_some());
        assert!(server.routes[1].body_ty.is_some());
        assert_eq!(server.routes[1].effect_row.effects[0].name.name, "transfer_money");
    }

    #[test]
    fn server_upload_route_parses_explicit_boundary_policy() {
        let src = r#"
traces: none

server imports:
    @upload(max_mb: 12, mime: "text/csv, application/csv")
    route POST "/imports" body Upload<Csv> -> json Int:
        return body.size()
"#;
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
        let route = file
            .decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Server(server) => server.routes.first(),
                _ => None,
            })
            .expect("upload route");
        let upload = route.upload.as_ref().expect("route upload policy");
        assert_eq!(upload.max_bytes, Some(12 * 1024 * 1024));
        assert_eq!(
            upload.mime,
            vec!["text/csv".to_string(), "application/csv".to_string()]
        );
    }

    #[test]
    fn server_approval_route_parses_complete_policy() {
        let src = r#"
traces: none

server payments:
    @approval(role: "finance_reviewer", risk: "financial_transfer", data: "financial", expires_ms: 600000, max_cost_usd: $2500.0, irreversible: true)
    route POST "/payments" body String -> json Bool requires authenticated:
        return true
"#;
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
        let route = file
            .decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Server(server) => server.routes.first(),
                _ => None,
            })
            .expect("approval route");
        let approval = route.approval.as_ref().expect("approval policy");
        assert_eq!(approval.role, "finance_reviewer");
        assert_eq!(approval.risk, "financial_transfer");
        assert_eq!(approval.data, "financial");
        assert_eq!(approval.expires_ms, 600_000);
        assert_eq!(approval.max_cost_usd, corvid_decimal::Decimal::parse("2500.0").unwrap());
        assert!(approval.irreversible);
    }

    #[test]
    fn server_approval_route_rejects_an_incomplete_policy() {
        let src = r#"
traces: none

server payments:
    @approval(role: "finance_reviewer", risk: "financial_transfer")
    route POST "/payments" body String -> json Bool requires authenticated:
        return true
"#;
        let tokens = lex(src).expect("lex failed");
        let (_file, errors) = parse_file(&tokens);
        assert!(
            errors
                .iter()
                .any(|error| error.to_string().contains("incomplete `@approval` policy")),
            "expected a complete-policy error, got {errors:?}"
        );
    }

    #[test]
    fn server_approval_route_rejects_duplicate_policy_keys() {
        let src = r#"
traces: none

server payments:
    @approval(role: "reviewer", role: "operator", risk: "write", data: "private", expires_ms: 600000, max_cost_usd: $5.0, irreversible: true)
    route POST "/payments" body String -> json Bool requires authenticated:
        return true
"#;
        let tokens = lex(src).expect("lex failed");
        let (_file, errors) = parse_file(&tokens);
        assert!(
            errors
                .iter()
                .any(|error| error.to_string().contains("duplicate `@approval` key `role`")),
            "expected a duplicate-key error, got {errors:?}"
        );
    }

    #[test]
    fn schedule_decl_parses_cron_manifest_surface() {
        let src = r#"
effect send_email:
    cost: $0.05

schedule "0 8 * * *" zone "America/New_York" -> daily_brief(every_user()) uses send_email
"#;
        let tokens = lex(src).expect("lex failed");
        let (file, errors) = parse_file(&tokens);
        assert!(errors.is_empty(), "unexpected parse errors: {errors:?}");
        let schedule = file
            .decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Schedule(schedule) => Some(schedule),
                _ => None,
            })
            .expect("schedule decl");
        assert_eq!(schedule.cron, "0 8 * * *");
        assert_eq!(schedule.zone, "America/New_York");
        assert_eq!(schedule.target.name, "daily_brief");
        assert_eq!(schedule.args.len(), 1);
        assert_eq!(schedule.effect_row.effects[0].name.name, "send_email");
        assert_eq!((schedule.missed, schedule.retries), (None, None), "the checker names what is missing");
    }

    #[test]
    fn a_schedule_declares_what_happens_to_missed_and_failed_runs() {
        let schedule_of = |policy: &str| {
            let src = format!("schedule \"0 2 * * *\" zone \"UTC\" -> nightly(\"t\"):\n{policy}");
            let tokens = lex(&src).expect("lex failed");
            let (file, errors) = parse_file(&tokens);
            let schedule = file.decls.iter().find_map(|decl| match decl {
                Decl::Schedule(schedule) => Some(schedule.clone()),
                _ => None,
            });
            (schedule, errors)
        };
        let (schedule, errors) = schedule_of("    missed: run each, up to 7\n    retries: 2\n");
        assert!(errors.is_empty(), "{errors:?}");
        let schedule = schedule.expect("schedule");
        assert_eq!(schedule.missed, Some(corvid_ast::MissedRuns::RunEach { up_to: 7 }));
        assert_eq!(schedule.retries, Some(2));
        let (schedule, _) = schedule_of("    retries: 0\n    missed: skip\n");
        assert_eq!(schedule.expect("schedule").missed, Some(corvid_ast::MissedRuns::Skip));
        let (schedule, _) = schedule_of("    missed: run once\n    retries: 3\n");
        assert_eq!(schedule.expect("schedule").missed, Some(corvid_ast::MissedRuns::RunOnce));
        for (bad, says) in [
            ("    missed: run twice\n    retries: 1\n", "`skip`, `run once` or `run each, up to N`"),
            ("    missed: run each, up to 0\n    retries: 1\n", "missed: skip"),
            ("    missed: skip\n    missed: run once\n    retries: 1\n", "a second `missed:`"),
            ("    retries: -1\n    missed: skip\n", "retried"),
        ] {
            let (_, errors) = schedule_of(bad);
            assert!(errors.iter().any(|e| format!("{e:?}").contains(says)), "{bad}: {errors:?}");
        }
    }

#[test]
fn parses_field_refinements() {
    let src = "\
type Person:
    age: Int where between(0, 150)
    name: String where len_between(1, 80)
    plain: Int
";
    let file = parse_file_src(src);
    let t = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Type(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        t.fields[0].refinement,
        Some(corvid_ast::Refinement::Between { min: 0, max: 150, message: None })
    );
    assert_eq!(
        t.fields[1].refinement,
        Some(corvid_ast::Refinement::LenBetween { min: 1, max: 80, message: None })
    );
    assert_eq!(t.fields[2].refinement, None);
}

/// `between` with a decimal bound is a range of decimals, its bounds read
/// from their digits; a whole bound beside a decimal one is a decimal
/// too. Whole bounds alone stay the `Int` form, and the checker reads
/// them as decimals where the field is a `Decimal`.
#[test]
fn parses_a_range_with_decimal_bounds_exactly() {
    let src = "\
type Invoice:
    amount: Decimal where between(0.01, 100000)
    change: Decimal where between(-0.50, 0.50)
    whole: Decimal where between(0, 100)

agent pay(amount: Decimal where between(0.30, 999.99)) -> Decimal:
    return amount
";
    let file = parse_file_src(src);
    let rules: Vec<String> = file
        .decls
        .iter()
        .flat_map(|d| match d {
            Decl::Type(t) => t.fields.iter().map(|f| f.refinement.clone()).collect::<Vec<_>>(),
            Decl::Agent(a) => a.params.iter().map(|p| p.refinement.clone()).collect(),
            _ => Vec::new(),
        })
        .map(|rule| format!("{:?}", rule.map(|rule| (matches!(rule, corvid_ast::Refinement::DecimalBetween { .. }), rule.describe()))))
        .collect();
    assert_eq!(
        rules,
        [
            "Some((true, \"between(0.01, 100000)\"))",
            "Some((true, \"between(-0.50, 0.50)\"))",
            "Some((false, \"between(0, 100)\"))",
            "Some((true, \"between(0.30, 999.99)\"))",
        ]
    );
    // 0.1 + 0.2 is not 0.3 in a float; the bound is the digits written.
    let exact = parse_file_src("type T:\n    x: Decimal where between(0.1, 0.3)\n");
    let Decl::Type(t) = &exact.decls[0] else { panic!("a type") };
    let rule = t.fields[0].refinement.clone().unwrap();
    assert!(rule.admits_decimal(&corvid_decimal::Decimal::parse("0.3").unwrap()));
    assert!(!rule.admits_decimal(&corvid_decimal::Decimal::parse("0.30000000000000004").unwrap()));
}

/// A bound a `Decimal` cannot hold exactly is refused where it is
/// written, and a length takes whole numbers only.
#[test]
fn a_bound_that_is_not_an_exact_decimal_is_refused() {
    let refused = |src: &str| {
        let tokens = lex(src).expect("lex");
        let (_, errors) = parse_file(&tokens);
        format!("{errors:?}")
    };
    let exponent = refused("type T:\n    x: Decimal where between(1e3, 2000.5)\n");
    assert!(exponent.contains("the bound `1e3`, which is not an exact decimal") && exponent.contains("exponents are not accepted"), "{exponent}");
    let length = refused("type T:\n    x: String where len_between(1.5, 80)\n");
    assert!(length.contains("an integer refinement bound"), "{length}");
}

/// `at_most_places(n)` stands alone or is joined to a range with `and`,
/// in either order, on a field, a parameter and a column. Joined, it is
/// one rule that holds both, its range one of decimals however the
/// bounds are written.
#[test]
fn parses_a_bound_on_decimal_places_alone_and_joined_to_a_range() {
    let src = "\
type Invoice:
    amount: Decimal where between(0.01, 100000) and at_most_places(2)
    weight: Decimal where at_most_places(3) and between(0, 500)
    units: Decimal where at_most_places(0)
    rate: Decimal where at_most_places(28)

agent pay(amount: Decimal where at_most_places(2)) -> Decimal:
    return amount

table Payment:
    key id: Int
    amount: Decimal where between(-0.50, 0.50) and at_most_places(2)
";
    let file = parse_file_src(src);
    let rules: Vec<String> = file
        .decls
        .iter()
        .flat_map(|d| match d {
            Decl::Type(t) => t.fields.iter().map(|f| f.refinement.clone()).collect::<Vec<_>>(),
            Decl::Agent(a) => a.params.iter().map(|p| p.refinement.clone()).collect(),
            Decl::Table(t) => t.record.fields.iter().map(|f| f.refinement.clone()).collect(),
            _ => Vec::new(),
        })
        .flatten()
        .map(|rule| {
            assert!(matches!(rule, corvid_ast::Refinement::AtMostPlaces { .. }), "{rule:?}");
            rule.describe()
        })
        .collect();
    assert_eq!(
        rules,
        [
            "between(0.01, 100000) and at_most_places(2)",
            "between(0, 500) and at_most_places(3)",
            "at_most_places(0)",
            "at_most_places(28)",
            "at_most_places(2)",
            "between(-0.50, 0.50) and at_most_places(2)",
        ]
    );
    let Decl::Type(invoice) = &file.decls[0] else { panic!("a type") };
    let rule = invoice.fields[0].refinement.clone().unwrap();
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    assert!(rule.admits_decimal(&decimal("12.5")) && !rule.admits_decimal(&decimal("1.005")) && !rule.admits_decimal(&decimal("1.500")));
}

/// A rule on an `Option` is written as on its type, with no new syntax:
/// on a field, a parameter and a column, with the author's own words. The
/// parser does not look at the type; the checker says the rule is of the
/// value the `Option` holds.
#[test]
fn parses_a_rule_on_an_optional_field_as_on_its_type() {
    let src = "\
type Contact:
    note: Option<String> where len_between(1, 80) else \"Keep the note to 80 characters\"
    age: Option<Int> where between(0, 150)
    tip: Option<Decimal> where between(0, 100) and at_most_places(2)

agent greet(nickname: Option<String> where len_between(2, 8) and not_blank) -> String:
    return \"hi\"

table Entry:
    key id: Int
    phone: Option<String> where len_between(3, 15)
";
    let file = parse_file_src(src);
    let rules: Vec<(String, Option<String>)> = file
        .decls
        .iter()
        .flat_map(|d| match d {
            Decl::Type(t) => t.fields.iter().map(|f| f.refinement.clone()).collect::<Vec<_>>(),
            Decl::Agent(a) => a.params.iter().map(|p| p.refinement.clone()).collect(),
            Decl::Table(t) => t.record.fields.iter().map(|f| f.refinement.clone()).collect(),
            _ => Vec::new(),
        })
        .flatten()
        .map(|rule| (rule.describe(), rule.message().map(str::to_string)))
        .collect();
    assert_eq!(
        rules,
        [
            ("len_between(1, 80)".to_string(), Some("Keep the note to 80 characters".to_string())),
            ("between(0, 150)".to_string(), None),
            ("between(0, 100) and at_most_places(2)".to_string(), None),
            ("len_between(2, 8) and not_blank".to_string(), None),
            ("len_between(3, 15)".to_string(), None),
        ]
    );
}

/// The number of places is a whole number from 0 to the 28 a `Decimal`
/// holds, and no other pair of rules is joined: each is refused where it
/// is written, and never read as the first rule alone.
#[test]
fn a_number_of_places_out_of_reach_and_any_other_pair_are_refused() {
    let refused = |rule: &str| {
        let tokens = lex(&format!("type T:\n    x: Decimal where {rule}\n")).expect("lex");
        let (_, errors) = parse_file(&tokens);
        assert!(!errors.is_empty(), "`{rule}` was accepted");
        format!("{errors:?}")
    };
    for (rule, written) in [("at_most_places(29)", "`at_most_places(29)`"), ("at_most_places(-1)", "`at_most_places(-1)`"), ("at_most_places(2.5)", "`at_most_places(2.5)`"), ("at_most_places(300)", "`at_most_places(300)`")] {
        let said = refused(rule);
        assert!(said.contains(written) && said.contains("a whole number of decimal places from 0 to 28, the most a `Decimal` holds"), "{rule}: {said}");
    }
    let joined = refused("between(0.01, 5) and at_most_places(29)");
    assert!(joined.contains("a whole number of decimal places from 0 to 28"), "{joined}");
    assert!(refused("at_most_places(two)").contains("a whole number of decimal places from 0 to 28"));
    let pairs = "a length with `not_blank`, and a range with `at_most_places`, are the pairs of rules that can be joined today";
    for pair in [
        "at_most_places(2) and not_blank",
        "at_most_places(2) and len_between(1, 5)",
        "at_most_places(2) and at_most_places(3)",
        "between(1, 9) and not_blank",
        "between(1, 9) and between(2, 3)",
        "len_between(1, 9) and at_most_places(2)",
        "not_blank and at_most_places(2)",
    ] {
        let said = refused(pair);
        assert!(said.contains(pairs), "{pair}: {said}");
    }
    // A third rule is not joined to a pair.
    refused("between(1, 9) and at_most_places(2) and not_blank");
    refused("at_most_places(2) and between(1, 9) and not_blank");
}

/// `else "<words>"` follows any rule, built-in or a calc, joined or not, on
/// a field, a parameter and a column, and gives the rule its author's
/// words. The rule itself is the one written without them.
#[test]
fn every_rule_takes_the_authors_words_after_else() {
    let src = "\
calc valid_sku(s: String) -> Bool:
    return s.starts_with(\"SKU-\")

type Order:
    quantity: Int where between(1, 99) else \"Order between 1 and 99\"
    amount: Decimal where between(0.01, 100000) else \"Pay at least a cent\"
    name: String where len_between(1, 80) else \"Give your name\"
    note: String where not_blank else \"Say something\"
    subject: String where len_between(1, 80) and not_blank else \"Give a subject\"
    reason: String where not_blank and len_between(1, 200) else \"Give a reason\"
    price: Decimal where at_most_places(2) else \"Write a price to the cent\"
    total: Decimal where between(0.01, 100000) and at_most_places(2) else \"Write a total to the cent\"
    fee: Decimal where at_most_places(2) and between(0, 50) else \"Write a fee up to 50\"
    sku: String where valid_sku else \"Use the format SKU-123456\"
    plain: Int where between(1, 9)

agent page(limit: Int where between(1, 50) else \"Ask for 1 to 50\") -> Int:
    return limit

table Line:
    key id: Int
    count: Int where between(1, 9) else \"Count 1 to 9\"
";
    let file = parse_file_src(src);
    let rules: Vec<(String, Option<String>)> = file
        .decls
        .iter()
        .flat_map(|d| match d {
            Decl::Type(t) => t.fields.iter().map(|f| f.refinement.clone()).collect::<Vec<_>>(),
            Decl::Agent(a) => a.params.iter().map(|p| p.refinement.clone()).collect(),
            Decl::Table(t) => t.record.fields.iter().map(|f| f.refinement.clone()).collect(),
            _ => Vec::new(),
        })
        .flatten()
        .map(|rule| (rule.describe(), rule.message().map(str::to_string)))
        .collect();
    let with = |rule: &str, words: &str| (rule.to_string(), Some(words.to_string()));
    assert_eq!(
        rules,
        [
            with("between(1, 99)", "Order between 1 and 99"),
            with("between(0.01, 100000)", "Pay at least a cent"),
            with("len_between(1, 80)", "Give your name"),
            with("not_blank", "Say something"),
            with("len_between(1, 80) and not_blank", "Give a subject"),
            with("len_between(1, 200) and not_blank", "Give a reason"),
            with("at_most_places(2)", "Write a price to the cent"),
            with("between(0.01, 100000) and at_most_places(2)", "Write a total to the cent"),
            with("between(0, 50) and at_most_places(2)", "Write a fee up to 50"),
            with("valid_sku", "Use the format SKU-123456"),
            ("between(1, 9)".to_string(), None),
            with("between(1, 50)", "Ask for 1 to 50"),
            with("between(1, 9)", "Count 1 to 9"),
        ]
    );
    // The words change nothing the rule admits.
    let Decl::Type(order) = &file.decls[1] else { panic!("a type") };
    let quantity = order.fields[0].refinement.clone().unwrap();
    assert_eq!(quantity.clone().with_message(None), corvid_ast::Refinement::Between { min: 1, max: 99, message: None });
    assert!(quantity.admits_int(99) && !quantity.admits_int(100));
}

/// Words that say nothing would leave a person told nothing: an empty text
/// after `else`, or one of only white space, is refused on every rule, and
/// so is anything after `else` that is not text.
#[test]
fn an_empty_message_after_else_is_refused() {
    let refused = |rule: &str| {
        let tokens = lex(&format!("calc ok(s: String) -> Bool:\n    return true\n\ntype T:\n    x: String where {rule}\n")).expect("lex");
        let (_, errors) = parse_file(&tokens);
        assert!(!errors.is_empty(), "`{rule}` was accepted");
        format!("{errors:?}")
    };
    for rule in ["len_between(1, 80) else \"\"", "not_blank else \"   \"", "between(1, 9) else \"\t\"", "ok else \"\"", "len_between(1, 80) and not_blank else \" \""] {
        let said = refused(rule);
        assert!(said.contains("an empty message after `else`") && said.contains("or no `else`"), "{rule}: {said}");
    }
    let not_text = refused("len_between(1, 80) else 7");
    assert!(not_text.contains("the message for a refused value, as text"), "{not_text}");
}

#[test]
fn parses_timeout_only_and_combined_try_forms() {
    // Timeout-only: `try slow() timeout 2000`.
    let src = "\
agent a() -> String:
    x = try slow() timeout 2000
    return x
";
    let file = parse_file_src(src);
    let has_timeout_only = format!("{file:?}").contains("timeout_ms: Some(2000)")
        && format!("{file:?}").contains("attempts: 0");
    assert!(has_timeout_only, "timeout-only form must parse");

    // Combined: timeout bounds each retry attempt.
    let src2 = "\
agent a() -> String:
    x = try slow() timeout 500 on error retry 3 times backoff linear 100
    return x
";
    let file2 = parse_file_src(src2);
    let combined = format!("{file2:?}");
    assert!(
        combined.contains("timeout_ms: Some(500)") && combined.contains("attempts: 3"),
        "combined form must carry both clauses: {combined}"
    );

    // Bare `try` with neither clause is a parse error.
    let src3 = "\
agent a() -> String:
    x = try slow()
    return x
";
    let tokens = lex(src3).expect("lex");
    let (_, errors) = parse_file(&tokens);
    assert!(!errors.is_empty(), "bare try must not parse");
}

#[test]
fn parses_judged_guard_with_clause() {
    let src = "\
prompt summarize(text: String) -> String:
    with judged \"contains no PII\" min 0.9
    \"Summarize {text}\"
";
    let file = parse_file_src(src);
    let p = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Prompt(p) => Some(p),
            _ => None,
        })
        .unwrap();
    let guard = p.stream.judged.as_ref().expect("judged guard parsed");
    assert_eq!(guard.criteria, "contains no PII");
    assert_eq!(guard.min, 0.9);
}

#[test]
fn parses_field_ui_hints_multiline_and_inline() {
    let src = "public type RefundRequest:
    @ui(label: \"Payment ID\", placeholder: \"pay_123\")
    payment_id: String
    @ui(
        label: \"Reason\",
        multiline: true
    )
    explanation: String where len_between(20, 500)
    plain: Int
";
    let file = parse_file_src(src);
    let t = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Type(t) => Some(t),
            _ => None,
        })
        .unwrap();
    // Inline hints.
    let payment = &t.fields[0];
    assert_eq!(payment.ui.len(), 2);
    assert_eq!(payment.ui[0].key.name, "label");
    assert_eq!(
        payment.ui[0].value,
        corvid_ast::UiHintValue::Str("Payment ID".into())
    );
    // Multi-line hints, including a boolean, AND the refinement still
    // parses on the same field (constraints + hints coexist).
    let explanation = &t.fields[1];
    assert_eq!(explanation.ui.len(), 2);
    assert_eq!(
        explanation.ui[1].value,
        corvid_ast::UiHintValue::Bool(true)
    );
    assert_eq!(
        explanation.refinement,
        Some(corvid_ast::Refinement::LenBetween { min: 20, max: 500, message: None })
    );
    // A field with no hints has an empty vec.
    assert!(t.fields[2].ui.is_empty());
}

#[test]
fn parses_variant_status_and_ui_attributes() {
    let src = "public type RefundError:
    @status(404)
    @ui(message: \"We could not find this payment.\")
    | PaymentNotFound
    @status(410)
    | RefundWindowExpired(expired_at: String)
    | ApprovalDenied(reason: String)
";
    let file = parse_file_src(src);
    let t = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Type(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(t.variants.len(), 3);
    assert_eq!(t.variants[0].name.name, "PaymentNotFound");
    assert_eq!(t.variants[0].status, Some(404));
    assert_eq!(t.variants[0].ui.len(), 1);
    assert_eq!(t.variants[0].ui[0].key.name, "message");
    assert_eq!(t.variants[1].status, Some(410));
    assert_eq!(t.variants[1].fields.len(), 1);
    // A plain variant with a payload and no attributes still parses.
    assert_eq!(t.variants[2].name.name, "ApprovalDenied");
    assert!(t.variants[2].status.is_none());
    assert!(t.variants[2].ui.is_empty());
}

#[test]
fn parses_upload_field_attributes() {
    let src = "public type DocSubmission:
    @upload(max_mb: 10, retention_days: 7, mime: \"application/pdf\")
    file: Upload<Pdf>
    note: String
";
    let file = parse_file_src(src);
    let t = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Type(t) => Some(t),
            _ => None,
        })
        .unwrap();
    let file_field = t.fields.iter().find(|f| f.name.name == "file").unwrap();
    let spec = file_field.upload.as_ref().expect("upload spec parsed");
    assert_eq!(spec.max_bytes, Some(10 * 1024 * 1024));
    assert_eq!(spec.retention_days, Some(7));
    assert_eq!(spec.mime, vec!["application/pdf".to_string()]);
    // A field without `@upload` has none.
    let note = t.fields.iter().find(|f| f.name.name == "note").unwrap();
    assert!(note.upload.is_none());
}

#[test]
fn parses_page_and_upload_generic_types() {
    // Both new generic heads parse as arity-1 generics.
    let src = "tool fetch(cursor: String) -> Page<Item>

agent up(f: Upload<Image>) -> String:
    return \"ok\"
";
    let file = parse_file_src(src);
    assert!(file.decls.iter().any(|d| matches!(d, Decl::Tool(_))));
    assert!(file.decls.iter().any(|d| matches!(d, Decl::Agent(_))));
}

#[test]
fn parses_identity_block_with_providers_and_session() {
    let src = "identity app_users:
    provider google
    provider github
    provider oidc \"https://issuer.example.com\" as corp
    session:
        lifetime: 24h
        same_site: strict
        rotate_on_privilege_change: true
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    assert_eq!(id.name.name, "app_users");
    assert_eq!(id.providers.len(), 3);
    assert!(matches!(id.providers[0].kind, corvid_ast::ProviderKind::Google));
    match &id.providers[2].kind {
        corvid_ast::ProviderKind::Oidc { discovery_url, alias } => {
            assert_eq!(discovery_url, "https://issuer.example.com");
            assert_eq!(alias.name, "corp");
        }
        other => panic!("expected oidc, got {other:?}"),
    }
    let session = id.session.as_ref().unwrap();
    assert_eq!(session.lifetime_secs, Some(24 * 3600));
    assert!(matches!(session.cookie.same_site, corvid_ast::SameSite::Strict));
    assert!(session.rotate_on_privilege_change);
    // Safe defaults hold without being spelled out.
    assert!(session.cookie.secure);
    assert!(session.cookie.http_only);
}

#[test]
fn parses_route_requires_policy() {
    let src = "server admin_api:
    route GET \"/admin\" -> json String requires authenticated and role(\"admin\") and permission(\"refund:write\"):
        return actor.id
";
    let file = parse_file_src(src);
    let server = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Server(s) => Some(s),
            _ => None,
        })
        .unwrap();
    let policy = server.routes[0].policy.as_ref().unwrap();
    assert!(policy.authenticated);
    assert_eq!(policy.roles, vec!["admin".to_string()]);
    assert_eq!(policy.permissions, vec!["refund:write".to_string()]);
    assert!(policy.requires_auth());
}

#[test]
fn parses_identity_linking_block() {
    let src = "identity app_users:
    provider google
    linking:
        email_match: verified_domain
        verified_domains: \"example.com, corp.example.com\"
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let linking = id.linking.as_ref().unwrap();
    assert!(matches!(linking.email_match, corvid_ast::EmailMatchPolicy::VerifiedDomain));
    assert_eq!(
        linking.verified_domains,
        vec!["example.com".to_string(), "corp.example.com".to_string()]
    );
}

#[test]
fn parses_provisioning_open_with_fixed_tenant() {
    let src = "identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let prov = id.provisioning.as_ref().expect("provisioning parsed");
    assert!(matches!(prov.first_login, corvid_ast::FirstLoginPolicy::Open));
    match &prov.tenant {
        corvid_ast::TenantAssignment::Fixed(id) => assert_eq!(id, "public"),
        other => panic!("expected fixed tenant, got {other:?}"),
    }
}

#[test]
fn parses_provisioning_invited_from_invitation() {
    let src = "identity users:
    provider google
    provisioning:
        first_login: invited
        tenant: from_invitation
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let prov = id.provisioning.as_ref().expect("provisioning parsed");
    assert!(matches!(prov.first_login, corvid_ast::FirstLoginPolicy::Invited));
    assert!(matches!(prov.tenant, corvid_ast::TenantAssignment::FromInvitation));
}

/// A connector declares its timeout and redirect policy; an operation
/// may declare its own timeout.
#[test]
fn parses_connector_timeout_and_redirect_policy() {
    let src = "connector files:
    base_url: \"https://files.example.com\"
    timeout: 10s
    redirects: same_host
    published: no
    modes: [real]
    operation upload(id: String) -> String:
        POST \"/files/{id}\"
        timeout: 120s
    operation ping() -> String:
        GET \"/ping\"
";
    let file = parse_file_src(src);
    let Some(Decl::Connector(c)) = file.decls.first() else { panic!("expected a connector") };
    assert_eq!(c.timeout_secs, Some(10));
    assert_eq!(c.redirects, Some(corvid_ast::RedirectPolicy::SameHost));
    assert_eq!(c.operations[0].timeout_secs, Some(120));
    assert_eq!(c.operations[1].timeout_secs, None);
    assert_eq!(c.operation_timeout_secs(&c.operations[0]), Some(120));
    assert_eq!(c.operation_timeout_secs(&c.operations[1]), Some(10));
}

/// The seconds unit is required, an unknown redirect policy names the
/// three it accepts, and each item appears once.
#[test]
fn connector_policy_items_reject_unclear_forms() {
    let connector = |items: &str| {
        format!(
            "connector svc:\n    base_url: \"https://svc.example.com\"\n{items}    modes: [real]\n    operation ping() -> String:\n        GET \"/ping\"\n"
        )
    };
    let first_error = |src: String| {
        let (_, errors) = parse_file_errs(&src);
        errors.first().map(|e| format!("{:?}", e.kind)).unwrap_or_default()
    };

    let missing_unit = first_error(connector("    timeout: 10\n    redirects: never\n    published: no\n"));
    assert!(missing_unit.contains("timeout: 10s"), "{missing_unit}");

    let unknown = first_error(connector("    timeout: 10s\n    redirects: follow\n"));
    assert!(unknown.contains("`never`, `same_host`, or `allowed_hosts`"), "{unknown}");

    let twice = first_error(connector("    timeout: 10s\n    timeout: 20s\n    redirects: never\n    published: no\n"));
    assert!(twice.contains("second `timeout:`"), "{twice}");

    let maybe = first_error(connector("    timeout: 10s\n    redirects: never\n    published: maybe\n"));
    assert!(maybe.contains("`published: yes`") && maybe.contains("`published: no`"), "{maybe}");

    let published_twice =
        first_error(connector("    timeout: 10s\n    redirects: never\n    published: no\n    published: yes\n"));
    assert!(published_twice.contains("second `published:`"), "{published_twice}");

    let (file, errors) =
        parse_file_errs(&connector("    timeout: 10s\n    redirects: never\n    published: yes\n"));
    assert!(errors.is_empty(), "{errors:?}");
    let Decl::Connector(c) = &file.decls[0] else { panic!("a connector") };
    assert_eq!(c.published, Some(true));
}

/// `query <param>` sits on the request line before any body, and
/// `header` lines take a parameter or a fixed string.
#[test]
fn parses_operation_query_and_headers() {
    let src = "connector payments:
    base_url: \"https://api.payments.example\"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation charge(filter: ChargeQuery, new: NewCharge, key: String) -> Charge:
        POST \"/v1/charges\" query filter body new
        header \"Idempotency-Key\": key
        header \"Accept\": \"application/json\"
";
    let file = parse_file_src(src);
    let Some(Decl::Connector(c)) = file.decls.first() else { panic!("expected a connector") };
    let op = &c.operations[0];
    assert_eq!(op.query.as_ref().map(|q| q.name.as_str()), Some("filter"));
    assert_eq!(op.body.as_ref().map(|b| b.param.name.as_str()), Some("new"));
    assert_eq!(op.headers.len(), 2);
    assert_eq!(op.headers[0].name, "Idempotency-Key");
    assert!(matches!(&op.headers[0].value, corvid_ast::OperationHeaderValue::Param(p) if p.name == "key"));
    assert!(matches!(&op.headers[1].value, corvid_ast::OperationHeaderValue::Literal(t) if t == "application/json"));

    let (_, errors) = parse_file_errs(&src.replace("query filter body new", "body new query filter"));
    assert!(format!("{:?}", errors.first().map(|e| &e.kind)).contains("before `body` or `form`"), "{errors:?}");
}

/// `hosts: allowed_hosts` replaces `base_url`; an operation then names
/// its URL parameter, and `response: text` reads a page.
#[test]
fn parses_an_any_host_connector() {
    let src = "connector web:
    hosts: allowed_hosts
    timeout: 10s
    redirects: allowed_hosts
    published: no
    modes: [real]
    operation fetch(url: String) -> Response<String>:
        GET url
        response: text
";
    let file = parse_file_src(src);
    let Some(Decl::Connector(c)) = file.decls.first() else { panic!("expected a connector") };
    assert_eq!(c.base_url, None);
    let op = &c.operations[0];
    assert_eq!(op.url_param.as_ref().map(|u| u.name.as_str()), Some("url"));
    assert!(op.response_text);

    let (_, both) = parse_file_errs(&src.replace("hosts: allowed_hosts", "hosts: allowed_hosts\n    base_url: \"https://a.example\""));
    assert!(format!("{:?}", both.first().map(|e| &e.kind)).contains("both `base_url` and `hosts`"), "{both:?}");
    let (_, neither) = parse_file_errs(&src.replace("    hosts: allowed_hosts\n", ""));
    assert!(format!("{:?}", neither.first().map(|e| &e.kind)).contains("without `base_url` or `hosts`"), "{neither:?}");
}

#[test]
fn parses_a_streamed_operation_and_its_end_marker() {
    let src = "connector provider:
    base_url: \"https://p.example\"
    timeout: 10s
    redirects: never
    published: no
    modes: [real]
    operation deltas(q: String) -> Stream<Delta>:
        POST \"/v1/complete\" body q
        streams: server_sent_events until \"[DONE]\"
";
    let file = parse_file_src(src);
    let Some(Decl::Connector(c)) = file.decls.first() else { panic!("expected a connector") };
    assert_eq!(c.operations[0].streams, Some(corvid_ast::StreamFormat::ServerSentEvents));
    assert_eq!(c.operations[0].stream_until.as_deref(), Some("[DONE]"));
    let (_, errors) = parse_file_errs(&src.replace("server_sent_events until \"[DONE]\"", "websockets"));
    assert!(format!("{:?}", errors.first().map(|e| &e.kind)).contains("`server_sent_events` or `json_lines`"), "{errors:?}");
}

#[test]
fn parses_connector_with_config_and_operations() {
    let src = "connector github:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://api.github.com\"
    auth: bearer(secret(\"GITHUB_TOKEN\"))
    retry: 3
    rate_limit: 60 per 60s
    circuit_breaker: 5
    modes: [mock, replay, real]
    operation get_repo(owner: String, repo: String) -> Repo uses http_read:
        GET \"/repos/{owner}/{repo}\"
        mock: Repo(repo)
    operation create_issue(owner: String, repo: String, req: NewIssue) -> Issue dangerous uses http_write:
        POST \"/repos/{owner}/{repo}/issues\" body req
        on status 404 -> NotFound
        on status 422 -> ValidationFailed
";
    let file = parse_file_src(src);
    let c = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Connector(c) => Some(c),
            _ => None,
        })
        .unwrap();
    assert_eq!(c.name.name, "github");
    assert_eq!(c.base_url.as_deref(), Some("https://api.github.com"));
    assert!(matches!(
        c.auth.as_ref().unwrap(),
        corvid_ast::ConnectorAuth::Bearer(s) if s.name == "GITHUB_TOKEN"
    ));
    assert_eq!(c.retry, Some(3));
    assert_eq!(c.rate_limit.map(|r| (r.limit, r.window_secs)), Some((60, 60)));
    assert_eq!(c.circuit_breaker, Some(5));
    assert_eq!(
        c.modes,
        vec![
            corvid_ast::ConnectorMode::Mock,
            corvid_ast::ConnectorMode::Replay,
            corvid_ast::ConnectorMode::Real
        ]
    );
    assert_eq!(c.operations.len(), 2);

    let get_repo = &c.operations[0];
    assert_eq!(get_repo.name.name, "get_repo");
    assert!(matches!(get_repo.method, corvid_ast::HttpMethod::Get));
    assert_eq!(get_repo.path, "/repos/{owner}/{repo}");
    assert!(get_repo.body.is_none());
    assert!(matches!(get_repo.effect, corvid_ast::Effect::Safe));
    assert!(get_repo.mock.is_some(), "get_repo has a mock payload");

    let create = &c.operations[1];
    assert!(matches!(create.method, corvid_ast::HttpMethod::Post));
    assert!(matches!(create.effect, corvid_ast::Effect::Dangerous));
    let body = create.body.as_ref().unwrap();
    assert_eq!(body.param.name, "req");
    assert!(matches!(body.encoding, corvid_ast::BodyEncoding::Json));
    assert_eq!(create.error_map.len(), 2);
    assert_eq!(create.error_map[0].status, 404);
    assert_eq!(create.error_map[0].variant.name, "NotFound");
    assert_eq!(create.error_map[1].status, 422);
    assert_eq!(create.error_map[1].variant.name, "ValidationFailed");
}

#[test]
fn parses_optional_protocol_cancel_endpoint() {
    // Slice 52h-3: `cancel` is optional, and its presence is what makes
    // compensation possible (absent → a submitted intent can only
    // detach). Unlike `poll` it may mutate, since cancelling is an action.
    let src = r#"connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://video.example.com"
    modes: [real]
    operation generate(input: String) -> String dangerous:
        POST "/generations" body input
        async:
            statuses: [queued, completed]
            initial: queued
            terminal: [completed]
            deadline: 600s
            deadline_target: completed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations/{id}"
            cancel POST "/generations/{id}/cancel"
            every: 2s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
"#;
    let file = parse_file_src(src);
    let connector = file
        .decls
        .iter()
        .find_map(|decl| match decl {
            Decl::Connector(connector) => Some(connector),
            _ => None,
        })
        .expect("connector");
    let protocol = connector.operations[0]
        .protocol
        .as_ref()
        .expect("protocol");
    let cancel = protocol.cancel.as_ref().expect("cancel endpoint");
    assert!(matches!(cancel.method, corvid_ast::HttpMethod::Post));
    assert_eq!(cancel.path, "/generations/{id}/cancel");
}

#[test]
fn a_protocol_without_a_cancel_endpoint_parses_with_none() {
    let src = r#"connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://video.example.com"
    modes: [real]
    operation generate(input: String) -> String dangerous:
        POST "/generations" body input
        async:
            statuses: [queued, completed]
            initial: queued
            terminal: [completed]
            deadline: 600s
            deadline_target: completed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: 2s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
"#;
    let file = parse_file_src(src);
    let connector = file
        .decls
        .iter()
        .find_map(|decl| match decl {
            Decl::Connector(connector) => Some(connector),
            _ => None,
        })
        .expect("connector");
    assert!(connector.operations[0]
        .protocol
        .as_ref()
        .expect("protocol")
        .cancel
        .is_none());
}

#[test]
fn parses_verified_async_provider_protocol() {
    let src = r#"connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://video.example.com"
    modes: [real]
    operation generate(input: String) -> String dangerous:
        POST "/generations" body input
        async:
            statuses: [queued, processing, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: adaptive
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on processing -> processing
                on completed -> completed
                on failed -> failed
            state processing:
                on queued -> processing
                on processing -> processing
                on completed -> completed
                on failed -> failed
"#;
    let file = parse_file_src(src);
    let connector = file.decls.iter().find_map(|decl| match decl {
        Decl::Connector(connector) => Some(connector),
        _ => None,
    }).expect("connector");
    let protocol = connector.operations[0].protocol.as_ref().expect("protocol");
    assert_eq!(protocol.statuses.len(), 4);
    assert_eq!(protocol.initial.name, "queued");
    assert_eq!(protocol.deadline_secs, 600);
    assert_eq!(protocol.states.len(), 2);
    assert_eq!(
        protocol.on_protocol_change,
        corvid_ast::ProtocolChangePolicy::Refuse
    );
}

/// A protocol that changes under an in-flight intent leaves a real
/// provider job running that Corvid cannot un-create, so the resume
/// posture is a decision the source must make. Omitting it is a compile
/// error that names the decision AND the values — never a default the
/// author did not choose.
#[test]
fn a_protocol_without_a_resume_posture_is_a_compile_error() {
    let src = r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("KEY"))
    modes: [real]
    operation generate(spec: String) -> String dangerous uses http_write:
        POST "/generations" body spec
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: adaptive
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#;
    let (_, errors) = parse_file_errs(src);
    let text = format!("{errors:?}");
    assert!(
        text.contains("on_protocol_change"),
        "the error must name the missing decision; got: {text}"
    );
    assert!(
        text.contains("refuse") && text.contains("resume"),
        "the error must name the allowed values; got: {text}"
    );
}

/// Cosmetic source edits must NOT read as protocol drift. Two files that
/// differ only in comments, blank lines and key ORDER declare the same
/// graph, and treating them as different would strand in-flight provider
/// jobs for a reformat.
#[test]
fn a_cosmetically_edited_protocol_keeps_its_fingerprint() {
    fn protocol_of(src: &str) -> corvid_ast::ProviderProtocolDecl {
        let file = parse_file_src(src);
        file.decls
            .iter()
            .find_map(|decl| match decl {
                Decl::Connector(connector) => connector.operations[0].protocol.clone(),
                _ => None,
            })
            .expect("protocol")
    }
    let original = protocol_of(
        r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("KEY"))
    modes: [real]
    operation generate(spec: String) -> String dangerous uses http_write:
        POST "/generations" body spec
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations/{id}"
            every: 30s
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#,
    );
    // Same graph: reordered keys, reordered status/terminal lists,
    // reordered transitions, an added comment, and extra blank lines.
    let reformatted = protocol_of(
        r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("KEY"))
    modes: [real]

    operation generate(spec: String) -> String dangerous uses http_write:
        POST "/generations" body spec
        async:
            # the provider finishes this out of band
            initial: queued
            statuses: [failed, completed, queued]

            terminal: [failed, completed]
            idempotency: intent via header "Idempotency-Key"
            deadline_target: failed
            deadline: 600s
            every: 30s
            poll GET "/generations/{id}"
            on_protocol_change: refuse
            state queued:
                on failed -> failed
                on completed -> completed
                on queued -> queued
"#,
    );
    assert_eq!(
        original.fingerprint(),
        reformatted.fingerprint(),
        "a reformat must not read as drift"
    );
}

/// A durable intent key that never leaves the process cannot make a
/// submit exactly-once: only the provider can recognise a repeat, and
/// only if it was given something to recognise. Corvid cannot guess which
/// header a provider honours, and guessing wrong fails SILENTLY, so the
/// transport is declared and omitting it is a compile error.
#[test]
fn a_protocol_without_an_idempotency_transport_is_a_compile_error() {
    let src = r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("KEY"))
    modes: [real]
    operation generate(spec: String) -> String dangerous uses http_write:
        POST "/generations" body spec
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent
            poll GET "/generations"
            every: adaptive
            on_protocol_change: refuse
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#;
    let (_, errors) = parse_file_errs(src);
    let text = format!("{errors:?}");
    assert!(
        text.contains("via header"),
        "the error must name the missing declaration; got: {text}"
    );
    assert!(
        text.contains("duplicate the work"),
        "the error must say WHY it is required; got: {text}"
    );
}

/// Only values the runtime can execute completely are accepted.
#[test]
fn an_unknown_resume_posture_is_rejected() {
    let src = r#"
connector video:
    timeout: 10s
    redirects: never
    published: no
    base_url: "https://api.example.com"
    auth: bearer(secret("KEY"))
    modes: [real]
    operation generate(spec: String) -> String dangerous uses http_write:
        POST "/generations" body spec
        async:
            statuses: [queued, completed, failed]
            initial: queued
            terminal: [completed, failed]
            deadline: 600s
            deadline_target: failed
            idempotency: intent via header "Idempotency-Key"
            poll GET "/generations"
            every: adaptive
            on_protocol_change: migrate
            state queued:
                on queued -> queued
                on completed -> completed
                on failed -> failed
"#;
    let (_, errors) = parse_file_errs(src);
    let text = format!("{errors:?}");
    assert!(
        text.contains("refuse") && text.contains("resume"),
        "the error must name the values that ARE executable; got: {text}"
    );
}

#[test]
fn parses_connector_header_and_basic_auth() {
    let src = "connector svc:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://svc.example.com\"
    auth: header(\"X-Api-Key\", secret(\"API_KEY\"))
    operation ping() -> Pong:
        GET \"/ping\"
";
    let file = parse_file_src(src);
    let c = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Connector(c) => Some(c),
            _ => None,
        })
        .unwrap();
    match c.auth.as_ref().unwrap() {
        corvid_ast::ConnectorAuth::Header { name, value } => {
            assert_eq!(name, "X-Api-Key");
            assert_eq!(value.name, "API_KEY");
        }
        other => panic!("expected header auth, got {other:?}"),
    }
}

#[test]
fn connector_secret_must_not_be_a_literal() {
    // A bare string where a `secret(...)` is required is a parse error —
    // credentials are never literals.
    let src = "connector svc:
    timeout: 10s
    redirects: never
    published: no
    base_url: \"https://svc.example.com\"
    auth: bearer(\"raw-token\")
    operation ping() -> Pong:
        GET \"/ping\"
";
    let tokens = crate::lex(src).expect("lex");
    let (_file, errors) = crate::parse_file(&tokens);
    assert!(
        !errors.is_empty(),
        "a literal credential must be a parse error"
    );
}

#[test]
fn parses_identity_roles_block_and_default_role() {
    let src = "identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed(\"public\")
        default_role: member
    roles:
        admin: \"user:read, user:write\"
        member: \"user:read\"
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    assert_eq!(id.roles.len(), 2);
    assert_eq!(id.roles[0].name, "admin");
    assert_eq!(
        id.roles[0].permissions,
        vec!["user:read".to_string(), "user:write".to_string()]
    );
    assert_eq!(id.roles[1].name, "member");
    assert_eq!(id.roles[1].permissions, vec!["user:read".to_string()]);
    assert_eq!(
        id.provisioning.as_ref().unwrap().default_role.as_deref(),
        Some("member")
    );
}

#[test]
fn parses_provisioning_claim_mapping_with_allowlist() {
    let src = "identity users:
    provider google
    provisioning:
        first_login: open
        tenant: from_claim(\"org_id\") allow \"acme, globex\"
";
    let file = parse_file_src(src);
    let id = file
        .decls
        .iter()
        .find_map(|d| match d {
            Decl::Identity(i) => Some(i),
            _ => None,
        })
        .unwrap();
    let prov = id.provisioning.as_ref().expect("provisioning parsed");
    match &prov.tenant {
        corvid_ast::TenantAssignment::ClaimMapping { claim, allowlist } => {
            assert_eq!(claim, "org_id");
            assert_eq!(allowlist, &vec!["acme".to_string(), "globex".to_string()]);
        }
        other => panic!("expected claim mapping, got {other:?}"),
    }
}



#[test]
fn shown_as_keeps_the_label_separate_from_the_key_and_rule() {
    let (file, errors) = parse_file_errs(
        "type Expense:\n    @json(key: \"valueEur\")\n    value_eur: Int shown as \"Value (€)\" where between(1, 2000)\n    shown: String\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
    let corvid_ast::Decl::Type(expense) = &file.decls[0] else { panic!("expected Expense") };
    assert_eq!(expense.fields[0].label.as_deref(), Some("Value (€)"));
    assert_eq!(expense.fields[0].json_key.as_deref(), Some("valueEur"));
    assert!(expense.fields[0].refinement.is_some());
    assert!(expense.fields[1].label.is_none());
    for bad in ["shown \"Note\"", "shown as note", "shown as \"A\" shown as \"B\""] {
        assert!(!parse_file_errs(&format!("type Expense:\n    note: String {bad}\n")).1.is_empty(), "{bad}");
    }
}

/// B01: `@json(key: "...")` on a field and `@json(case: ...)` before a
/// type, in either order with `public`; a variant payload field takes no
/// attribute, because its value travels by position.
#[test]
fn json_keys_parse_on_fields_and_types() {
    let (file, errors) = parse_file_errs(
        "@json(case: camel)\ntype Order:\n    order_id: Int\n    @json(key: \"ID\")\n    legacy_id: String\n\npublic @json(case: kebab)\ntype Tag:\n    created_at: String\n\n@json(case: pascal)\npublic type Note:\n    body: String\n",
    );
    assert!(errors.is_empty(), "{errors:?}");
    let types: Vec<&corvid_ast::TypeDecl> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            corvid_ast::Decl::Type(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(types[0].json_case, Some(corvid_ast::JsonCase::Camel));
    assert_eq!(types[0].fields[0].json_key, None);
    assert_eq!(types[0].fields[1].json_key.as_deref(), Some("ID"));
    assert_eq!(types[1].json_case, Some(corvid_ast::JsonCase::Kebab));
    assert_eq!(types[1].visibility, corvid_ast::Visibility::Public);
    assert_eq!(types[2].json_case, Some(corvid_ast::JsonCase::Pascal));
    assert_eq!(types[2].visibility, corvid_ast::Visibility::Public);

    let first_error = |src: &str| {
        let (_, errors) = parse_file_errs(src);
        errors.first().map(|e| format!("{:?}", e.kind)).unwrap_or_default()
    };
    let snake = first_error("@json(case: snake)\ntype T:\n    a: Int\n");
    assert!(snake.contains("`camel`, `pascal` or `kebab`"), "{snake}");
    let field_case = first_error("type T:\n    @json(case: camel)\n    a: Int\n");
    assert!(field_case.contains("goes before the `type`"), "{field_case}");
    let type_key = first_error("@json(key: \"x\")\ntype T:\n    a: Int\n");
    assert!(type_key.contains("goes on a field"), "{type_key}");
    let twice = first_error("type T:\n    @json(key: \"a\")\n    @json(key: \"b\")\n    x: Int\n");
    assert!(twice.contains("one `@json(key:"), "{twice}");
    let variant = first_error("type T:\n    | Full(@json(key: \"max\") limit: Int)\n");
    assert!(variant.contains("travels by position"), "{variant}");
}
