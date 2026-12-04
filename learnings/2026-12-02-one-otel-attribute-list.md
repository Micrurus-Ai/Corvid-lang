# 2026-12-02: OpenTelemetry spans carry the same attributes from either exporter

Spans sent through the OpenTelemetry SDK and spans written by the JSON export now carry the same keys and types. Effects are always `corvid.effect_ids`, duration is `corvid.latency_ms`, and cost is `corvid.cost_usd` as exact text. Tenant, actor, data classes, tokens and model fields are on both.

A dashboard or alert built on one exporter's keys works with the other. If yours used the SDK's old `corvid.duration_ms` or `corvid.effects`, switch to `corvid.latency_ms` and `corvid.effect_ids`.
