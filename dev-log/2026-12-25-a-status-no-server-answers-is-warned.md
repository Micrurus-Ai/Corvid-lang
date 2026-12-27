# A status no server answers is warned about

Readiness item 497, found by #1377. A case of an error type can carry `@status(code)`, but neither `corvid serve` nor a built server answers a returned error with it: both answer `422` (`409` for a `Conflict`) with `{"tag": "err", "err": ...}`. The compiler took `@status` without a word, so an author who wrote `@status(404)` believed their API answered `404`.

## What was built

- **The warning, W0703**, at each `@status(code)` written on a case: "no server answers with `@status(404)` yet: a route or action that returns `LookupError.NotFound` as its error is answered 422, not 404". The hint says a caller reads which error it was from the body's `err`, that the contract keeps the number so it takes effect when servers answer it, and to remove it if that is not wanted. `corvid check` and `corvid build` both show it, since a build shows the warnings check shows.
- **Where it points.** `SumVariant` now keeps `status_span`, the span of `@status(...)`, so the warning shows the attribute and not the case's name. The field is skipped when it is empty, so a case without `@status` serializes as before.
- **The check** is its own file, `corvid-types/src/checker/variant_status.rs`, called for each type declaration.

## Decisions

- **A warning, not an error.** Programs written before this may carry `@status`, and `docs/stability.md` says a newly refused program gets a warning first. It is not in `STOPS_COMPILING`: the program is not going to stop compiling. The warning goes away when the servers answer `@status`, which is the widening below.
- **Warn on every `@status`, not only on a type some route returns.** No server answers it wherever the type is used, and a type declared in one module may be returned by a route in another. Warning at the declaration is where the author wrote the number.
- **The status named is a copy, held in sync by a test.** The servers' rule is `action_status` (`corvid-runtime`, moving to `corvid-abi` in #1377), and both crates depend on `corvid-types`, so the checker cannot call it. A program's own type is never a `Conflict`, so the status is always the refused one. `corvid_types::STATUS_OF_A_RETURNED_ERROR` holds `422`, and `corvid-runtime/tests/variant_status_warning_names_the_answered_status.rs` fails if it and `action_status::REFUSED` differ, or if `of_returned_error` gives anything else for an error of the program's own.
- **Alternatives.** Refusing `@status` outright would break programs that compiled. Making the servers answer it is native work in the built server's runner, in the area of the native session, so it is filed as the widening.

## The three tiers

- **Interface.** A page reading the contract's `@status` still gets it; a page going by the answer's status is told the truth by the warning.
- **Backend.** No answer changes. The author learns at check time what the server answers.
- **AI.** An assistant using the declared actions reads the typed `Err` from the body, as before.

## Programs affected

No `.cor` file in `examples/`, `tests/corpus`, `std` or `docs/book` writes `@status`. It is written in four places, all of which now get the warning, none of which assert no warnings: the parser test `parses_variant_status_and_ui_attributes`, the contract tests in `corvid-abi/src/app_contract.rs` and `ts_client.rs`, and the source of `corvid tour --topic application-surface`, which shows the contract keeping the number.

## Widening

A server answers a variant's `@status(code)`: both servers choose the status from the returned value with one function, the contract, OpenAPI and the clients list it, and W0703 is removed. Native runner work.

## Tested

- `corvid-types` `tests::variant_status` (2 tests). With the checker's call commented out, the warning test failed and the no-warning test passed. With the call restored, both pass.
- `corvid-cli` `a_status_no_server_answers_is_warned.rs` (2 tests): `corvid check` and `corvid build --target=server` each show one W0703 and succeed; without `@status`, check shows none. With the call commented out, the check-and-build test failed at its first W0703 assertion. Restored, both pass.
- `corvid-runtime` `variant_status_warning_names_the_answered_status.rs`: 1 passed.
- `corvid-driver` `error_reference` tests: 6 passed after regenerating `docs/reference/errors.md`.
- Library tests of `corvid-types` (740), `corvid-syntax` (287) and `corvid-ast` (32): all passed.

## Not tested

- The full `corvid-cli` and `corvid-abi` suites. CI runs them.
- Warning output on Windows and macOS.
