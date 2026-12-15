### The activity feed's answers live in the runtime, for both servers

**Why.** A built server is about to serve actions (issue #656), and a person must be able to read what those actions did. `corvid serve` answered `GET /__activity` and `GET /__activity/<id>` inside its axum handlers, so a built server's runner could only have answered them from a second copy. This change moves the answers to one place first, as the sign-in answers moved before the built server served sign-in.

**What changed.**
- `corvid_runtime::activity_feed` gives the feed's answers from a verified tenant and person: the list, one entry, `404 unknown_activity`, `500 activity_unavailable`, the default of 50 entries, and the `Cache-Control: private, no-store` every answer carries.
- `Execution::answered` and `Execution::failed_to_answer` in `corvid_runtime::activity` hold the rule that turns a run's reply into what the entry records: a declared error is kept as that error alone, and any other failure as the sentence the caller was given.
- `serve_cmd/activity_log.rs` checks the session and adapts the answer to axum. Undo, confirmations and approvals stay where they were.

**A change a caller can see.** A `limit` on `GET /__activity` that is not a whole number was axum's plain-text 400. It is now `400 {"error":"invalid_query","detail":"query param `limit`: `many` is not a whole number"}`, the shape every other refused query field has. This is not in 0.2.4.

**Three tiers.** The backend holds the record; the interface's history page and an assistant's person read it through the same two routes; and after this change a deployed built server can give the same record without a second implementation.

**Proof.** Unit tests in `activity_feed.rs` (newest first, `limit` and `before`, the refused `limit`, another person's entry not found). `crates/corvid-cli/tests/serve_activity.rs` asserts the list's `limit` and the refused one under `corvid serve`.
