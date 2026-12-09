//! Which agents are streaming agents: an agent whose body `yield`s makes
//! its stream by running, as its reader asks for items (native streamed
//! prompts NS-6b). The ownership pass, the call lowering and the native
//! ability scan all ask this one rule.

use corvid_ir::{IrAgent, IrBlock, IrStmt};

/// Whether `agent`'s body yields anywhere, outside a lambda.
pub fn agent_yields(agent: &IrAgent) -> bool {
    block_yields(&agent.body)
}

fn block_yields(block: &IrBlock) -> bool {
    block.stmts.iter().any(|stmt| match stmt {
        IrStmt::Yield { .. } => true,
        IrStmt::If { then_block, else_block, .. } => block_yields(then_block) || else_block.as_ref().is_some_and(block_yields),
        IrStmt::For { body, .. } | IrStmt::While { body, .. } | IrStmt::Atomic { body, .. } => block_yields(body),
        IrStmt::Let { .. }
        | IrStmt::Destructure { .. }
        | IrStmt::Return { .. }
        | IrStmt::Parallel { .. }
        | IrStmt::Approve { .. }
        | IrStmt::Expr { .. }
        | IrStmt::Assign { .. }
        | IrStmt::Break { .. }
        | IrStmt::Continue { .. }
        | IrStmt::Pass { .. }
        | IrStmt::Dup { .. }
        | IrStmt::Drop { .. } => false,
    })
}
