# A returned error is answered one way

Readiness item 267, slice 2 of [an action that fails says so in its status](../docs/proposals/an-action-that-fails-says-so-in-its-status.md), approved by the owner with that proposal on 2026-12-16.

## What was wrong

Both servers answer a returned `Err` `422`, or `409` for a conflict, by `action_status::of_returned_error`. Three other places said something else:

1. **OpenAPI** listed `200` with the whole `Result`, no `422` or `409`, and, for an error choice whose cases carry `@status(code)`, one response per code with `E` as its schema, which is not the body sent and a status no server answers.
2. **The generated TypeScript client** threw a `CorvidError` for a `422` or `409`, so a caller who declared a `Result` and wrote the `match` for it never saw its `Err`.
3. **The generated Python client** returned an `Err` for any refused answer whose body held an `err` field, whatever the status.

## What changed

- The rule moved from `corvid-runtime` to `corvid-abi` (`corvid_abi::action_status`), beside the contract. `corvid-runtime` re-exports it under the same path, so both servers, including the native code generator, call the same function unchanged; no native file was edited.
- The contract gives each route that answers `json` and each action a `returned_error_status`, read by that function from the type the checker resolved.
- OpenAPI reads it (`add_answers`): `200` with the `Ok` case, the status with the `Err` case. A case's `@status` is no longer listed. A route or action that cannot return an error lists neither status.
- The TypeScript generator passes the status to `CorvidClient.action` and in each route's shape (`returnedErrorStatus`); the client resolves that answer to the `Err` when its body is one, and throws every other refusal.
- The Python generator passes `returned_error_status=`; the client returns the `Err` only for that status.
- The book's section [A route or an action that returns an error](../docs/book/12-errors.md#a-route-or-an-action-that-returns-an-error) is the one place that says all of this; the guide for other languages and the invention pages point at it.

## Decisions

- **`@status`: not advertised, rather than answered.** Answering a case's `@status` needs the built server to pick a status from the value at run time, which is native work. Until both servers answer it, OpenAPI does not list it. The contract and the TypeScript `Meta` table still carry the number the author wrote, with a comment in the generated code that no server answers with it, since removing them would break programs that read them.
- **The contract carries the status, the clients do not compute it.** One function decides, at contract time; every reader reads the field. A second rule over type-name strings in the generator would be a copy that can drift.
- **Swift and Kotlin** write types only and make no calls, so they have nothing to read.

## Three tiers

Backend: one function decides the status. Interface: the browser client gets the typed `Err` it declared. AI: an assistant already receives the typed value; nothing changes for it.

## Found

- A built server does not serve `/openapi.json`; only `corvid serve` does. Filed for the readiness list (PR body).
- No server answers a case's `@status(code)`, and the compiler accepts it without saying so. Filed for the readiness list (PR body) as the widening of this narrowing.
