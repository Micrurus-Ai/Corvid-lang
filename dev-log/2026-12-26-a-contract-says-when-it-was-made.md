# A served contract says when it was made

Readiness item 354. A served contract's `generated_at` read `"unknown"`: `corvid serve`, `corvid contract` and `corvid dev` read `CORVID_BUILD_DATE` from the running environment, and that variable exists only while `corvid` itself is compiled.

## Decision

Written in [what a contract's `generated_at` means](../docs/proposals/what-a-contracts-generated-at-means.md). The field is when the contract was made from the source, RFC 3339 UTC to the second; `SOURCE_DATE_EPOCH` replaces the clock when set, and a malformed one is refused by name. Dropping the field breaks readers the stability page protects; a digest in a field named for a time would mislead; corvid's own build date is already `compiler_version` and answers a different question.

## What changed

- `corvid_driver::contract_generated_at` (`crates/corvid-driver/src/contract_time.rs`) is the one rule. `serve_cmd.rs`, `contract_cmd.rs` (`app`, `openapi`, `corvid-ai`) and `dev_cmd.rs` call it in place of reading `CORVID_BUILD_DATE`.
- `corvid serve` calls it once at start, before it binds, so the contract's time is the same in every answer and a bad `SOURCE_DATE_EPOCH` stops the server from starting.
- A built server (item 348, on the Mac session's branch) should call the same function when `corvid build` makes the contract it embeds, in place of the empty one `build/mod.rs` passes for its internal reads. Its time is then the build's, and two servers of one program differ in this field only.

## Found

- The 2026-12-26 OpenAPI dev-log entry said `corvid serve` "stamps [its contract] with its start time". It did not: it stamped `"unknown"`. It does now.
- The ABI descriptor of a built library keeps its fixed `1970-01-01T00:00:00Z`. It is reproducible as it is; left alone.

## Tested

- `contract_time` unit tests (4): the clock to the second, `SOURCE_DATE_EPOCH` in its place, an empty value as unset, a malformed or out-of-range value refused by name.
- `crates/corvid-cli/tests/contract_generated_at.rs` (4), through a real `corvid serve` and `corvid contract app`: the served time parses as RFC 3339 UTC, falls between just before the server started and just after it listened, and is the same in two requests a second apart; `SOURCE_DATE_EPOCH=1700000000` is served as `2023-11-14T22:13:20Z`; a malformed one stops the server with the message; two runs of `corvid contract app` under it write the same bytes. Run against the old `serve_cmd.rs`, the two served-contract tests failed and the refusal test's server started and ran on (the test now fails after 60 seconds in that case, where it first hung).

## Not tested

- `corvid dev`'s console documents: the same function, read in the code, not run.
- A built server's contract: not built yet (item 348).
