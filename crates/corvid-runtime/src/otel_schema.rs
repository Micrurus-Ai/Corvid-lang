//! OpenTelemetry semantic mapping for Corvid lineage events.
//!
//! This module owns names and field mapping only. The exporter transport lands
//! in the next slice so schema conformance can be tested independently from any
//! collector dependency.

use crate::lineage::LineageEvent;

pub const OTEL_SCHEMA_VERSION: &str = "corvid.otel.v1";

#[derive(Debug, Clone, PartialEq)]
pub struct OtelSpanMapping {
    pub name: String,
    pub attributes: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtelMetricMapping {
    pub name: &'static str,
    pub unit: &'static str,
    pub description: &'static str,
}

/// One span attribute's value, typed as OpenTelemetry carries it.
#[derive(Debug, Clone, PartialEq)]
pub enum OtelAttributeValue {
    Text(String),
    Int(u64),
    Float(f64),
}

impl OtelAttributeValue {
    /// The value as text, for a consumer that reads every attribute as a
    /// string.
    pub fn to_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => format!("{value:.6}"),
        }
    }
}

/// Every attribute a lineage span carries, with its name and type: the one
/// list both exporters render (the JSON export in `otel_export` and the
/// SDK export in `otel_sdk_export`), so a collector sees the same keys
/// whichever exporter sent the span. An attribute with no value (empty
/// text, a zero cost, a confidence of zero) is left out, so a query on a
/// key's presence means the value was set.
pub fn span_attributes(event: &LineageEvent) -> Vec<(&'static str, OtelAttributeValue)> {
    use OtelAttributeValue::{Float, Int, Text};
    let text = |value: &str| Text(value.to_string());
    let mut attributes = vec![
        ("corvid.schema", text(OTEL_SCHEMA_VERSION)),
        ("corvid.trace_id", text(&event.trace_id)),
        ("corvid.span_id", text(&event.span_id)),
        ("corvid.parent_span_id", text(&event.parent_span_id)),
        ("corvid.kind", text(event.kind.as_str())),
        ("corvid.name", text(&event.name)),
        ("corvid.status", text(event.status.as_str())),
        ("corvid.replay_key", text(&event.replay_key)),
        ("corvid.idempotency_key", text(&event.idempotency_key)),
        ("corvid.tenant_id", text(&event.tenant_id)),
        ("corvid.actor_id", text(&event.actor_id)),
        ("corvid.guarantee_id", text(&event.guarantee_id)),
        ("corvid.effect_ids", Text(event.effect_ids.join(","))),
        ("corvid.approval_id", text(&event.approval_id)),
        ("corvid.data_classes", Text(event.data_classes.join(","))),
        // Every digit, as text (exact money XM-3); left out for no spend.
        ("corvid.cost_usd", Text(if event.cost_usd.is_zero() { String::new() } else { event.cost_usd.to_string() })),
        ("corvid.tokens_in", Int(event.tokens_in)),
        ("corvid.tokens_out", Int(event.tokens_out)),
        ("corvid.started_ms", Int(event.started_ms)),
        ("corvid.ended_ms", Int(event.ended_ms)),
        ("corvid.latency_ms", Int(event.latency_ms)),
        ("corvid.model_id", text(&event.model_id)),
        ("corvid.model_fingerprint", text(&event.model_fingerprint)),
        ("corvid.prompt_hash", text(&event.prompt_hash)),
        ("corvid.retrieval_index_hash", text(&event.retrieval_index_hash)),
        ("corvid.input_fingerprint", text(&event.input_fingerprint)),
        ("corvid.output_fingerprint", text(&event.output_fingerprint)),
        ("corvid.redaction_policy_hash", text(&event.redaction_policy_hash)),
    ];
    if event.confidence.is_finite() && event.confidence != 0.0 {
        attributes.push(("corvid.confidence", Float(event.confidence)));
    }
    attributes.extend(db_timing_attributes(event).into_iter().map(|(key, value)| (key, Int(value))));
    attributes.retain(|(_, value)| !matches!(value, Text(text) if text.is_empty()));
    attributes
}

/// A span's name and its attributes as text.
pub fn lineage_to_otel_span(event: &LineageEvent) -> OtelSpanMapping {
    OtelSpanMapping {
        name: format!("{} {}", event.kind.as_str(), event.name).to_lowercase(),
        attributes: span_attributes(event).into_iter().map(|(key, value)| (key.to_string(), value.to_text())).collect(),
    }
}

/// A `Db` span's time in the database, as integer microseconds:
/// `corvid.db.wait_us` (waiting for a connection or a turn to write) and
/// `corvid.db.statement_us` (running its statements). Both exporters
/// call this, so they name and include them the same way. Empty for any
/// other span, and for a `Db` span with no recorded timing.
pub fn db_timing_attributes(event: &LineageEvent) -> Vec<(&'static str, u64)> {
    if event.kind != crate::lineage::LineageKind::Db || (event.db_wait_us == 0 && event.db_statement_us == 0) {
        return Vec::new();
    }
    vec![("corvid.db.wait_us", event.db_wait_us), ("corvid.db.statement_us", event.db_statement_us)]
}

pub fn required_otel_metrics() -> Vec<OtelMetricMapping> {
    vec![
        metric("corvid.request.count", "1", "Backend request count"),
        metric(
            "corvid.request.duration_ms",
            "ms",
            "Backend request latency",
        ),
        metric("corvid.request.error.count", "1", "Backend request errors"),
        metric("corvid.job.count", "1", "Durable job count"),
        metric("corvid.job.retry.count", "1", "Durable job retries"),
        metric("corvid.llm.call.count", "1", "LLM call count"),
        metric("corvid.llm.tokens", "tokens", "LLM token usage"),
        metric("corvid.llm.cost_usd", "USD", "LLM cost"),
        metric("corvid.tool.call.count", "1", "Tool call count"),
        metric("corvid.tool.error.count", "1", "Tool call errors"),
        metric("corvid.approval.created.count", "1", "Created approvals"),
        metric("corvid.approval.approved.count", "1", "Approved approvals"),
        metric("corvid.approval.denied.count", "1", "Denied approvals"),
        metric("corvid.approval.expired.count", "1", "Expired approvals"),
        metric("corvid.db.query.count", "1", "Database query count"),
        metric(
            "corvid.guarantee.violation.count",
            "1",
            "Contract guarantee violations",
        ),
        metric("corvid.replay.count", "1", "Replay attempts"),
    ]
}

fn metric(name: &'static str, unit: &'static str, description: &'static str) -> OtelMetricMapping {
    OtelMetricMapping {
        name,
        unit,
        description,
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::lineage::{LineageEvent, LineageKind, LineageStatus};

    #[test]
    fn a_database_span_exports_its_wait_and_statement_time_and_others_do_not() {
        let run = LineageEvent::root("trace-1", LineageKind::Agent, "main", 0);
        let mut db = LineageEvent::child(&run, LineageKind::Db, "Shelf.save", 0, 1);
        assert!(db_timing_attributes(&db).is_empty(), "no recorded timing, no attributes");
        db.db_wait_us = 4_200;
        db.db_statement_us = 310;
        assert_eq!(db_timing_attributes(&db), vec![("corvid.db.wait_us", 4_200), ("corvid.db.statement_us", 310)]);
        let mut tool = LineageEvent::child(&run, LineageKind::Tool, "send_email", 1, 1);
        tool.db_wait_us = 1;
        assert!(db_timing_attributes(&tool).is_empty(), "only a database span carries database time");
    }

    #[test]
    fn lineage_span_mapping_includes_required_corvid_attributes() {
        let mut event = LineageEvent::root("trace-1", LineageKind::Tool, "send_email", 1)
            .finish(LineageStatus::Ok, 8);
        event.tenant_id = "tenant-1".to_string();
        event.actor_id = "user-1".to_string();
        event.replay_key = "replay-1".to_string();
        event.guarantee_id = "approval.reachable_entrypoints_require_contract".to_string();
        event.effect_ids = vec!["send_email".to_string()];
        event.approval_id = "approval-1".to_string();
        event.data_classes = vec!["private".to_string()];
        event.cost_usd = corvid_decimal::Decimal::parse("0.02").unwrap();
        event.tokens_in = 11;
        event.tokens_out = 7;

        let mapping = lineage_to_otel_span(&event);
        assert_eq!(mapping.name, "tool send_email");
        let attrs = mapping
            .attributes
            .iter()
            .cloned()
            .collect::<std::collections::BTreeMap<_, _>>();
        for key in [
            "corvid.trace_id",
            "corvid.span_id",
            "corvid.kind",
            "corvid.status",
            "corvid.replay_key",
            "corvid.tenant_id",
            "corvid.actor_id",
            "corvid.guarantee_id",
            "corvid.effect_ids",
            "corvid.approval_id",
            "corvid.data_classes",
            "corvid.cost_usd",
            "corvid.tokens_in",
            "corvid.tokens_out",
            "corvid.latency_ms",
        ] {
            assert!(attrs.contains_key(key), "missing {key}: {attrs:?}");
        }
        assert_eq!(
            attrs["corvid.guarantee_id"],
            "approval.reachable_entrypoints_require_contract"
        );
    }

    #[test]
    fn required_metrics_cover_phase_40_taxonomy() {
        let names = required_otel_metrics()
            .into_iter()
            .map(|metric| metric.name)
            .collect::<std::collections::BTreeSet<_>>();
        for expected in [
            "corvid.request.count",
            "corvid.job.retry.count",
            "corvid.llm.cost_usd",
            "corvid.tool.error.count",
            "corvid.approval.denied.count",
            "corvid.db.query.count",
            "corvid.guarantee.violation.count",
            "corvid.replay.count",
        ] {
            assert!(names.contains(expected), "missing metric {expected}");
        }
    }
}
