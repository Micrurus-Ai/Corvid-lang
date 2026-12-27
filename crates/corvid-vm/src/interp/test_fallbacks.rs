//! Test reporting only. A missing recording belongs to one evaluation,
//! even if several calls return the same answer. Keep its notice with the
//! fallback's answer, and with what only computing makes from it (a
//! `Some(...)` around it, a `match` on it, a calc called with it), until
//! the test checks that value. A notice nothing settles is said in full:
//! the question asked and the line to paste.

use super::{IrExpr, IrExprKind, LocalId, Span};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub(super) struct Notice {
    /// What the recorded answers said: when they had no answer, the
    /// question asked and the line to paste; when the prompt's type
    /// refused the answer they had, the reason and the line to correct.
    message: String,
    expected: AtomicBool,
}

// The last copy can disappear on an early error, an overwrite or at the
// end of a test. All three must announce an unchecked answer exactly once.
// Outside a test nothing keeps a copy, so the notice is said at once.
impl Drop for Notice {
    fn drop(&mut self) {
        if !self.expected.load(Ordering::Relaxed) {
            eprintln!("{}", corvid_runtime::llm::recorded::fallback_notice(&self.message));
        }
    }
}

type Answer = Option<Arc<Notice>>;

#[derive(Default)]
pub(super) struct Fallbacks {
    last: Option<(Span, Arc<Notice>)>,
    locals: HashMap<LocalId, Arc<Notice>>,
    returned: Answer,
}

impl Fallbacks {
    pub(super) fn answer(&self, expr: &IrExpr) -> Answer {
        match &expr.kind {
            IrExprKind::Local { local_id, .. } => self.locals.get(local_id).cloned(),
            IrExprKind::TryRetry { .. } | IrExprKind::Call { .. } => self
                .last
                .as_ref()
                .filter(|(span, _)| *span == expr.span)
                .map(|(_, notice)| notice.clone()),
            // The answer wrapped, or chosen between by its shape: still a
            // value the fallback decided. An arm that takes another
            // fallback loses a scrutinee that was a call (`last` moves
            // on), and that notice is said.
            IrExprKind::OptionSome { inner } | IrExprKind::ResultOk { inner } | IrExprKind::ResultErr { inner } => self.answer(inner),
            IrExprKind::Match { scrutinee, .. } => self.answer(scrutinee),
            _ => None,
        }
    }

    pub(super) fn bind(&mut self, local: LocalId, expr: &IrExpr) {
        match self.answer(expr) {
            Some(notice) => {
                self.locals.insert(local, notice);
            }
            None => {
                self.locals.remove(&local);
            }
        }
    }

    /// `local` now holds a value made from the answer (`answer += "!"`,
    /// `answer.title = ...`), not the answer itself: checking it checks
    /// something else, so the notice stays owed.
    pub(super) fn forget(&mut self, local: LocalId) {
        self.locals.remove(&local);
    }

    pub(super) fn returning(&mut self, expr: &IrExpr) {
        self.returned = self.answer(expr);
    }

    pub(super) fn received(&mut self, span: Span, child: &mut Self) {
        self.last = child.returned.take().map(|notice| (span, notice));
    }

    /// The call at `span` was a calc given a fallback's answer. A calc
    /// only computes, so what it returns is decided by that answer:
    /// checking it settles the notice, as checking the answer does.
    pub(super) fn computed_from(&mut self, span: Span, notice: Arc<Notice>) {
        self.last = Some((span, notice));
    }

    pub(super) fn begin_try(&mut self) {
        self.last = None;
    }

    pub(super) fn answered(&mut self, span: Span, notice: Notice) {
        self.last = Some((span, Arc::new(notice)));
    }
}

impl Notice {
    pub(super) fn new(message: &str) -> Self {
        Self {
            message: message.into(),
            expected: AtomicBool::new(false),
        }
    }
}

/// A comparison between two fallback answers supplies no independent
/// expectation. Neither does comparing a local with itself.
pub(super) fn checked_equal(left: Answer, right: Answer) {
    if let (Some(notice), None) | (None, Some(notice)) = (left, right) {
        notice.expected.store(true, Ordering::Relaxed);
    }
}
