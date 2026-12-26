# A returned error is not a failure

Readiness item 611, found with item 340 (#1409).

## The problem

A person's record of a call (`GET /__activity`, the activity panel) ends in one of a few words: `succeeded`, `failed`, `refused`, `cancelled`. An action that returns one of the error cases it declares,

```corvid
type Missing:
    card: Int

action look(card: Int) -> Result<String, Missing> requires permission("board.edit"):
    if card == 0:
        return Err(Missing(card))
    return Ok("card " + card.to_string())
```

is recorded `failed`, the word a crash, a passed limit or a stop gets. The program did what it was written to do: it looked, and answered that the card is missing, with `422` (or the case's own status once 340 lands). A list of calls, a dashboard, or anything counting failures counts "not found", "dependency down" or "the card changed under you" as a failure of the program, and a real failure hides among them.

## The design

**A returned declared error is recorded `returned`.**

```json
{"status": "returned", "at_ms": 1766700000000, "error": {"card": 0}}
```

- `error` is the case alone, in the shape the reply carries it, as `failed` carried it before. A reader that showed `error` shows the same thing. The case's name is in it already (a choice's `variant`, or the record's fields), so no second field repeats it.
- `failed` keeps its meaning and narrows to it: the call did not answer. Its `error` is always `{"public": ...}`, the sentence the caller was given.
- `succeeded`, `refused`, `cancelled` and `pending` are unchanged.

**One rule, both servers.** `Execution::answered` in `corvid-runtime/src/activity.rs` is the only place a call that answered is turned into its record. `corvid serve` calls it (`serve_cmd/activity_log.rs`, and `approval_activity.rs` for a run an approval released), and a built server calls it from its runner (`ffi_bridge/action_endpoint_exports.rs`, and its held runs through `approval_activity.rs`). Changing that one function changes both servers; nothing in the native side is edited. `corvid serve`'s side now decides "is this a returned error" with `reply::returned_an_error`, the same test its reply's status is set by, where it used to test `Value::ResultErr` directly and so missed an `Err` carrying a grounded mark.

**What a person reads.** The activity panel (`page_scripts/activity-history.js`) says "Not done: <the case>" for `returned`, where it said "Failed: <the case>". "Not done" says the action did not do what was asked, by its own answer, without calling it a failure. `scripts/verify_project_board.py`, which holds the board's panel in a browser, reads the new words.

### The word

Considered:

- **`returned`** (chosen). It is what the program did, in the language's own word (`return Err(...)`), and it cannot be confused with a failure. A person never reads it bare: the panel says "Not done".
- `declined`: already the word for a person's answer to an assistant's request (`confirmation.status`), and in a record beside it would read as that.
- `refused`: already the record's word for a call a check stopped before it ran.
- `error` or `answered_with_error`: `error` is the field name already, and the long form is noise.

### Older records

A record written by an earlier release says `failed` for a returned error. It is read as it was written, and never rewritten. A guess from its shape (a declared error never has the `{"public": ...}` form a failure has) would be right almost always, but "almost" is not exact, and a declared error type with a field named `public` would be read wrong. The release note says so.

## Three tiers

- **Backend:** the record says what happened; a failure count is failures.
- **Interface:** the panel tells a person "Not done" with the reason, apart from a fault.
- **AI:** an assistant reading the person's activity, or a coding assistant reading a server's records, can tell "the action answered no" from "the action broke" without parsing the error.

## Stability

`docs/stability.md`: data written by an earlier release is read by every later one (old `failed` records are read unchanged), and a change to what a correct program's output says has its own heading in the release notes: `docs/releases/next-a-returned-error-is-not-a-failure.md`.

## Narrowed, and what comes next

A run started with `Prefer: respond-async` has its own `state` (`GET /runs/<run>`, its progress stream, `corvid act` on a durable action), and that state still says `failed` for a returned error. It is decided in two places: `corvid serve`'s `action_runs::ended_state`, and the built server's run module (`corvid-driver/src/build/run_receipts_template.rs`, the native session's area), which decides by `status >= 400`. Changing one would break `a_run_receipt_is_given_alike_on_both_servers`, which holds them equal. The next slice adds `RunState::Returned` (`"returned"`) in `run_progress.rs` with one word function both servers fill from, and changes together:

- `action_runs::ended_state` (returned error → `Returned`), `durable_runs` (the stored `ended_state` word, and reading it back), `act_run.rs` (stop waiting on `returned`, exit 1), `page_scripts/action-progress.js` (`returned` among the ended states), `docs/reference/action-runs.md`;
- the built server's run module: `result()` already knows `out.returned_error`, so it ends such a run `returned` before the `status >= 400` → `failed` arm.

`docs/reference/action-runs.md` says the run's state is still `failed` until then.

**Built** as readiness item 615 (`dev-log/2026-12-26-a-run-that-returned-an-error-says-so.md`): `RunState::Returned`, its word from `RunState::word` and read back by `RunState::ended_from_word`, both in `run_progress.rs`; `corvid serve`'s half and the built server's half land in the one pull request. A durable run stored before then says `failed` and is read as written.

## Out of scope

- The case's own HTTP status (340, #1409).
- Traces: a trace records the run's events, not this outcome word.
- The contract and OpenAPI document do not describe `/__activity`, and the TypeScript and Python clients do not read it.
