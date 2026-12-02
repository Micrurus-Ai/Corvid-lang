# 2026-12-02: Both OpenTelemetry exporters send the same span attributes

**What changed.** The JSON export (`otel_export`, through `otel_schema::lineage_to_otel_span`) and the SDK export (`otel_sdk_export::corvid_span_attributes`) each built their own attribute list, so a collector saw different keys depending on the exporter:

| | JSON export | SDK export |
| --- | --- | --- |
| Effects | `corvid.effect_ids` | `corvid.effects` |
| Duration | `corvid.latency_ms`, sent twice (as text and as an integer) | `corvid.duration_ms` |
| Tenant, actor, data classes, tokens, model fields | sent | left out |
| `corvid.cost_usd` | exact text | a float |
| A kind such as `parallel_branch` | `parallelbranch` | `parallel_branch` |

`otel_schema::span_attributes` is now the one list, typed (`Text`, `Int`, `Float`), and both exporters render it. The names the docs already promised win (`corvid.effect_ids`, `corvid.latency_ms`), cost stays exact text as the exact-money work decided, and an attribute with no value is left out on both.

**Tests:**
- `both_exporters_send_the_same_attribute_keys` holds the two exporters to the same keys, the kind's spelling and the exact cost.
- The SDK test now requires `corvid.latency_ms` and `corvid.effect_ids` in place of `corvid.duration_ms`.

**Found.** The JSON export sent `corvid.latency_ms` twice, with two types. It is now sent once, as an integer.
