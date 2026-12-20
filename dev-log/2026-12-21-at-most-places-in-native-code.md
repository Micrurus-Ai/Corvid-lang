# At most n places on a Decimal, in native code

Native code's half of `at_most_places(n)` on a `Decimal` ([an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md), slice 2). The interpreter's half, the decoder, the form's pattern and the contract are on the same branch.

## What changed

- `emit_refinement_check` has an arm for `(Refinement::AtMostPlaces, Type::Decimal)`. It calls a new runtime entry point, `corvid_decimal_breaks_places(value, places, ranged, min, max)`. That rebuilds the rule and asks `Refinement::admits_decimal`, the one place places are counted (the value's scale, so `1.500` has three). Joined to a range, the bounds are passed as written and compared exactly. Unjoined, they are not read. The stop and the hold for a library's host are the handlers `between` on a `Decimal` already uses, so the sentence is the interpreter's.
- The step that kept such a program on the interpreter under `corvid run` is gone: `corvid-driver/src/rules_awaiting_native.rs`, its call in `run.rs` and its test `run_at_most_places_on_a_decimal.rs`, which held that step and `corvid build`'s refusal. Both files said they go with the native check.
- The five both-engine cases that waited (places counted as written, a range joined to places, a record update and a field assignment, a ruled parameter, a table write) and the built server's action parameter run now. Their interpreter-only twins are removed, since each both-engine case runs the interpreter too. The switch between the two kinds of run went with them.

## Tested

- `crates/corvid-driver/tests/at_most_places_on_a_decimal.rs`: 7, every case on both engines.
- `crates/corvid-cli/tests/serve_at_most_places_on_a_decimal.rs`: 5, `corvid serve` and a built server, the action's own ruled parameter included.
- Before removing the `#[ignore]` lines, all 12 driver cases ran with `--include-ignored` and passed with the native arm.
- `corvid-driver` lib (293), `corvid-codegen-cl` lib (72), parity `refinements` and `decimal` (36), `cargo check --workspace --all-targets`.

## Not tested

- The five cases were not run without the native arm after the gate was removed. Before, `corvid build` refused them by name, which the removed CLI test held.
- A library's host calling an agent whose value breaks the rule. It goes through the hold handler `between` on a `Decimal` uses, which `between`'s tests cover.
