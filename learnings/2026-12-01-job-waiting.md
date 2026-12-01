# 2026-12-01: a durable job can wait for hours without holding a worker

A durable job whose call answers later, such as a provider's batch, now waits in the `provider_wait` state. Its worker is freed, no attempt is used, and the job runs again at the time the call named. When it does, every model and tool call it already made is served from its journal, so nothing is paid for or done twice. `corvid jobs explain --job <id>` shows why the job is waiting and when it runs next.

This is the waiting step under `with batch` (batch requests BR-3), which comes next.
