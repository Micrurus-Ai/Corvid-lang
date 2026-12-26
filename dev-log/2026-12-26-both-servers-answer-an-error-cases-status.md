# Both servers answer an error case's status

Readiness item 340, slice 2, from [the proposal](../docs/proposals/an-error-case-chooses-its-status.md). It closes the item.

## What changed

- `ReturnedErrorStatus::for_answer(&json)` gives the status for an answer: the case's own when the answer is a returned case that names one, else the error type's. `action_status::cases_in(&[IrType])` gives the cases of a lowered program.
- **`corvid serve`** answers with `for_answer` on the body it already encoded. Desktop agreed it goes in this pull request, so both servers switch together.
- **A built server**: the route table gives each entry its `returned_error`. `corvid_route_answered` and `corvid_action_answered` read it from the table and lost their status argument, and the codegen's map of statuses by agent is gone. One source.
- **The contract** reads each declared case's status, so `returned_error_status_by_case`, OpenAPI and the clients (all from slice 1) list them.
- **W0703 is retired.** Its warning kind, checker emission and tests are gone. Its code is listed under retired codes, never to be reused. The constant the runtime test held against the checker went with it.
- The book, the proof row and the catalog say what is answered now. A release-notes heading says what changes in a correct program. The note for W0703, never in a stable release, is removed.

## Decisions

- **The case is read from the answer's public JSON, not from the native tag word.** Both servers already produce that JSON with one encoder, so one function reads it for both and nothing new goes in the binary. This replaced the proposal's plan, and the proposal says so.
- **How a run is recorded does not depend on the status.** While checking the `5xx` point, I found the proposal said a returned case is recorded "returned, not failed". In fact every returned error, `422` included, is recorded `failed` with its error value. That's outside this change, so the proposal is corrected and the point raised with Desktop.

## Tested

- New `an_error_case_is_answered_with_its_status`. One program with cases marked `404` and `503` and one unmarked, on a route and an action, plus a route whose error is a `String`. It runs under `corvid serve` and as a built server: each status and body is the same on both, and both servers' `/openapi.json` list `404`, `422` and `503`.
- `a_cases_status_is_checked_where_it_is_written` (renamed from the W0703 test): an allowed status builds with no warning, and `302` stops `check` and `build` at the attribute with E0749.
- `corvid-abi` lib 142 (new: the status read from an answer, written and read back for a built server). `corvid-types` lib 761. The error reference test, regenerated with W0703 retired. `a_json_route_that_returns_an_error_answers_its_status`.
- `corvid tour --topic application-surface` was run by hand: it says "typed error enums with @status codes", which is true, and shows no warning.

## Not tested

- A held request (`@approval`) that returns a case: the status after approval is not changed by this work.
- An imported error type's cases: the contract reads declarations in the file.
- The page scripts that read `response.ok` against a case's status: Desktop runs those.
