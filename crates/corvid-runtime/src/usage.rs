use crate::llm::TokenUsage;
use corvid_decimal::Decimal;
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
    /// The known spend, in dollars, exactly (exact money EM-1): $0 when
    /// `cost_known` is false.
    pub cost_usd: Decimal,
    /// Whether the call's cost is known: the model is priced, or its
    /// provider bills nothing. An unpriced call to a billed provider's model
    /// costs an unknown amount, never $0 (model prices MP-3).
    pub cost_known: bool,
    /// The provider reported no tokens, so they were bounded by bytes (the
    /// prompt's and the reply's): `cost_usd` is then an upper bound, which a
    /// budget is charged, never $0 (stream budgets SB-1). `cost_known` stays
    /// false: no provider said.
    pub cost_bounded: bool,
    pub local: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LlmUsageTotals {
    pub calls: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
    /// The known spend of the calls whose cost is known, exactly.
    pub cost_usd: Decimal,
    /// Calls whose cost is unknown, which `cost_usd` leaves out.
    pub unknown_cost_calls: u64,
}

impl LlmUsageTotals {
    /// One call added: its tokens, and its cost by [`Self::add_cost`].
    fn add(&mut self, record: &LlmUsageRecord) {
        self.calls += 1;
        self.prompt_tokens += record.prompt_tokens;
        self.completion_tokens += record.completion_tokens;
        self.total_tokens += record.total_tokens;
        self.add_cost(record);
    }

    /// Adds a call's spend exactly. A call of unknown cost is counted
    /// apart; so is one whose cost would carry the total past an exact
    /// amount, so the total is never wrong, only incomplete, and says so.
    pub(crate) fn add_cost(&mut self, record: &LlmUsageRecord) {
        match known_total(self.cost_usd, record) {
            Some(total) => self.cost_usd = total,
            None => self.unknown_cost_calls += 1,
        }
    }
}

/// `total` plus `record`'s known cost, exactly; `None` when the cost is
/// unknown or the sum is past an exact amount.
pub(crate) fn known_total(total: Decimal, record: &LlmUsageRecord) -> Option<Decimal> {
    if !record.cost_known {
        return None;
    }
    total.checked_add(&record.cost_usd).ok()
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
            totals.entry(key).or_insert_with(LlmUsageTotals::default).add(record);
        }
        totals
    }

    /// Every call this ledger holds, added up: what one run spent, when the
    /// ledger is that run's own (`Runtime::with_run_usage`).
    pub fn totals(&self) -> LlmUsageTotals {
        let mut totals = LlmUsageTotals::default();
        for record in self.records.lock().unwrap().iter() {
            totals.add(record);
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

    fn money(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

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
            cost_usd: money("0.25"),
            cost_known: true,
            cost_bounded: false,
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
            cost_usd: Decimal::ZERO,
            cost_known: true,
            cost_bounded: false,
            local: true,
        });

        let totals = ledger.totals_by_provider();
        assert_eq!(totals["openai"].calls, 1);
        assert_eq!(totals["openai"].total_tokens, 15);
        assert_eq!(totals["openai"].cost_usd, money("0.25"));
        assert_eq!(totals["ollama"].calls, 1);
        assert_eq!(totals["ollama"].cost_usd, Decimal::ZERO);
    }

    /// An unpriced call is counted apart, never added as $0 (model prices
    /// MP-3): the known spend stays what is known.
    #[test]
    fn a_call_of_unknown_cost_is_counted_apart_from_the_known_spend() {
        let ledger = LlmUsageLedger::new();
        let call = |cost_usd: Decimal, cost_known: bool| LlmUsageRecord {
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
            cost_bounded: false,
            local: false,
        };
        ledger.record(call(money("0.25"), true));
        ledger.record(call(Decimal::ZERO, false));
        ledger.record(call(Decimal::ZERO, false));
        let totals = &ledger.totals_by_provider()["openai"];
        assert_eq!((totals.calls, totals.cost_usd, totals.unknown_cost_calls), (3, money("0.25"), 2));
        let summary = crate::observe::runtime_observation_summary(&ledger.records(), &[]);
        assert_eq!((summary.cost_usd, summary.unknown_cost_calls), (money("0.25"), 2));
    }

    /// A long run's total is exact: a hundred thousand calls of $0.00045
    /// are $45, not $44.99999999999 (exact money EM-1).
    #[test]
    fn a_long_runs_total_is_exact() {
        let ledger = LlmUsageLedger::new();
        for _ in 0..100_000 {
            ledger.record(LlmUsageRecord {
                ts_ms: 1,
                prompt: "a".to_string(),
                model: "gpt".to_string(),
                provider: Some("openai".to_string()),
                adapter: None,
                privacy_tier: None,
                prompt_tokens: 1000,
                completion_tokens: 500,
                total_tokens: 1500,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                cost_usd: money("0.00045"),
                cost_known: true,
                cost_bounded: false,
                local: false,
            });
        }
        assert_eq!(ledger.totals_by_provider()["openai"].cost_usd, money("45"));
        let summary = crate::observe::runtime_observation_summary(&ledger.records(), &[]);
        assert_eq!(summary.cost_usd, money("45"));
        let float_total: f64 = std::iter::repeat(0.00045_f64).take(100_000).sum();
        assert_ne!(float_total, 45.0, "the float sum this replaces drifts");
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
