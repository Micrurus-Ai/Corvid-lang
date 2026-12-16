//! One decision at a time per approval.
//!
//! Approving runs the held request before the queue records the decision,
//! so that a request that fails stays pending and can be approved again.
//! Without a claim, two decisions arriving together both saw `pending`:
//! two approvals each ran the request, and a denial could land while an
//! approval was still running it. A reviewer's decision takes the claim
//! for its approval first and holds it until the decision is recorded; a
//! second decision meanwhile is told one is in progress.
//!
//! The claim lives in this server process. What holds two servers on one
//! data directory apart is the decision begun in the approval queue's own
//! store (`begun_decision.rs`); this note is taken first, and is what tells
//! a decision this server is making from one it began and never ended.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// The approvals a decision is being made on right now.
#[derive(Default)]
pub(super) struct DecisionClaims {
    deciding: Mutex<HashSet<String>>,
}

/// A held claim; dropping it lets the next decision in.
pub(super) struct DecisionClaim {
    claims: Arc<DecisionClaims>,
    id: String,
}

impl DecisionClaims {
    /// Claim the approval `id`, or `None` when a decision on it is in
    /// progress.
    pub(super) fn claim(self: &Arc<Self>, id: &str) -> Option<DecisionClaim> {
        let mut deciding = self.deciding.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        deciding.insert(id.to_string()).then(|| DecisionClaim { claims: Arc::clone(self), id: id.to_string() })
    }
}

impl Drop for DecisionClaim {
    fn drop(&mut self) {
        self.claims.deciding.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_waits_for_the_first_to_end() {
        let claims = Arc::new(DecisionClaims::default());
        let first = claims.claim("a").expect("free");
        assert!(claims.claim("a").is_none(), "one decision at a time");
        assert!(claims.claim("b").is_some(), "another approval is its own");
        drop(first);
        assert!(claims.claim("a").is_some(), "free again once the decision ended");
    }
}
