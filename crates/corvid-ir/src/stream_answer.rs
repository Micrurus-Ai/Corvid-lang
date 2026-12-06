//! Whether a streamed prompt is read from its provider as the answer
//! arrives, or answered whole and delivered as a stream of what it gave.
//! It is a fact of the declaration, so the interpreter and native code
//! both read it here and answer the same prompt the same way.

use crate::types::IrPrompt;

impl IrPrompt {
    /// Whether a prompt that returns a stream declares something only its
    /// whole answer can honour: a clause that chooses its model from the
    /// whole call (`route`, `rollout`, `progressive`, `ensemble`,
    /// `adversarial`), one that hands a weak answer on (`escalate_to`),
    /// or one that acts on the finished answer (`cacheable`, a `judged`
    /// guard, `calibrated`, `cites strictly`).
    ///
    /// Such a prompt is answered whole, with every clause applied as for
    /// any prompt, and its loop reads the answer as one item (or, for
    /// typed items, the items of its list). No clause an author declared
    /// is skipped because the prompt streams.
    pub fn stream_needs_whole_answer(&self) -> bool {
        !self.route.is_empty()
            || self.rollout.is_some()
            || !self.progressive.is_empty()
            || self.ensemble.is_some()
            || self.adversarial.is_some()
            || self.escalate_to.is_some()
            || self.cacheable
            || self.judged_guard.is_some()
            || self.calibrated
            || self.cites_strictly_param.is_some()
    }
}
