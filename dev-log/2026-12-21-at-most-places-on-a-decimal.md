# At most `n` decimal places on a `Decimal`

Slice 2 of [an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md), readiness item 227. The pull request is a draft: native code's check of the rule where a value is made in code is added by the session that owns native code, on the same branch, before it leaves draft. Until then the feature is not done and nothing is ticked.

**What.** `amount: Decimal where at_most_places(2)`, alone or joined to a range, `between(0.01, 100000) and at_most_places(2)`, in either order, on a record's field, a variant's payload, a parameter and a table's column. Places are counted as written: `12.5` and `1.50` pass, `1.005` does not, and `1.500` does not either, because a `Decimal` keeps its scale and prints it. `n` is a whole number from 0 to 28 (`corvid_decimal::MAX_SCALE`). From the one declaration:

- the parser takes the rule and the pair, refuses `n` outside 0 to 28 and any other pair of rules;
- the checker says what the rule needs on an `Int` or any other type, refuses a joined range with `min > max`, and makes a number in the source with too many places a compile error (`1.500` included);
- the interpreter refuses a value where a record is built or updated, a field assigned, a call started with a ruled parameter, a table row written, and a stored row read back;
- what arrives from outside (a JSON body, a query, a form, an action's input record or its own parameter, a model's answer, `from_json`) is refused by the one decode check;
- the form's field carries a `pattern` that takes no more than `n` digits after the point;
- the contract and the JSON Schema carry the places.

**One place counts places.** `Refinement::admits_decimal` compares the value's scale (`Decimal::scale`, which already existed) with `n`. The checker's constant check, the interpreter's one funnel (`refinement_breach_of`) and the decode check (`rule_refuses`) all called `admits_decimal` already for a range, so none of them changed. Native code's runtime helper will call it too.

**The form of the joined rule.** One variant, `Refinement::AtMostPlaces { places: u8, range: Option<DecimalRange> }`, as a length joined to `not_blank` is `NotBlank { length: Some(..) }`. A slot still holds one rule, so every site that reads `Option<Refinement>` is unchanged. The other choice was a `places` field on `DecimalBetween`. Native code matches `(Refinement::DecimalBetween { min, max }, Type::Decimal)` and compares the two bounds: with a new field there, that arm would have had to be edited to compile, and an edit that wrote `..` would have built a program that checks the range and silently skips the places. With the range held on the new form, code that names `DecimalBetween` cannot be handed a places bound, and native code's catch-all refuses `AtMostPlaces` by name with no edit. The parser turns whole bounds beside `at_most_places` into decimals at once, because the pair goes on a `Decimal` only, so `on_a_decimal` has nothing to do for it.

**The sentence.** Through the one writer (`Why::rule` and `Why::message`), from `Refinement::in_words`: "Write an amount with at most 2 decimal places.", "…with at most 1 decimal place.", "…with no decimal places." for `at_most_places(0)`. Joined to a range, one sentence says both: "Write a number between 0.01 and 100000 with at most 2 decimal places." A value in range with too many places, one with the right places out of range, and one that breaks both are all told that sentence, on every path, so there is no order of checks for two paths to disagree on. Four rows were added to `every_sentence.rs` and the release page was regenerated; their "before" cells say "(the rule is new)".

**The join message.** The parser's message for a pair that cannot be joined said a length and `not_blank` were "the one pair". It now names both pairs. `text_that_is_not_blank.rs` held the old words and holds the new.

**The form field.** `corvid_public_json::text_scalar::decimal_pattern(Some(n))`, beside `DECIMAL_PATTERN` and built from it: the same sign and digits, then `(\.[0-9]{1,n})?`, or nothing after the digits when `n` is 0. A test holds that it matches exactly the text the rule admits, over a list of texts and five values of `n`. Both servers draw forms through `browser_forms.rs`, and a built server reads the rule from the decode plan, which now carries it (`at_most_places`, beside `decimal_between`), so the built server draws the same field with no edit in native code's files: the both-servers test compares them.

**Schema: which and why.** Slice 1 could not put a range in the schema's own vocabulary, because a `Decimal` travels as text. Places are part of the shape of that text, so they can be: the field's `pattern` becomes the anchored places pattern, which a JSON Schema validator checks. The number is also published as `x-corvid-max-decimal-places`, and the description says the rule in the server's words. The contract carries `max_decimal_places` and `pattern`. A joined range stays `x-corvid-minimum` and `x-corvid-maximum`.

**`corvid run`.** As slice 1's first half did: `rules_awaiting_native` lists the one rule native code does not check yet, and `corvid run` runs such a program on the interpreter and says why. Removed with the native check.

**In native code's files: no edit.** `emit_refinement_check` refuses a pair of rule and type it does not list. `corvid build` on a program that builds a ruled record in code answers "native codegen does not yet support: checking the rule `between(0.01, 100000) and at_most_places(2)` on a `Decimal`; run it with `corvid run`", held by a test (`run_at_most_places_on_a_decimal.rs`) and seen again in the five ignored both-engines tests, which fail today with that sentence. A program that only reads ruled values from outside builds and is held by the shared decoder: `from_json`, a stored row read back, and a route's form, query and body pass on both engines now.

## Found and fixed

**The browser dropped every `Decimal` field's pattern.** A browser compiles an HTML `pattern` with the regular expression `v` flag, where a bare `-` in a character class is a syntax error. `DECIMAL_PATTERN` has been `[+-]?[0-9]+(\.[0-9]+)?` since 2026-12-19, so `new RegExp("^(?:[+-]?[0-9]+(\\.[0-9]+)?)$", "v")` throws "Invalid character in character class", and a browser that cannot compile a pattern ignores it. The field has checked nothing since then, and the places pattern would have been dropped the same way. The sign is now written `[+\-]`, which is the same set in a browser, a JSON Schema validator and the `regex` crate, and compiles under both `u` and `v`. Checked by running the old and the new pattern, with and without places, through V8 (Node 22) under both flags. In the repository a test holds the cause: no pattern a form can carry has a bare `-` in a class, and the same check sees `[+-]`. The published schema's pattern changes by that one backslash and matches the same text; the two existing tests that hold the drawn field (`a_form_takes_money_and_a_time`, `serve_a_range_on_a_decimal`) hold the new text, and the model constraint's test holds that the constrained decoder reads the new pattern and the places pattern.

**The hints for a rule on the wrong type** still said `between` refines `Int` fields and named two rules. They name all four and the types each goes on.

## Found, not fixed here

- A form drawn for an action's **own parameters** (`FormInput::Parameters` in `refused_form.rs`) is given no rules at all, so an `Int` parameter's `min` and `max`, a text's `required` and this rule's pattern are not drawn there. The server refuses the value either way. A record's field is drawn with its rule.
- `DURATION_PATTERN` has the same `[+-]`. It is published in a schema only (a `Duration` is not a form field), where the `u` flag reads it; a client that compiles schema patterns with `v` would trip on it.
- A field's `shown as` label replaces the type's description in a schema (noted in slice 1 too), so a labelled `Decimal` loses the rule in words there; the pattern and the `x-corvid-` keys stay.

## Tested

- `cargo check --workspace --all-targets`: passed once the rule was in every crate. It was not run again after the later edits (below).
- Lib tests, all passing: `corvid-decimal`, `corvid-ast`, `corvid-syntax`, `corvid-types`, `corvid-ir`, `corvid-public-json`, `corvid-vm` (1420 together); after the pattern fix and the hints, `corvid-public-json`, `corvid-abi`, `corvid-models`, `corvid-types`, `corvid-runtime` (1688 together); `corvid-driver` with the tests below (316).
- Every test of `corvid-syntax` and `corvid-abi` (510), the grammar drift test among them.
- `corvid-driver`: `at_most_places_on_a_decimal` (new: 7 run, 5 ignored), `a_range_on_a_decimal`, `text_that_is_not_blank`, `book_snippets_compile`, `refinements_hold`, `action_forms`.
- `corvid-cli`: `serve_at_most_places_on_a_decimal` (new: 5 run, 4 of them on both servers, 1 ignored), `run_at_most_places_on_a_decimal` (new), `serve_a_range_on_a_decimal`, `a_form_takes_money_and_a_time`, `serve_refusals_in_words`, `serve_actions`, `serve_calc_rules`, `a_refusal_says_one_sentence_on_both_servers`, `a_ruled_parameter_is_refused_alike_on_both_servers`, `native_routes`, `native_route_calc_rules`.
- `python3 scripts/launch_check.py --on-a-pull-request` (every gate passes) and `python3 scripts/update_function_reference.py --check`.
- By hand, with the built `corvid`: `corvid build` refuses a ruled parameter by the rule's name and builds a program that only reads the ruled value, whose binary refuses `1.500` in the decoder's words; `corvid check` on a constant, an `Int`, `at_most_places(29)` and a pair that cannot be joined; `corvid fmt` keeps the pair as written, in either order.

Seen failing first: the release page's drift test, the grammar's evidence test, three of the new server tests (their expected entries had the wrong `found` for text sent in a form or a query, which is shown as typed and not as JSON), and the test of `corvid build`'s refusal (its program was a constant, which the compiler refuses before building). The six ignored tests were run and fail with native code's refusal by name. Every other test here was written with the code and passed the first time it ran.

## Did not run

The machine's disk reached the point where builds stop, so these were not built: the driver's `alias_refinements`, `calc_refinements`, `blank_forms`, `tables_exact_columns`, `tables_e2e`, `native_forms`, `native_parameter_refinements` and `native_table_writes`, and a second `cargo check --workspace --all-targets` after the last edits. Every file edited after the first check was compiled by a test run above. CI runs them all; the pull request carries the `full-ci` label.

## Not tested

- Native code's check of the rule: it does not exist yet. Five driver tests and one server test are ignored for it.
- A browser. The patterns were compiled and run in V8 as a browser compiles them; no page was opened.
- Postgres: the table test ran on SQLite only (`CORVID_TEST_POSTGRES_URL` was not set).
