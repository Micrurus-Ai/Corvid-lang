# Built servers answer retried calls once

**Status:** proposed 2026-12-22 by the Mac session. No grammar change. One of the open parts of [native callers](native-callers.md).

A server that declares `retries answered for: 24 hours` keeps each action call's answer for that long, by person, action and `Idempotency-Key`. A retry with the same key and the same input gets the kept answer, marked `Idempotent-Replayed: true`, and the action does not run again ([action runs](../reference/action-runs.md#retrying-a-call-safely)). `corvid serve` does this. `corvid build --target server` refuses the program: "`retries answered for:` keeps answers for retried calls under `corvid serve` only for now". A built server answers any key `400 retries_not_declared`.

## The program

```corvid
server board:
    retries answered for: 24 hours

action move_card(caller: Caller, card: Int, to: String) -> String requires authenticated:
    ...
```

Both servers must give the same answers:
- the first call runs and is answered;
- a retry with the same key and input gets the same status and body, with `Idempotent-Replayed: true`, and the action does not run again;
- the same key with another input answers `422 idempotency_key_reused`;
- a retry while the first call runs answers `409 retry_in_progress`;
- a key on an action that needs no sign-in answers `400 retries_need_sign_in`;
- a malformed key answers `400 invalid_idempotency_key`.

## The design

- **One store, safe across processes.** Serve's `serve_cmd/answered_calls.rs` moves to `corvid_runtime::answered_calls`, as a pure move agreed with the serve side. The input's hash and the key's check move with it, so both servers compute them once. A built server runs each request in its own process, and serve's `arrive` reads and then writes under one in-process lock. Two processes could both see a key as new and both run the action. So `arrive` becomes one immediate transaction, in its own commit, before the built server uses it. Serve's answers do not change, and it gains the same safety if two of its processes ever share a data directory.
- **The runner decides.** After the caller is checked and the input decoded, the runner reads the key and computes the hash. It calls `arrive` on the store in the data directory, at the path serve uses (one function names it).
  - A refusal is answered with serve's status and body.
  - A kept answer is answered through the runner's answer envelope, which gains a `headers` field, with `Idempotent-Replayed: true` added.
  - A first call runs, and the runner tells the server which call to keep, on the stream the server already reads for what the run says.
- **The server keeps the answer.** The server composes the answer as it does now. When the runner named a call to keep, the server keeps the answer's status, headers except `Set-Cookie`, and body. It does this through a short runner mode, as it already ends an activity entry, and the mode calls the store's `answer`. A server that is stopped before it keeps an answer leaves the key held for ten minutes, as under serve.
- **The build stops refusing** a program that declares `retries answered for:`.

## Alternatives

- **The server keeps the store itself.** The server does not know the caller, which only the runner checks, and the store's code would have to be generated into every server. Rejected.
- **The runner keeps the answer it printed.** The runner does not see the answer's final headers, which the server adds. A replay must give back what the first caller got. Rejected.

## Three tiers

- **Interface:** a form that is sent twice after a lost connection is answered once, from either server.
- **AI:** an assistant that retries an action through its grant gets the same protection. An assistant's calls are the same action calls.

## Out of scope

Run receipts (`Prefer: respond-async`): a built server does not give them yet, so a retried run start is not covered here.

## Native code

The store is runtime code both servers call. The runner and the generated server pass the call to keep through channels they already share.
