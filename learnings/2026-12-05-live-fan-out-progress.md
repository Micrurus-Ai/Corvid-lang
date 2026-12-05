# 2026-12-05: live progress for a running action in the browser

Wrap the action button and its status and result elements in a region with `data-corvid-form-region data-corvid-form-progress` to follow a signed-in action. Each group reports its own running, completed, errored and cancelled branches. A reconnect reads the same run. Queued and waiting batch actions keep the form subscribed. Durable runs retain their group counts across server restarts. Add a stable region `id` and `data-corvid-form-resume` to make its page URL reopen the same authorized run. After success, failure or cancellation, the form shows the action's HTTP status and JSON body. [Runnable form](scripts/fan_out_progress.cor) and [Action form reference](docs/reference/cli.md)

