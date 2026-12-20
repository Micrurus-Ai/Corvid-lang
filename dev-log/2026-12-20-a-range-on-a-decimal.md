# A range on a `Decimal`, on the interpreter

Slice 1 of [an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md), readiness items 227 and 220. This entry is the interpreter's half. The native half is added by the session that owns native code, in the same pull request, before it leaves draft. Until then the feature is not done and nothing is ticked.

**What.** `amount: Decimal where between(0.01, 100000)` on a record's field, a parameter and a table's column. The bounds are read from their digits by `corvid_decimal` and every value is compared with them exactly: `0.01` passes and `0.009` does not, `100000.00` passes and `100000.01` does not. From the one declaration:

- the checker accepts it, refuses `min > max`, a decimal bound on an `Int` and a range on a type that is no number, and makes a number in the source that is outside the range a compile error;
- the interpreter refuses a value where a record is built or updated, a field assigned, a call started with a ruled parameter, a table row written, and a stored row read back;
- what arrives from outside (a JSON body, a query, a form, an action's input record, a model's answer, `from_json`) is refused by the one decode check, in the words an `Int`'s range has: "a number between 0.01 and 100000", each bound as written;
- the form field is unchanged: a `Decimal` is a text control with `inputmode="decimal"` and the shared pattern, and HTML's `min` and `max` do not apply to text, so none is drawn. The browser checks the shape and the server the range;
- the contract carries the range as `decimal_minimum` and `decimal_maximum`, each bound's exact text, and the JSON Schema (OpenAPI and an assistant's tool input) carries them as `x-corvid-minimum` and `x-corvid-maximum` and in the description in words.

**The form of the rule.** A new variant, `Refinement::DecimalBetween { min: Decimal, max: Decimal }`, beside `Between { min: i64, max: i64 }`. The other choice was one `Between` over a bound that is either kind. That would have compiled every existing `Refinement::Between { min, max }` site into a site that now also sees a `Decimal`'s range: a form's `min` and `max`, a schema's `minimum`, native code's integer compare. With a separate variant those sites cannot match a `Decimal`'s range without naming it, and the exhaustive matches (`describe`, `in_words`, the decode plan, the contract) failed to compile until each said what a range of decimals is there. Native code's check matches a rule and a type together and refuses any pair it does not list, so it needed no edit and refuses this pair by name.

**Whole bounds.** `between(0, 100)` on a `Decimal` is valid, and the parser cannot know the field's type (it may be an alias), so it writes `Between` for whole bounds and `DecimalBetween` when a bound has a point. `Refinement::on_a_decimal` is the one place the first becomes the second. Lowering calls it for every slot whose type is `Decimal`, so nothing that runs a program meets an `Int`'s range on a `Decimal`; the contract, which reads the source, calls it too. As a second guard, `admits_decimal` and `admits_int` compare exactly whichever form they are handed, so a missed conversion could not pass a value unchecked.

**Schema: which and why.** JSON Schema's `minimum` and `maximum` apply to a number; a `Decimal` travels as a string, where they check nothing, and as JSON numbers they would pass through a float. So no numeric bound is published for a `Decimal`. The range is published as text under Corvid's own keys, for a client that reads them, and in the description, for a person or a model. Leaving it to the server alone was the other choice; an assistant would then learn the range only by being refused.

**A value in a message.** In the program a `Decimal` is a number, so the interpreter shows it as `0.009`, as the compiler does for a constant: "`Invoice.amount` must be between(0.01, 100000), but this value is 0.009". Where the value arrived as JSON, the answer shows the JSON that was found, `"0.009"`, as it does for any text scalar.

**`corvid run`.** `corvid run` builds a native program when it can, and native code refuses this rule, so `corvid run` would have stopped on a message ending "run it with `corvid run`". `rules_awaiting_native` lists the one rule native code does not check yet; `corvid run` asks it and runs such a program on the interpreter, saying why. The entry is removed with the native check.

**In native code's files: no edit.** `emit_refinement_check` already refuses a pair of rule and type it does not list. Checked by running `corvid build` on three programs: one that builds a ruled record in code and one with a ruled parameter are refused, "native codegen does not yet support: checking the rule `between(0.01, 100000)` on a `Decimal`; run it with `corvid run`"; one that only reads a ruled record with `from_json` passes code generation, and its decode goes through the shared check, which now reads the rule from the decode plan (`decimal_between`, each bound as text; a range that does not read is an error, never a field with no rule).

**Found and not fixed here.** A rule on an action's own parameter, of any type, stops a request that breaks it before the action runs, but `corvid serve` answers `500`, not `400` with the refused list: an action's parameters are decoded without their rules, and the call's own check is what stops it. `action tip(copies: Int where between(1, 9))` with `{"copies": 30}` answers `500` as well, through code this slice does not change (tried by hand on this branch). The fix reads both servers' action input, one of which is native code's, so it is not in this slice. The field rules page now says so, and it needs an item on the readiness list.

Also noticed: a field's label in a schema replaces the type's description, so a labelled `Decimal` field loses both the "written as a string" sentence and the range in words there; the range's own keys are still present.

**Tested.** The driver's tests were run once with the interpreter's check and the decode check switched off: all seven of `a_range_on_a_decimal` failed, and with the checks on all pass. Every other test here was written with the code, not before it, and was not seen failing first.

- `corvid-ast`: the words, the exact comparison at each bound and one step past, whole bounds as decimals, the scale kept through JSON.
- `corvid-syntax`: decimal, negative and mixed bounds; a bound that is not an exact decimal refused; the grammar reference and its drift test.
- `corvid-types`: accepted on a field, a parameter, a table column and through an alias; `between(5, 1)`; a decimal bound on an `Int`; a range on a `Float` and a `String`; constants outside the range.
- `corvid-public-json`: the decode check, under `Tainted` too; the decode plan there and back, and a broken range refused.
- `corvid-vm`: a model's answer refused in words.
- `corvid-abi`: the contract and the schema, and no `minimum` on a `Decimal`.
- `crates/corvid-driver/tests/a_range_on_a_decimal.rs`: record, update, assignment, `+=`, parameter, `from_json`, a table's `add` and `insert` on SQLite, a stored row read back.
- `crates/corvid-cli/tests/serve_a_range_on_a_decimal.rs`: a form, a JSON body, a query and an action's input on `corvid serve`, with the entry's `rule`, `message`, `value`, `label`, `in` and `missing`; the drawn control.
- `crates/corvid-cli/tests/run_a_range_on_a_decimal.rs`: `corvid run` on the interpreter, saying so.

**Did not run.** Four tests of `crates/corvid-driver/tests/native_forms.rs`, which draw forms on both engines: each first builds the test library (`cargo build -p corvid-test-tools --release`), and that build failed on the machine this was written on. Its output was not kept and the disk was too full to build it again, so the cause is not known; CI runs them.

**Not tested.** Anything in a built program or on a built server: no native or both-servers test was added, by agreement, and the refusal to build was checked by hand as above, not by a test. Postgres: the table test ran on SQLite only (`CORVID_TEST_POSTGRES_URL` was not set). A browser: the form's control is checked as text.
