use crate::llm::TokenUsage;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub struct LlmUsageRecord {
    pub ts_ms: u64,
    pub prompt: String,
    pub model: String,
    pub provider: Option<String>,
    pub adapter: Option<String>,
    pub privacy_tier: Option<String>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// Prompt tokens the provider read from, and wrote to, its prompt
    /// cache, as it reports them.
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The known spend, in dollars: $0 when `cost_known` is false.
    pub cost_usd: f64,
    /// Whether the call's cost is known: the model is priced, or its
    /// provider bills nothing. An unpriced call to a billed provider's model
    /// costs an unknown amount, never $0 (model prices MP-3).
    pub cost_known: bool,
    pub local: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LlmUsageTotals {
    pub calls: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// The known spend of the calls whose cost is known.
    pub cost_usd: f64,
    /// Calls whose cost is unknown, which `cost_usd` leaves out.
    pub unknown_cost_calls: u64,
}

#[derive(Clone, Default)]
pub struct LlmUsageLedger {
    records: Arc<Mutex<Vec<LlmUsageRecord>>>,
}

impl LlmUsageLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&self, record: LlmUsageRecord) {
        self.records.lock().unwrap().push(record);
    }

    pub fn records(&self) -> Vec<LlmUsageRecord> {
        self.records.lock().unwrap().clone()
    }

    pub fn totals_by_provider(&self) -> BTreeMap<String, LlmUsageTotals> {
        let records = self.records.lock().unwrap();
        let mut totals = BTreeMap::new();
        for record in records.iter() {
            let key = record
                .provider
                .clone()
                .unwrap_or_else(|| "unknown".to_string());
            let entry = totals.entry(key).or_insert_with(LlmUsageTotals::default);
            entry.calls += 1;
            entry.prompt_tokens += record.prompt_tokens;
            entry.completion_tokens += record.completion_tokens;
            entry.total_tokens += record.total_tokens;
            if !record.cost_known {
                entry.unknown_cost_calls += 1;
            } else if record.cost_usd.is_finite() && record.cost_usd > 0.0 {
                entry.cost_usd += record.cost_usd;
            }
        }
        totals
    }
}

pub fn normalized_total_tokens(usage: TokenUsage) -> u64 {
    if usage.total_tokens > 0 {
        usage.total_tokens as u64
    } else {
        usage.prompt_tokens as u64 + usage.completion_tokens as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_ledger_totals_by_provider() {
        let ledger = LlmUsageLedger::new();
        ledger.record(LlmUsageRecord {
            ts_ms: 1,
            prompt: "a".to_string(),
            model: "gpt".to_string(),
            provider: Some("openai".to_string()),
            adapter: Some("openai".to_string()),
            privacy_tier: Some("hosted".to_string()),
            prompt_tokens: 10,
            completion_tokens: 5,
            total_tokens: 15,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_usd: 0.25,
            cost_known: true,
            local: false,
        });
        ledger.record(LlmUsageRecord {
            ts_ms: 2,
            prompt: "b".to_string(),
            model: "llama".to_string(),
            provider: Some("ollama".to_string()),
            adapter: Some("ollama".to_string()),
            privacy_tier: Some("local".to_string()),
            prompt_tokens: 3,
            completion_tokens: 4,
            total_tokens: 7,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_usd: 0.0,
            cost_known: true,
            local: true,
        });

        let totals = ledger.totals_by_provider();
        assert_eq!(totals["openai"].calls, 1);
        assert_eq!(totals["openai"].total_tokens, 15);
        assert_eq!(totals["openai"].cost_usd, 0.25);
        assert_eq!(totals["ollama"].calls, 1);
        assert_eq!(totals["ollama"].cost_usd, 0.0);
    }

    /// An unpriced call is counted apart, never added as $0 (model prices
    /// MP-3): the known spend stays what is known.
    #[test]
    fn a_call_of_unknown_cost_is_counted_apart_from_the_known_spend() {
        let ledger = LlmUsageLedger::new();
        let call = |cost_usd: f64, cost_known: bool| LlmUsageRecord {
            ts_ms: 1,
            prompt: "a".to_string(),
            model: "gpt".to_string(),
            provider: Some("openai".to_string()),
            adapter: Some("openai".to_string()),
            privacy_tier: None,
            prompt_tokens: 10,
            completion_tokens: 5,
            total_tokens: 15,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            cost_usd,
            cost_known,
            local: false,
        };
        ledger.record(call(0.25, true));
        ledger.record(call(0.0, false));
        ledger.record(call(0.0, false));
        let totals = &ledger.totals_by_provider()["openai"];
        assert_eq!((totals.calls, totals.cost_usd, totals.unknown_cost_calls), (3, 0.25, 2));
        let summary = crate::observe::runtime_observation_summary(&ledger.records(), &[]);
        assert_eq!((summary.cost_usd, summary.unknown_cost_calls), (0.25, 2));
    }

    #[test]
    fn normalized_total_tokens_falls_back_to_input_plus_output() {
        assert_eq!(
            normalized_total_tokens(TokenUsage {
                prompt_tokens: 4,
                completion_tokens: 6,
                total_tokens: 0,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            }),
            10
        );
    }
}
