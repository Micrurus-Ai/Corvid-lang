# An action that fails says so in its status

Status: **approved by the owner on 2026-12-16**, shipped in the next release the first way below, (A). It changes what a correct program does (see [what may change](../stability.md), "Meaning"), which is why it needed that approval. Readiness item 162.

**The approval, as given.** Asked "Approve or decline finding 162 (#750)", among four questions, the owner answered "do all". No way of shipping was named, so it ships the recommended way, (A); (B) stays open to the owner until the release is tagged.

## What is wrong today

An action declared `-> Result<T, E>` that returns `Err(...)` is answered `200 OK`, with the error as its body. Two AI testers building their own applications on 0.2.4 met it:

```corvid
action lend(input: NewLoan) -> Result<Loan, String> requires anyone:
    if input.days > 30:
        return Err("a loan is 30 days at most")
    return Ok(Loan.add(input.book, input.reader, input.days))
```

```console
$ curl -i -X POST localhost:8080/actions/lend -d '{"book":"978-0","reader":"Tom","days":90}' -H 'content-type: application/json'
HTTP/1.1 200 OK

{"err":"a loan is 30 days at most"}
```

(The program and the answer above are a sketch written for this page and were not run; the body is shown in short. The status is what the server gives: the code that answers an action marks a returned `Err` and sends it as an ordinary answer.)

A program calling it has to read the body to learn that it failed. `fetch` reports success. A retry rule, a monitor and a log line that go by the status all record a success. The same server already answers `409` when a durable run is retried while running, `400` for a body that does not fit and `403` for a caller who may not: only the action's own "no" is a `200`.

A person using a form is told properly today: the page shows the error. This is about every other caller.

## The decision

**A returned `Err` is answered with a status that says the action refused. The body does not change.**

| What the action returned | Status |
| --- | --- |
| `Ok(value)` | `200`, as today |
| `Err(conflict)` where the error is a `Conflict<T>` (`Changed`, `Deleted`, `Taken`) | `409 Conflict` |
| `Err(anything else)` | `422 Unprocessable Content` |

- **`409`** because that is what a conflict is: the request was fine and the stored row had moved on. A client that sees `409` knows to read the current row from the body and try again.
- **`422`** because the request was understood and well formed (or it would have been `400`), and the action's own rule refused it.
- **The body is the same public `Result` value as today**, so a client that reads the body keeps working. Only a client that treats every non-`200` as a crash sees a difference, and it is now told the truth.

## What follows from one rule

The rule is one function in `corvid-runtime`, taking the action's declared error type and the value returned. Everything below calls it; nothing decides a status on its own.

1. **`corvid serve`** answers with it.
2. **A built server** answers with it, through the same function. One test runs the same program both ways and compares the status and the body (the rule that a feature is done on both).
3. **The generated clients** (TypeScript, Python, Swift, Kotlin) read `409` and `422` from an action that declares a `Result` as the typed `Err`, never as a thrown failure. A caller writes the same `match` as before.
4. **The OpenAPI document** lists `409` or `422` for an action that declares a `Result`, with the error's schema, and no such response for an action that cannot return one.
5. **A form in a browser** is unchanged for the person: the same page. Its status follows the rule.
6. **An assistant** calling the action is unchanged: it receives the typed value, not an HTTP answer.

## Three tiers

- **Backend:** the status comes from the action's declared type, which the compiler knows; the author writes nothing.
- **Interface:** the generated client and the form already show a typed error; they now also agree with what the network tab shows.
- **AI:** nothing changes for an assistant, and that is the point: one definition of "the action refused", read by each caller in its own way.

## Alternatives considered

1. **Leave it at `200`.** It is what many RPC systems do. It makes every tool that reads a status wrong about Corvid programs, and it is the one refusal on the server that hides.
2. **`400` for every `Err`.** `400` already means "the body did not fit the input", with a `path` to the field. Using it for the action's own rule would give one status two meanings.
3. **`422` for every `Err`, conflicts included.** Simpler by one row. A conflict is the case a client most needs to tell apart, and `409` is already what this server uses for "the state moved under you".
4. **Let the author name a status for each error.** More to write and to get wrong, for something the type already says. If a real program needs it, it can be added later on top of this default; nothing here blocks it.

## What may break, and how people are told

This is a change of meaning under the stability page: a program that calls an action and checks only the status will now see a failure where it saw a success. Corvid has not launched and the stability page allows a change of meaning with the owner's approval, its own heading in the release notes, and the old and new behaviour side by side.

**Two ways to ship it. The owner approved the change on 2026-12-16 without naming one; (A), the recommended one, is taken:**

- **(A) In 0.2.5, with its heading in the release notes.** Recommended. Nobody has built on 0.2.4 beyond the testers, every tester who saw this reported it as a fault, and the launch has not happened. After launch the same change would cost a full warning period.
- **(B) Warn first.** 0.2.5 prints a warning at compile time on every action that declares a `Result` ("from the next release an `Err` is answered `409` or `422`"), and the release after changes it.

## Before approval: what it alters here

Built on this branch and run on 2026-12-16, on Linux.

**What was run.** The 21 test files of `corvid-cli` that drive an action over HTTP or through a form (117 tests), with the change in place and before any test was touched. Every one that held the old status would fail.

**What it altered: one test.**

| Test | What it held | Now |
| --- | --- | --- |
| `crates/corvid-cli/tests/serve_activity.rs::a_confirmed_request_that_failed_is_kept_apart_and_survives_a_restart` | A person confirms an assistant's request; the action then returns an error; the confirmation answered `200` | It answers `422`, the action's status, as a direct call does |

A unit test of the form's page (`browser_form.rs::a_typed_error_is_visible_and_escaped_while_an_ordinary_record_redirects`) built its own `200` answer by hand; it now builds a `422` and holds that the page carries it. No example, recipe or reference application in the repository held a `200` for a returned error.

**What was added.** `serve_actions.rs::an_action_that_returns_an_error_says_so_in_its_status` (a returned error is `422` with the same body; a success is `200`; a body that does not fit is still `400`), and unit tests of the rule (a conflict is `409`, any other error `422`, an action that cannot return an error has no such status).

**What was not run, and why.** Every test of the command and the driver together: the build ran this machine's disk out before linking, so the run was narrowed to the files above. CI runs them all, and nothing merges before it has. The generated clients and the OpenAPI document are slice 2 and are unchanged here; until then a generated client still reads a returned error from the body, which is unchanged.

## Slices

1. The rule in `corvid-runtime`, `corvid serve` answering with it, the test, and the list above filled in. Approved 2026-12-16. Built together with slice 3: the tests that compare the two servers refused one half without the other.
2. The generated clients and the OpenAPI document. **Done 2026-12-25 (readiness item 267):** the rule moved beside the contract (`corvid_abi::action_status`, still `corvid_runtime::action_status` to the servers), the contract gives each route and action its `returned_error_status`, OpenAPI lists it with the `Err` case, and the TypeScript and Python clients read that status as the typed `Err`. The Swift and Kotlin generators write types only and make no calls, so there is nothing for them to read yet. A case's `@status(code)` is no longer listed in OpenAPI, since no server answers with it.
3. A built server, with the test that runs both. **Done in the same pull request as slice 1 (2026-12-17), by the session that owns the native servers:** the code generator reads each action's status from the same function and the built server answers with it. `422` is held on both servers by three cases. `409` is held on both servers too, since pull request 784: an action that returns `Err(Taken(...))` answers `409` with the same body and activity record on `corvid serve` and a built server.

## Out of scope

- A route (not an action) that returns a `Result`: a route's author writes its answer; it is looked at separately.
- A status chosen by the author (alternative 4).
- The shape of a refused form's body (readiness items 166 to 168), which is its own proposal.
