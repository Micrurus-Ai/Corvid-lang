# A returned refusal is typed as it arrives

## What it is

A call whose error is the built-in `Refused` was typed in the generated clients as if its `Err` came back. It never does: the server answers `400` with a refused input's body, and the client throws. The call is now typed as its `Ok` alone, and `CorvidError.refused` in TypeScript and `CorvidHTTPError.refused` in Python give each refused value, typed. This is readiness item 807; the choice and its alternatives are in [the proposal](../docs/proposals/a-returned-refusal-in-a-generated-client.md).

## Decisions

- **The type changes, not the answer.** The client cannot tell a value the action refused from an input the server refused first, because both servers answer them alike on purpose.
- **One rule says which calls these are.** OpenAPI already had it. It moved beside the status rule (`action_status::returns_a_refusal`), and both clients ask it.
- **The entries' keys are held to the server's.** A test fails if the server writes a key either client does not name.

## Tested

On Windows:

- `a_generated_client_reads_a_refusal`: one Python script against `corvid serve` and a built server, with the same lines from both. A value the action refused, an input refused first, two values at once, a route, and an ordinary `Err`, which is still returned.
- `corvid-abi`: the types both clients generate, the entries' keys, and `mypy --strict` and pyright over a caller that reads `error.refused`.
- `scripts/verify_client_package.py`: `error.refused` in the installed TypeScript package on Node, for a refusal and for another error.

## Not tested

- The generated TypeScript client against a live server that refuses. Its answer is a stand-in with the server's keys; item 723 covers running it live.
- macOS.
