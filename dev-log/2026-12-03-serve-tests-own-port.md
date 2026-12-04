### Every serve test lets serve choose its port

This was handed over by Desktop after #186. The serve tests chose a free port, released it, then started `corvid serve` on it. A test running in parallel could take the port in between and receive the other test's requests, which is what failed #180's CI. #186 added `corvid serve --listen 127.0.0.1:0`, which prints the bound address, and `serve_support::serve_on_its_own_port`, and moved the durable-run tests onto them.

**Now:** the other 14 files start serve on `127.0.0.1:0` and read the port back.
- `serve_actions`, `serve_action_runs`, `serve_activity`, `serve_activity_undo`, `serve_activity_undo_rows`, `serve_media_routes`, `serve_public_json` and `serve_uploads_on_disk` go through the helper directly. Their startup polling loops and `free_port` helpers are gone.
- `reference_app_writes`, `serve_webhooks`, `serve_held_requests` and `serve_request_traces` build their command without a port. Each test that expects serve to refuse to start spawns it directly and reads its stderr.
- `serve_recorded_answers` reads the port from serve's own banner, because its tests read that banner.
- `serve_smoke` (31 sites) uses a local wrapper over the helper; its restart test takes a new port instead of sleeping for the old one to be released.
- The helper now puts serve's stderr into its panic when serve stops before listening, so a failed start still says why.

The `TcpListener::bind(("127.0.0.1", 0))` sites left are listeners a test keeps open: a fake provider, two upstream proxies and a local OTLP collector.

**Proof:** each changed file's tests pass locally: action runs 5, reference app writes 6, activity undo rows 1, actions 14, media routes 2, activity undo 2, public JSON 4, held requests 4, request traces 4, activity 4, webhooks 4, recorded answers 2, smoke 34. `serve_uploads_on_disk` runs on Linux only and was compile-checked here.
