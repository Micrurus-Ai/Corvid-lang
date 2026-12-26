# An error case chooses its status

**Status:** built 2026-12-26 (slices 1 and 2) (see "What slice 1 built"). Readiness item 340.

## What is missing

An action or a `json` route that returns `Err(...)` is answered `422`, or `409` when the error is a `Conflict` (`corvid_abi::action_status::of_returned_error`, #1377). An author can write `@status(code)` on a case of their error type, and the contract keeps it, but no server answers with it. The checker says so with W0703, so nobody is misled. But a caller still can't tell "no such book" from "you may not lend it" by its status, and a monitor or a retry rule can't either.

```corvid
type LendError:
    | NotFound @status(404)
    | OnLoan(due: String) @status(409)
    | Banned

public action lend(book: String) -> Result<Loan, LendError>:
    ...
```

Today, all three cases answer `422`. After this work, `NotFound` answers `404`, `OnLoan` answers `409` and `Banned` answers `422`, on `corvid serve` and on a built server alike. The contract, OpenAPI and every generated client list all three statuses.

## The design

**One function, widened.** `of_returned_error` stays the one rule. It now returns what a returned `Err` of the declared type may be answered with, not one number:

```rust
pub struct ReturnedErrorStatus {
    /// The status of a case with no `@status`, and of an error type with
    /// no cases: 422, or 409 for a `Conflict`.
    pub status: u16,
    /// Each case that names its own status, by the case's name.
    pub by_case: BTreeMap<String, u16>,
}

pub fn of_returned_error(declared_return: &Type, cases: &dyn Fn(DefId) -> Vec<(String, Option<u16>)>) -> Option<ReturnedErrorStatus>;

impl ReturnedErrorStatus {
    /// The status for a returned error of the case `case`, if it is a case.
    pub fn for_case(&self, case: Option<&str>) -> u16;
    /// Every status a returned error of this type can be answered with.
    pub fn statuses(&self) -> BTreeSet<u16>;
}
```

Every reader asks it, and nobody chooses a status another way:
- the contract writes it;
- OpenAPI and both clients read it from the contract;
- `corvid serve` picks the status from the returned value's case;
- a built server is given a table built from it at compile time and reads the case from the value.

## Which statuses a case may name

A case may name any status from `400` to `599`, except `401` and `407`. Anything else is a compile error that names the status and the allowed range, in place of today's warning.

- **`1xx`, `2xx` and `3xx` are refused.** A returned `Err` is a request that ran and was refused. A `2xx` would tell every caller that goes by status that it succeeded, which is the bug #1377 fixed. A `3xx` needs a `Location` the program does not give.
- **`5xx` is allowed.** An author's error can mean "the service I depend on is down" (`503`), which a retry rule should see as a server failure, not as the caller's mistake.
- **`401` and `407` are refused.** Each requires a challenge header the program does not write, and signing in is answered by the server's own `identity` handling.
- **A case can't set a header yet.** `429` and `503` usually carry `Retry-After`. A case may name them, and they are answered without it. This is a narrowing, not the design. It is filed as readiness item 360, to let a case carry its headers, for example a `retry_after` field the server writes as `Retry-After`. Refusing `429` and `503` would push authors back to `422` for the exact cases where the status matters most to a retry rule.
- **A returned `5xx` case is recorded as a returned `422` case is.** Both servers decide how a run is recorded from what it returned, never from the status. The run record holds the error value (`Execution::answered`), and a crash holds the public sentence it was answered with, so the two stay apart. `corvid serve`'s request line writes the status with no error level, and a built server logs a failure only when the handler did not answer. *Correction, found while building slice 2:* an earlier version of this section said a returned case is recorded as "returned, not failed". It isn't. A returned error of any status, `422` included, is recorded with the state `failed` and its error value, as before this work. That record's word is unchanged here and raised with the run record's owner.

## What a refused input or a conflict answers

- **A request refused before the action runs**, because its input broke a `where` rule or did not parse, is the server's own `422`, as now. `@status` is about a value the action returned, and this request never reached the action.
- **A `Conflict`** is a built-in type, not one the program declares, so it has no cases to mark. It answers `409`, as now.
- **A case with no `@status`** answers `422`, as now.

## The contract, OpenAPI and the clients

- **The contract** keeps `returned_error_status`, with its meaning unchanged: the status of a case with no `@status`. It gains `returned_error_status_by_case`, which says what each marked case answers, and is left out when no case is marked. So a program that writes no `@status` gets the same contract bytes as before.
- **OpenAPI** lists each status as a response whose schema is the error type.
- **The TypeScript and Python clients** read a typed `Err` from the body for every listed status, not only for `returned_error_status`.
- **A status is never read alone.** A case may name `409` or `422`, which are also what the server answers for a conflict and for an input refused before the action ran. Clients tell them apart by the body: a returned error is `{"tag": "err", ...}` (#1377), and a refusal and a conflict each have their own shape. A client test holds that a case marked `422` is read as that case, not as a refused input.

## Order of the slices

Nothing may disagree partway through, so the readers learn the statuses before any server answers with them:

1. **Shared (Mac):**
   - widen `of_returned_error`;
   - add the contract field and the OpenAPI responses;
   - have the clients read every listed status (pc's generated clients, with pc told first);
   - the checker refuses a status outside the range.

   No server answers differently yet, and W0703 stays.
2. **Both servers (Desktop for `corvid serve`, Mac for a built server):**
   - each picks the status from the returned case;
   - one test runs the same program on both and compares each case's status and body;
   - W0703 is removed;
   - the tour `application-surface`, which writes `@status(404)`, then shows what it does.

   The release notes get a heading, because a program that wrote `@status` now answers with it. W0703 warned that it did not.

## What slice 1 built

- `of_returned_error` takes the cases of the error type and returns `ReturnedErrorStatus`; every caller passes what it holds.
- A lowered case (`IrEnumVariant`) carries its status, and the plan a built program carries keeps it, so native code can build its table in slice 2.
- The contract has `returned_error_status_by_case`. **It stays absent until slice 2**, and the contract reads no case's status yet. Listing `404` while both servers answer `422` would be a claim before it is built, and a client would wait for a status that never comes. So the contract, `corvid serve` and a built server all switch to reading the cases in slice 2, together. That puts the switch for every reader in one change, which keeps "nothing may disagree partway through" without relying on the order of pull requests.
- The checker refuses a status a case may not name (E0749). W0703 stays for a status in the range.
- OpenAPI lists each status in `returned_error_status_by_case` with the `Err` schema. A case that names `400` shares that response with an input refused before the action ran, through `anyOf`.
- The TypeScript and Python clients are given every listed status (`action_status::listed_statuses`). They are given one number when there is one, so a program without `@status` is generated as before, and a list or a tuple otherwise. They take an answer as the typed `Err` only when its body is `{"tag": "err", ...}`, so a case that names `422` is never confused with a refused input. These are pc's files, changed with the owner's go-ahead while pc was offline.

## Native code

*As built (slice 2), which replaces the plan first written here.* Both servers write a handler's answer as public JSON with the same encoder before they answer, and a case of a sum type is written with its name (`{"tag": "err", "err": {"tag": "variant", "variant": "NotFound", ...}}`). So `ReturnedErrorStatus::for_answer` reads the case from that JSON, and both servers ask it. Nobody reads the tag word, and no table is kept by case index. A built server's route table gives each entry its `ReturnedErrorStatus` (`returned_error`), read from the program as checked by `action_status::cases_in`. `corvid_route_answered` and `corvid_action_answered` no longer take a status argument, so the route table is the one source.

## The three tiers

- **Backend:** the status says what happened, so a monitor, a retry rule and a log tell "not found" from "refused".
- **Interface:** a page's `fetch` can branch on the status. A form shows the case's message, as it already does from the body.
- **AI:** an assistant calling the action over `POST /mcp` reads the case from the result as now. The status adds nothing it needs, and nothing is exposed that wasn't.

## Alternatives considered

- **A second function beside `of_returned_error` for `@status`.** Two functions could disagree about a case, and every reader would have to know to ask both. Refused.
- **Allow any status.** A `2xx` for an error repeats the bug #1377 fixed. A `3xx` or `401` needs headers the program can't write. Refused by name.
- **Change `returned_error_status` into a map.** That breaks every reader of today's contract. Adding a field keeps the old one meaning what it meant.

## Stability

Under slice 1 nothing a program answers changes. A status outside the range, which today is warned and ignored, becomes a compile error. That is a stricter check of something that never had an effect, and it goes in the release notes. Under slice 2, a program that wrote `@status` answers with it. That is a change in what a correct program does, so it gets its own heading in the release notes, which [the stability page](../stability.md) requires.
