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
- **OpenAPI and the clients wait for pc.** Both are in pc's area. The OpenAPI change (each status listed with the `Err` schema, a case marked `400` sharing the response with a refused input through `anyOf`) is written and tested locally, and offered to pc with the client change.
- The range rule lives in the checker (`a_case_may_name`), the only place that decides it. Once a program compiles, every status it names is allowed.

## Tested

- `corvid-abi` lib 136 (three new tests: a case's status, no marked case, a conflict). `corvid-types` lib 763 (two new: each refused status and why; every allowed status kept). `corvid-public-json` 97 (new: a case's status survives the plan, and a plan without one is unchanged). `corvid-ir` 53, `corvid-vm` 349, `corvid-prompt-format` 7, `corvid-codegen-cl` lib 78.
- The runtime test that holds the checker's 422 to the shared rule. The error reference test (regenerated for E0749). `a_status_no_server_answers_is_warned`, `messages_name_no_internal_tasks`, and the two-server `a_json_route_that_returns_an_error_answers_its_status`.

## Not tested

- OpenAPI and the clients reading a case's status: not in this change.
- An imported error type's cases: the contract lookup for slice 2 matches declarations in the file, which a type the driver copies in may not be. Slice 2 checks it.
