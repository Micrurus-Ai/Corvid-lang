# Retried action calls answer once (proposed 2026-12-03)

**Status:** RA-1 built 2026-12-04, after a working day without objection; RA-2 next. Shared grammar and contract surface, sent to frontend development on 2026-12-03.
**Roadmap:** the follow-up the [shared actions](shared-actions.md) proposal names in its non-scope: "Idempotency keys for retried calls".

## The problem

A page posts `move_card` and the connection drops before the answer arrives. Did the card move? The page cannot tell, so it either shows an error for a move that happened or posts again and moves the card twice. For a payment or an order, a second run is a second charge. Every surface has the same gap: the page, the generated client, `corvid act --server`, and an assistant holding a grant. Retrying is unsafe whenever the first attempt's fate is unknown, which on a phone or a flaky network is often.

## The design

```corvid
server shop:
    retries answered for: 24 hours
```

- **The client names the attempt.** A caller sends `Idempotency-Key: <key>` (the header the IETF draft and Stripe use) with `POST /actions/<name>`. A retry of the same call sends the same key.
- **The server answers once.** The first request with a key runs the action and keeps its answer: the status and body, which are already public JSON. A later request from the same person, to the same action, with the same key and the same input, gets the kept answer and does not run the action again. The answer carries `Idempotent-Replayed: true`.
- **Misuse is refused, never guessed.**
  - The same key with a different input answers `422 idempotency_key_reused`.
  - The same key while the first request still runs answers `409 retry_in_progress`; the caller waits and retries.
  - A key on a program that declares no `retries answered for:` answers `400 retries_not_declared`, so a client never believes it is protected when it is not.
- **Declared, because answers are kept.** A kept answer is a copy of a person's data held for the declared time. How long that is, or whether it happens at all, is a privacy and storage decision, so the source states it, as it states `runs kept:`. The duration runs from 1 minute to 720 hours, as a grant's cap does, written as the language's duration literal.
- **Scoped to the caller.** Keys are kept per person (or per grant's person) and per action, so one person's key never answers another's request.
- **Durable runs.** For an action started as a run, the kept answer is the run receipt, so a retried start returns the same run instead of starting a second one.
- **Kept beside the activity history**, in the server's data directory, so a restart keeps them; an in-memory server keeps them in memory, as it keeps its sessions.

## Across the tiers

- **Backend:** one declaration makes every action safe to retry, with no code in any action.
- **Frontend:** the generated TypeScript client makes a key for each call and resends it on a retry, so a page gets this without writing anything; the contract says whether and for how long answers are kept (`retries: {header, kept_seconds}`), so the client sends a key only when the server will honor it. A replayed answer looks exactly like the first.
- **AI:** an assistant calling `POST /actions/<name>` through a grant can retry safely after a timeout, the most common failure of agent tool calls. `corvid act --server` sends a key per invocation, so a retried command does not run twice.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Always on, with a fixed retention | Keeps copies of people's data for a time nobody chose. |
| A per-action line (`retries: answered`) | Retry safety is a property of the transport every action shares; one line per server says it once, and an action that must never be replayed is not a case this needs. |
| Key derived from the input (a hash) | Two deliberate identical calls (two separate moves of the same card) would be merged into one. Only the caller knows whether a call is a retry. |
| Leaving it to each action (check-then-write in the body) | Every author repeats it, and most forget; the revision check already covers stale writes, not duplicate ones. |

## Questions for frontend development

1. `retries answered for: <duration>` in a `server` block, beside `runs kept:` and `runs at once:`. Safe for your parser?
2. The contract gains `retries: {header: "Idempotency-Key", kept_seconds}` on the server. Acceptable?
3. The generated client sends a fresh key per call and the same key on its own retries. Does that fit how pages retry today?

## Slices

- [x] RA-1, built 2026-12-04. Grammar (`retries_answered`), check (`E0733`), the contract's `retries`, and `answered_calls.sqlite` beside the activity history (in memory without a data directory), swept at start. As built, beyond the design above:
  - **An action that needs no sign-in refuses a key** (`400 retries_need_sign_in`): its callers cannot be told apart, so one caller's key could be answered with another's kept answer. Starting a run on such an action is refused for the same reason (`respond_async_needs_sign_in`).
  - **A call that never finished frees its key after ten minutes,** so a server stopped mid-call does not hold a key for the whole declared time.
  - **The input is the request's bytes and media type,** so a retry must resend exactly what it sent.
  - **The kept answer is the whole response** (status, headers except `Set-Cookie`, body), so a durable run's start returns the same run receipt to a retry with no code of its own.
  - Tests: `a_retried_call_answers_once_and_misuse_is_refused` (replay with `Idempotent-Replayed`, one run, `422`, `400` without sign-in, kept across a restart), `a_key_to_a_server_that_keeps_no_answers_is_refused`, the store's own tests and the range test.
- [ ] RA-2. `corvid act --server` sends a key; the TypeScript client (frontend development's half). A durable run's receipt is already returned to a retried start by RA-1.
  - [x] `corvid act --server`, built 2026-12-04: when the contract lists `retries`, the command names its call with one random key and sends the same call again, with that key, after a dropped connection or a `409 retry_in_progress`, up to three attempts; without `retries` it sends no key and never sends a call twice.
  - [ ] The TypeScript client: a key per call, resent on the client's own retries (frontend development).

## Not in scope

- Keys on routes other than actions. Routes call actions for their writes, and an action is where the guarantee belongs.
- Sharing kept answers across separate servers without a shared data directory.
