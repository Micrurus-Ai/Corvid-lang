//! Outline a returning block once, before choosing an execution engine.
//! Only reads of enclosing locals and the selected payload cross the call.
use super::*;

impl Lowerer<'_> {
    pub(super) fn synthetic_id(&self) -> DefId {
        let id = self.next_synthetic_def_id.get();
        self.next_synthetic_def_id.set(id + 1);
        DefId(id)
    }

    pub(super) fn lower_arm_body(&self, arm: &corvid_ast::MatchArm) -> IrExpr {
        let value = self.lower_expr(&arm.body);
        if arm.origin != corvid_ast::ArmOrigin::Returning
            || !matches!(value.kind, IrExprKind::Match { .. })
        {
            return value;
        }
        let mut bound = Vec::new();
        let mut reads = std::collections::BTreeMap::new();
        crate::for_each_subexpr(&value, &mut |expr| match &expr.kind {
            IrExprKind::Local { local_id, .. } => {
                reads.entry(*local_id).or_insert_with(|| expr.clone());
            }
            IrExprKind::Match { arms, .. } => {
                for arm in arms {
                    arm.pattern.bound_locals(&mut bound);
                }
            }
            _ => {}
        });
        for id in bound {
            reads.remove(&id);
        }
        let args: Vec<_> = reads.into_values().collect();
        let params = args
            .iter()
            .map(|arg| {
                let IrExprKind::Local { local_id, name } = &arg.kind else {
                    unreachable!()
                };
                IrParam {
                    local_id: *local_id,
                    name: name.clone(),
                    ty: arg.ty.clone(),
                    refinement: None,
                    span: arg.span,
                }
            })
            .collect();
        let id = self.synthetic_id();
        let name = format!("__match_arm__{}", id.0);
        let ty = value.ty.clone();
        let span = arm.span;
        self.arm_helpers.borrow_mut().push(IrAgent {
            id,
            name: name.clone(),
            params,
            return_ty: ty.clone(),
            span,
            extern_abi: None,
            cost_budget: None,
            wrapping_arithmetic: self.wrapping_arithmetic,
            is_replayable: false,
            pure_fn: true,
            retry_max_attempts: None,
            retry_backoff_ms: None,
            idempotency_key_param: None,
            body: block(value),
            borrow_sig: None,
        });
        IrExpr {
            kind: IrExprKind::Call {
                kind: IrCallKind::Agent { def_id: id },
                callee_name: name,
                args,
            },
            ty,
            span,
        }
    }
}

// Restore the local and conditional statements after checking their
// binding scopes and result types with the ordinary match rules.
fn block(value: IrExpr) -> IrBlock {
    let span = value.span;
    let mut stmts = Vec::new();
    if let IrExprKind::Match {
        scrutinee,
        mut arms,
    } = value.kind
    {
        let last = arms.pop().expect("a returning arm has a result");
        if let IrPattern::At { local_id, name, .. } = last.pattern {
            stmts.push(IrStmt::Let {
                local_id,
                name,
                ty: scrutinee.ty.clone(),
                value: *scrutinee,
                span,
            });
            stmts.extend(block(last.body).stmts);
        } else {
            let first = arms.pop().expect("both conditional results");
            stmts.push(IrStmt::If {
                cond: *scrutinee,
                then_block: block(first.body),
                else_block: Some(block(last.body)),
                span,
            });
        }
    } else {
        stmts.push(IrStmt::Return {
            value: Some(value),
            span,
        });
    }
    IrBlock { stmts, span }
}
