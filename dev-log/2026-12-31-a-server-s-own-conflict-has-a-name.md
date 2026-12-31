# A server's own conflict has a name in the clients

## What it is

An action that returns a `Conflict` answers it with `409`. A server also answers a retry with `409`: `retry_in_progress` while the first call runs, and `call_stopped_part_way` when it stopped before it answered. The generated clients told the two kinds apart already, by the body. No test held that, and a caller had to read the name out of the raw body.

## Decisions

- **`code` on both errors, the server's own word.** The clients list no names of their own, so a new refusal needs no change in them. `code` says in its own description what to do about the two retry names, where an editor shows it.
- **No new class of error for a stopped call.** `except CorvidHTTPError` and `instanceof CorvidError` keep catching every refusal.
- **An error nobody caught says why in TypeScript too,** as it does in Python: its message ends with the server's name and sentence.

## Found and not built here

The generated Python client has no way to send an `Idempotency-Key`, and the TypeScript client can only send one with every call it makes. A key for one call belongs on the generated method of an action that takes one, which the contract says (`retry_key`).

## Tested

On Windows. `a_servers_own_conflict_is_not_an_actions_answer` for the generated Python client, and `scripts/verify_client_package.py` for the packed TypeScript one: with status `409`, a returned `Conflict` is the action's `Err`, the two retry refusals are thrown with their name, and a body with no name has none. `scripts/verify_react_package.py`, the tests of `corvid-abi`, the command's tests that generate a client, the page scripts' tests, `verify --corpus` and the launch check pass.

## Not tested

A stopped call on a real server through a generated client: a server of the test's own gives the body that #1737's tests hold both servers to. Linux and macOS, before the pull request's own run.
