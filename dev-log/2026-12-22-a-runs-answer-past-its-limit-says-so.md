# A run's answer past what a run keeps says so

Readiness item 301, issue #1193.

**What was wrong.** Under `corvid serve`, a run of an action that is not a stream read the action's answer with `axum::body::to_bytes(.., 8 MB).unwrap_or_default()`. An answer over 8 MB failed that read, which was taken as no bytes, and the run kept `""`. A test run on the code before this change confirmed it: ten one-megabyte model answers through `summarize_each` ended the run `succeeded` with `{"status": 200, "body": ""}`.

**Decisions.**

- The answer is read to its end and counted, keeping its bytes only while they fit. Past 8 MB the result body is `{"answer_not_kept": "<sentence>", "answer_bytes": N}`, with no part of the answer, so no cut-off answer is taken for the whole. It is the same shape as a streamed run's `items_not_kept` and `items_sent` (#1187).
- The run's state and `result.status` stay what the action answered. The action did answer; only the run could not keep it.
- The sentence gives the size in megabytes rounded up to a tenth, so an answer one byte over never reads as "8.0 MB, more than the 8 MB". The exact size is in `answer_bytes`.
- An answer whose body cannot be read to its end (not seen; an in-memory reply has no read error today) says that instead, with `answer_bytes_read`, never `""`.
- The rule and its words are in `corvid_runtime::kept_answer`, beside `streamed_result`, for a built server's runs when they exist. Its limit is `streamed_result::ITEMS_KEPT_LIMIT_BYTES`, so a run keeps one size of answer, streamed or not. `action_runs::RESULT_LIMIT_BYTES` is gone. Transient and durable runs both read through `action_runs::reply_result`, so both are fixed in one place.

**Tested.** See the pull request.
