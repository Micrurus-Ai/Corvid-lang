//! The run-time `@budget` stop, as every tier states it.
//!
//! The interpreter's `BudgetExceeded` error and native code's stop at the
//! same point print this one message, so a program stops with the same
//! words wherever it runs.

/// The message for a spend of `used` dollars passing a budget of `budget`.
pub fn budget_exceeded_message(budget: f64, used: f64) -> String {
    format!("budget exceeded: used ${used:.4} over budget ${budget:.4}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_names_the_spend_and_the_budget() {
        assert_eq!(budget_exceeded_message(0.5, 0.6), "budget exceeded: used $0.6000 over budget $0.5000");
    }
}
