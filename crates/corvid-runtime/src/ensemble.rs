use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct EnsembleVoteOutcome {
    pub winner: String,
    pub agreement_rate: f64,
}

/// An ensemble answer's confidence and tokens, which a prompt's
/// `min_confidence` and `max_tokens` are held to. The one rule both tiers
/// use.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnsembleMeasure {
    pub confidence: f64,
    pub tokens: u64,
}

/// What an ensemble's answer measures: the lowest member's confidence
/// times the share of members that agreed, and every member's tokens
/// together. When the members disagreed and a model decided
/// (`escalated`), its confidence is the answer's, and its tokens are
/// added. `members` is each member's confidence and tokens.
pub fn ensemble_measure(members: &[(f64, u64)], agreement_rate: f64, escalated: Option<(f64, u64)>) -> EnsembleMeasure {
    let lowest = members.iter().map(|(confidence, _)| *confidence).fold(1.0_f64, f64::min);
    let tokens: u64 = members.iter().map(|(_, tokens)| *tokens).sum();
    match escalated {
        Some((confidence, used)) => EnsembleMeasure { confidence, tokens: tokens + used },
        None => EnsembleMeasure { confidence: lowest * agreement_rate, tokens },
    }
}

pub fn majority_vote(results: &[String]) -> EnsembleVoteOutcome {
    debug_assert!(
        !results.is_empty(),
        "majority_vote requires at least one result"
    );

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for result in results {
        *counts.entry(result.clone()).or_default() += 1;
    }

    let (winner, winner_count) = counts
        .into_iter()
        .max_by(|(left_text, left_count), (right_text, right_count)| {
            left_count
                .cmp(right_count)
                .then_with(|| right_text.cmp(left_text))
        })
        .expect("counts cannot be empty");

    EnsembleVoteOutcome {
        agreement_rate: winner_count as f64 / results.len() as f64,
        winner,
    }
}

pub fn weighted_vote(results: &[String], weights: &[f64]) -> EnsembleVoteOutcome {
    debug_assert!(
        !results.is_empty(),
        "weighted_vote requires at least one result"
    );
    debug_assert_eq!(
        results.len(),
        weights.len(),
        "weighted_vote requires one weight per result"
    );

    let mut counts: BTreeMap<String, f64> = BTreeMap::new();
    let mut total_weight = 0.0_f64;
    for (result, weight) in results.iter().zip(weights.iter()) {
        let weight = weight.max(0.0);
        total_weight += weight;
        *counts.entry(result.clone()).or_default() += weight;
    }

    if total_weight <= f64::EPSILON {
        return majority_vote(results);
    }

    let (winner, winner_weight) = counts
        .into_iter()
        .max_by(|(left_text, left_count), (right_text, right_count)| {
            left_count
                .partial_cmp(right_count)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| right_text.cmp(left_text))
        })
        .expect("counts cannot be empty");

    EnsembleVoteOutcome {
        agreement_rate: winner_weight / total_weight,
        winner,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn majority_vote_picks_plurality() {
        let outcome = majority_vote(&[
            "alpha".to_string(),
            "beta".to_string(),
            "alpha".to_string(),
        ]);
        assert_eq!(
            outcome,
            EnsembleVoteOutcome {
                winner: "alpha".to_string(),
                agreement_rate: 2.0 / 3.0,
            }
        );
    }

    #[test]
    fn majority_vote_breaks_ties_alphabetically() {
        let outcome = majority_vote(&[
            "zulu".to_string(),
            "alpha".to_string(),
        ]);
        assert_eq!(
            outcome,
            EnsembleVoteOutcome {
                winner: "alpha".to_string(),
                agreement_rate: 0.5,
            }
        );
    }

    #[test]
    fn weighted_vote_uses_weights_and_breaks_ties_alphabetically() {
        let outcome = weighted_vote(
            &["alpha".to_string(), "beta".to_string(), "beta".to_string()],
            &[0.9, 0.2, 0.2],
        );
        assert_eq!(
            outcome,
            EnsembleVoteOutcome {
                winner: "alpha".to_string(),
                agreement_rate: 0.9 / 1.3,
            }
        );

        let tie = weighted_vote(&["zulu".to_string(), "alpha".to_string()], &[1.0, 1.0]);
        assert_eq!(tie.winner, "alpha");
    }

    #[test]
    fn an_ensemble_measures_its_lowest_member_by_its_agreement_and_every_answers_tokens() {
        let members = [(0.9, 5), (0.6, 7), (0.8, 4)];
        let agreed = super::ensemble_measure(&members, 2.0 / 3.0, None);
        assert!((agreed.confidence - 0.4).abs() < 1e-12, "{agreed:?}");
        assert_eq!(agreed.tokens, 16);
        // A model that decided a disagreement gives its own confidence,
        // and its tokens are added.
        let decided = super::ensemble_measure(&members, 2.0 / 3.0, Some((0.95, 9)));
        assert_eq!(decided, super::EnsembleMeasure { confidence: 0.95, tokens: 25 });
    }
}
