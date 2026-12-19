# A built server serves approvals

A program with `@approval` now builds with `corvid build --target=server`. A request that reaches `approve` waits for a reviewer, as under `corvid serve`. A reviewer uses the same `/__approvals` addresses: list the waiting approvals, read one, approve or deny it. The person who made the request reads where it stands, and what it returned once approved. Every answer is the same JSON `corvid serve` gives, and either server can decide what the other queued, given the same data directory.

Not yet: the reviewer's pages. A browser that asks a built server for them gets `501 page_answers_not_built`; use `corvid serve` to review in a browser, or ask for JSON (`Accept: application/json`).
