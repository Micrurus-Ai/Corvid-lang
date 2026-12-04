# 2026-12-02: A `traces:` block can send each finished run to a collector

**What shipped (lineage L4, [proposal](../docs/proposals/lineage-from-runs.md); grammar agreed by frontend development, review item 9).**
- **The syntax:** `traces:` takes `export: otlp(env("OTEL_EXPORTER_OTLP_ENDPOINT"))`. The parser refuses a written address, so each deployment names its own collector.
- **One path for every tier:** `corvid_runtime::run_export::RunExporter` reads a finished run's trace, projects it with `lineage_from_trace`, redacts it with the production policy, and posts OTLP/HTTP JSON to `<base>/v1/traces` and `<base>/v1/metrics` through the existing exporter.
- **`corvid serve`** exports each request's run after answering it, in a background task, so the response never waits. A failure is reported and the request is unaffected.
- **A compiled binary** exports its run at shutdown. Its embedded `traces:` declaration (L5) carries the variable.
- **Unset variable:** an unset or empty variable stops the program at start, naming it.
- **Without `export:`** nothing is sent, whatever the environment holds. Sending what people did to another system is the source's decision.
- **Docs:** the grammar reference, the observability guide and the proposal.
- **Tests:**
  - serve end to end: a local collector receives the request's run at `/v1/traces`, naming its route, and an unset variable stops the server by name;
  - the runtime's export and trace-directory tests;
  - the syntax suite with the grammar drift check.
