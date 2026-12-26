# An error case chooses its status: the shared rule and the range

Readiness item 340, slice 1, from [the proposal](../docs/proposals/an-error-case-chooses-its-status.md).

## What changed

- `corvid_abi::action_status::of_returned_error` takes the cases of the error type (`CasesOf`: each case's name and the status it names) and returns `ReturnedErrorStatus { status, by_case }`, with `for_case` and `statuses`. A `Conflict` has no cases to mark. A reader that has no declarations passes `no_cases`.
- Every caller passes `no_cases` for now: the contract, `corvid serve`'s reply (one line in `serve_cmd/reply.rs`, with Desktop told), and the native route table. So no answer changes.
- `IrEnumVariant` carries `status: Option<u16>`, lowered from `@status`. The decode plan a built program carries writes it only when a case names one, so a plan without `@status` is byte for byte the plan it was.
- The contract has `returned_error_status_by_case` on routes and actions, left out when empty. It is always empty until slice 2.
- The checker refuses a status outside `400`–`599`, and `401` and `407`, as E0749. A status in the range is still warned about with W0703.

## Decisions

- **The contract does not list a case's status yet.** Listing `404` while both servers answer `422` would claim something not built. The contract, `corvid serve` and a built server read the cases in the same change, slice 2. The lookup from declarations to cases is written, and it goes in with that change.
- **OpenAPI and the clients are in this change.** They are pc's files. pc was offline, and the owner said to make them here. OpenAPI lists each status with the `Err` schema, and a case marked `400` shares the response with a refused input through `anyOf`. Both clients are given every status from `action_status::listed_statuses`: one number when there is one, so generated code without `@status` is unchanged. An answer is the typed `Err` only when its body has `tag` `"err"`. Before, any body with an `err` key passed, so a refusal with such a key could have been read as the action's error.
- The range rule lives in the checker (`a_case_may_name`), the only place that decides it. Once a program compiles, every status it names is allowed.

## Tested

- `corvid-abi` lib 136 (three new tests: a case's status, no marked case, a conflict). `corvid-types` lib 763 (two new: each refused status and why; every allowed status kept). `corvid-public-json` 97 (new: a case's status survives the plan, and a plan without one is unchanged). `corvid-ir` 53, `corvid-vm` 349, `corvid-prompt-format` 7, `corvid-codegen-cl` lib 78.
- The runtime test that holds the checker's 422 to the shared rule. The error reference test (regenerated for E0749). `a_status_no_server_answers_is_warned`, `messages_name_no_internal_tasks`, and the two-server `a_json_route_that_returns_an_error_answers_its_status`.

- OpenAPI: a case's status is listed under it with the `Err` body, and a case marked `400` is listed beside the input refusal. The generators: several statuses are passed as a list (TypeScript) and a tuple (Python). The TypeScript client builds with `tsc` 7.1.2. A check against a fake `fetch` gave: a listed `404` or `422` with an `Err` body resolves to it; a `422` with a refusal's body throws; an unlisted `503` throws; a single `422` resolves as before; a `409` not listed throws. `generated_python_client` and `generated_client_output` pass.

## Not tested

- A server answering a case's status to a generated client: no server does yet. Slice 2's two-server test does it.
- The Python client given a tuple of statuses against a server: only the generator's output is tested, plus a compile check. The single-status path runs against `corvid serve` in `generated_python_client`.
- An imported error type's cases: the contract lookup for slice 2 matches declarations in the file, which a type the driver copies in may not be. Slice 2 checks it.
