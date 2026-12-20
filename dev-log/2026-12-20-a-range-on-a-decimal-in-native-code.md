# A range on a `Decimal`, in native code

The native half of [a range on a `Decimal`](2026-12-20-a-range-on-a-decimal.md), in the same pull request. With it the feature runs on the interpreter and in a native build, with the same answers and the same sentences, so it is done.

**What.** `emit_refinement_check` gains the pair `DecimalBetween` on a `Decimal`. A native `Decimal` is its exact text, so the check hands the value and each bound's text to `corvid_decimal_outside`, a runtime function that reads them with `corvid-decimal` and asks `Refinement::DecimalBetween::admits_decimal`, the comparison the interpreter and the decode check use. There is no second comparison to drift. A value outside the range stops the run through two new runtime functions, `corvid_refinement_violated_decimal` and `corvid_refinement_hold_decimal`, which print the value as a number (`0.009`, unquoted), as the interpreter does, and otherwise take the path an `Int`'s range takes.

Where native code already checked a rule in code (a record built or updated, a field assigned, a call with a ruled parameter, a table row written and a stored row read back), it now checks this one too, because those sites all call `emit_refinement_check`. `from_json` and a built server's requests already went through the shared decode check, which the interpreter's half taught this rule. `rules_awaiting_native`, which sent such a program from `corvid run` to the interpreter, is removed with its test.

**Tested, on this machine (SQLite; Postgres runs in CI).**

- `crates/corvid-driver/tests/a_range_on_a_decimal.rs`: every program runs on the interpreter and as a built binary, with the same answer or a stop with the same sentence in both, and the built run frees what it made. It covers each bound and one step past it, whole bounds through an alias, a `{ ..base }` update, a field assignment, a ruled parameter, `from_json`, a table's `add` and `insert`, and a stored row read back. 7 passed.
- `crates/corvid-cli/tests/serve_a_range_on_a_decimal.rs`: every request goes to `corvid serve` and to the server `corvid build --target=server` builds, with the same statuses, entries and words: a form, a JSON body, a query, an action's input record, and the drawn control. 4 passed.
- `crates/corvid-codegen-cl/tests/parity` refinements: 10 passed, the refusal of a pair native code does not list among them.
- `crates/corvid-driver/tests/native_forms.rs`: 5 passed. These did not run when the interpreter's half was written.
- `cargo check --workspace --all-targets`; `scripts/launch_check.py --skip-tests`, whose gates that ran all pass.

**Not native yet, and filed.** A compound assignment to a `Decimal` field (`invoice.amount += tip`) is refused by name for every program, ruled or not: native code takes a compound operator on a record's field only for `Int` and `Float`. That case in the test runs on the interpreter, and the test holds that native code refuses it by name. It is on the backend and AI roadmap, with the rewrite that would close it.

**Not tested.** Postgres on this machine (`CORVID_TEST_POSTGRES_URL` not set). A rule on an action's own parameter, answered `500` and not `400` on `corvid serve`, was not tried on a built server in this change; it is the next pull request, with both halves.
