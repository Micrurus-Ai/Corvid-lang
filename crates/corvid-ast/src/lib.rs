//! Corvid AST types.
//!
//! This crate defines the shape of a parsed `.cor` file. The parser
//! produces values of these types; the type checker, IR lowering, and
//! code generator consume them.
//!
//! See `ARCHITECTURE.md` §5 for the high-level design.

pub mod decl;
pub mod effect;
pub mod expr;
pub mod float_arith;
pub mod int_arith;
pub mod model_capability;
mod model_methods;
pub mod image_ceiling;
pub mod model_price;
pub mod prompt_template;
pub mod media_formats;
pub mod replay_expr;
pub mod span;
pub mod spelling;
pub mod token_limit;
pub mod stmt;
pub mod ty;
pub mod visit;

pub use decl::*;
pub use effect::*;
pub use expr::*;
pub use float_arith::{checked_float_arith, FloatArithFault};
pub use int_arith::{checked_int_arith, IntArithFault};
/// The kinds of outage a `try ... else failure -> ...` fallback tells
/// apart; defined beside the trace that records them.
pub use corvid_trace_schema::FailureKind;
pub use model_capability::*;
pub use image_ceiling::{declared_image_token_ceiling, image_token_ceiling, largest_image_token_ceiling};
pub use model_price::*;
pub use media_formats::*;
pub use replay_expr::*;
pub use span::*;
pub use token_limit::{call_token_limit, declared_max_tokens, declared_max_tokens_in, MODEL_MAX_TOKENS_FIELD};
pub use stmt::*;
pub use ty::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// Convenience: a dummy span for tests that don't care about locations.
    fn sp() -> Span {
        Span::new(0, 0)
    }

    fn id(name: &str) -> Ident {
        Ident::new(name, sp())
    }

    fn ty_named(name: &str) -> TypeRef {
        TypeRef::Named {
            name: id(name),
            span: sp(),
        }
    }

    /// Build the AST for `examples/refund_bot.cor` by hand. This proves the
    /// v0.1 AST can represent the entire canonical example.
    #[test]
    fn can_build_refund_bot_ast() {
        // tool get_order(id: String) -> Order
        let get_order = ToolDecl {
            breaker: None,
            retired: None,
            name: id("get_order"),
            params: vec![Param {
                name: id("id"),
                ty: ty_named("String"),
                refinement: None,
                ownership: None,
                span: sp(),
            }],
            return_ty: ty_named("Order"),
            return_ownership: None,
            effect: Effect::Safe,
            effect_row: EffectRow::default(),
            visibility: Visibility::Private,
            span: sp(),
        };

        // tool issue_refund(id: String, amount: Float) -> Receipt dangerous
        let issue_refund = ToolDecl {
            breaker: None,
            retired: None,
            name: id("issue_refund"),
            params: vec![
                Param {
                    name: id("id"),
                    ty: ty_named("String"),
                    refinement: None,
                    ownership: None,
                    span: sp(),
                },
                Param {
                    name: id("amount"),
                    ty: ty_named("Float"),
                    refinement: None,
                    ownership: None,
                    span: sp(),
                },
            ],
            return_ty: ty_named("Receipt"),
            return_ownership: None,
            effect: Effect::Dangerous,
            effect_row: EffectRow::default(),
            visibility: Visibility::Private,
            span: sp(),
        };

        // agent refund_bot(ticket: Ticket) -> Decision:
        //     order = get_order(ticket.order_id)
        //     decision = decide_refund(ticket, order)
        //     if decision.should_refund:
        //         approve IssueRefund(order.id, order.amount)
        //         issue_refund(order.id, order.amount)
        //     return decision

        let order_let = Stmt::Let {
            name: id("order"),
            ty: None,
            value: Expr::Call {
                callee: Box::new(Expr::Ident {
                    name: id("get_order"),
                    span: sp(),
                }),
                args: vec![Expr::FieldAccess {
                    target: Box::new(Expr::Ident {
                        name: id("ticket"),
                        span: sp(),
                    }),
                    field: id("order_id"),
                    span: sp(),
                }],
                span: sp(),
            },
            span: sp(),
        };

        let approve_stmt = Stmt::Approve {
            action: Expr::Call {
                callee: Box::new(Expr::Ident {
                    name: id("IssueRefund"),
                    span: sp(),
                }),
                args: vec![
                    Expr::FieldAccess {
                        target: Box::new(Expr::Ident {
                            name: id("order"),
                            span: sp(),
                        }),
                        field: id("id"),
                        span: sp(),
                    },
                    Expr::FieldAccess {
                        target: Box::new(Expr::Ident {
                            name: id("order"),
                            span: sp(),
                        }),
                        field: id("amount"),
                        span: sp(),
                    },
                ],
                span: sp(),
            },
            by: None,
            span: sp(),
        };

        let refund_bot = AgentDecl {
            name: id("refund_bot"),
            retired: None,
            extern_abi: None,
            params: vec![Param {
                name: id("ticket"),
                ty: ty_named("Ticket"),
                refinement: None,
                ownership: None,
                span: sp(),
            }],
            return_ty: ty_named("Decision"),
            return_ownership: None,
            body: Block {
                stmts: vec![
                    order_let,
                    Stmt::If {
                        cond: Expr::FieldAccess {
                            target: Box::new(Expr::Ident {
                                name: id("decision"),
                                span: sp(),
                            }),
                            field: id("should_refund"),
                            span: sp(),
                        },
                        then_block: Block {
                            stmts: vec![approve_stmt],
                            span: sp(),
                        },
                        else_block: None,
                        span: sp(),
                    },
                ],
                span: sp(),
            },
            effect_row: EffectRow::default(),
            constraints: Vec::new(),
            attributes: Vec::new(),
            visibility: Visibility::Private,
            action: None,
            span: sp(),
        };

        let file = File {
            decls: vec![
                Decl::Tool(get_order),
                Decl::Tool(issue_refund),
                Decl::Agent(refund_bot),
            ],
            span: sp(),
        };

        assert_eq!(file.decls.len(), 3);
    }

    #[test]
    fn effect_variants_exist() {
        let _ = Effect::Safe;
        let _ = Effect::Dangerous;
    }

    #[test]
    fn binary_ops_roundtrip_through_serde() {
        let op = BinaryOp::And;
        let s = serde_json::to_string(&op).unwrap();
        let decoded: BinaryOp = serde_json::from_str(&s).unwrap();
        assert_eq!(op, decoded);
    }
}

/// Maximum number of function invocations during a single model conversation.
pub const MAX_PROMPT_TOOL_CALLS: usize = 8;

/// The words every engine refuses a function-calling prompt with when it
/// returns anything but `String`.
pub const FUNCTION_PROMPT_MUST_RETURN_STRING: &str = "a function-calling prompt must return String";
