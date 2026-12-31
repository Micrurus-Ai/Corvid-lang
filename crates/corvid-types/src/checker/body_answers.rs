//! A body that says it returns a value returns one.
//!
//! A body whose last line is reached and is not a `return` hands its caller
//! nothing. The interpreter then stopped at the first use of the value, in
//! the caller, and a built program stopped with no message. The commonest
//! case is a last line that is the answer and is not returned:
//!
//! ```text
//! agent name_of(id: Int) -> String:
//!     match id:
//!         1 -> "one"
//!         _ -> "other"
//! ```
//!
//! Whether the end is reached is what the flow of the body says
//! (`value_before_read.rs`). A body with no `return` at all, and no `?`
//! that hands an `Err` or a `None` back, can never answer, and is an error. One that returns on some paths may be correct
//! where the compiler cannot see it, so it is a warning for the period
//! `docs/stability.md` gives, then an error.

use super::Checker;
use crate::errors::{TypeError, TypeErrorKind, TypeWarning, TypeWarningKind};
use crate::types::Type;
use corvid_ast::{visit::walk_block, Block, Expr, Stmt};

impl Checker<'_> {
    /// Call at the end of `body`, before its flow is left.
    pub(super) fn check_body_answers(&mut self, body: &Block) {
        let Some(answer) = self.current_return.clone() else { return };
        // A stream ends where its body does, and nothing is an answer too.
        if matches!(answer.bare(), Type::Nothing | Type::Unknown | Type::Stream(_)) || !self.flow_reaches_here() {
            return;
        }
        let Some(last) = body.stmts.last() else { return };
        let (mut returns, mut hands_back) = (false, false);
        walk_block(
            body,
            &mut |stmt| returns |= matches!(stmt, Stmt::Return { .. } | Stmt::Yield { .. }),
            &mut |expr| hands_back |= matches!(expr, Expr::TryPropagate { .. }),
        );
        let returns = returns || hands_back;
        let answer = self.type_name(&answer);
        if returns {
            self.warnings.push(TypeWarning::new(TypeWarningKind::BodyMayNotAnswer { answer }, last.span()));
        } else {
            let last_is_a_value = matches!(last, Stmt::Expr { .. });
            self.errors.push(TypeError::new(TypeErrorKind::BodyNeverAnswers { answer, last_is_a_value }, last.span()));
        }
    }
}
