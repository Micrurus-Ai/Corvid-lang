# The compiler says where an amount cannot be shown

Slice 3 (#1227) of [an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md), readiness item 227: the last slice that item waited for.

**What.** For every `Decimal` that reaches `format_currency`, the checker works out the fewest and the most digits after the point the amount can have. With a currency written in the source: an amount that always has more than the currency shows is a compile error, `E0519` ("this amount always has at least 4 digits after the point and USD shows 2 digits, so `format_currency` would stop the program every time this runs: it never rounds"); one not known to fit is a warning, `W0501`, naming the amount and both fixes (round it where it is shown, or `at_most_places` on the field it comes from). With a currency chosen at run time, the amount fits when it was rounded to that same currency's `minor_digits()`, or has no places; otherwise the warning.

**Where.** `crates/corvid-types/src/checker/amount_places.rs`, one file for the one concern. The facts are gathered as the checker goes (each value written to a `Decimal`, `Int` or `Currency` local, each parameter's rule, each call), and every call is judged after the whole file has been checked, so a write that comes later in the source, as in a loop, counts. Hooks: `bind_params` (a parameter's rule), `Stmt::Let` and `Stmt::Assign` (what is written; `x += y` as `x + y`), and the builtin-method path in `call.rs` (the call). The places of a field come from `Refinement::decimal_places` through `record_decl`, the one lookup of a record's declaration, which also finds an imported record and a table's.

**Why two numbers.** "Known never to fit" needs the fewest places and "known to fit" the most: a field with `at_most_places(2)` may hold `5`, so `price * 1.0825` is at least four places only because the literal has exactly four. `a + b` takes the larger of each, `a * b` adds each up to 28: that is `corvid_decimal::checked_add` and `checked_mul` (a product past 28 places drops trailing zeros to 28 or stops), the code both engines run. Rounding gives exactly `n` (`Decimal::round` rescales up as well as down). An `Int` in a sum has no places.

**Decided here** (written into the proposal):

- A local has what every value written to it can have. A local written from itself, `total = total + row.amount`, is worked out by widening from "nothing yet" until the answer stops changing, so a running total of ruled amounts in a loop fits. Every step only widens and there are few widths; a guard of 64 rounds answers "not known" if reached. An answer worked out under another local's guess is not kept.
- A loop's variable and a pattern's binding are not followed: a local is followed only when it is a parameter or bound by `x = value`.
- The currency a rounding names is the same as the one formatted only when it is a local written once, or a field of one. A currency or a place count written once in the source and read through a name counts as written: `euro: Currency = "EUR"`, `places = euro.minor_digits()`.
- An amount with no places fits a currency chosen at run time.
- The error points at the amount and names it when it is a name or a field; otherwise "this amount".

**Codes.** `E0519`: `E0513` and `E0514` are free in the source but were given before diagnostic codes were renumbered (DC-3), and a code is never reused. No open branch used `E0519` or `W0501`. `W05xx` is a new area on the error reference, "Warnings: scalars"; the page was regenerated.

**Stability.** A program that formats an amount known never to fit stops compiling; every such call stopped the program before. The warning is new on programs that format an amount nothing bounds; it changes nothing they do. The release notes should list it under what a correct program now hears.

**The example.** `examples/expense_tracker` formatted an unruled amount, exactly the program item 227 came from, and now gets the warning's fix: `at_most_places(2)` on the table's column and on the form's record, and on `spent`'s parameter. Its gallery test now posts `1.005` and expects the refusal. A rule adds no constraint to the table's schema, so no migration is needed.

## Found, not fixed here

- **Proposed readiness item 319** (left out of this pull request; the coordinator adds it): the checker follows places through `+`, `-`, `*`, rounding, locals, fields and parameters, but not through `sum` and `sum_by` over a table or a list, `min`/`max`, a `match` or `if` that picks between amounts, or an `Option` opened by a pattern. So `Expense.all().sum(e -> e.amount).format_currency("USD", "en-US")` is warned about even when the column has `at_most_places(2)`. Stronger: a sum or a pick has the places of what it sums or picks from, and a list of ruled values carries the rule into its items.

## Tested

- `cargo test -p corvid-types --lib`: 661 passed, among them 8 new tests in `tests/amount_places.rs`, one for each row of the proposal's table, one for a currency chosen at run time, and one holding the exact messages and help lines. With the call to `check_amounts_fit_their_currency` commented out, all 8 failed; restored, all pass.
- `corvid-driver`: the error reference tests (6, after regenerating with `CORVID_UPDATE_SNAPSHOTS=1`); `the_compiler_says_where_an_amount_cannot_be_shown` (new, 3: the error refuses the program before either engine runs it; each fix the messages name gives `$13.53` and `￥12` on the interpreter and as a built binary; the warned program runs, and with `1.005` both engines stop with the currency's sentence); `at_most_places_on_a_decimal`, `a_range_on_a_decimal`, `book_snippets_compile`, `retired_declarations`.
- `corvid-cli`: `examples_gallery` (the expense tracker now refuses `1.005`) and `messages_name_no_internal_tasks`.
- `cargo check --workspace`; `corvid verify --corpus tests/corpus`: only the deliberate `should_fail/tier_disagree.cor` diverges.
- `corvid check` over all 185 `.cor` files under `examples/` and `docs/`: none gets `E0519` or `W0501`. The expense tracker as it is on `main` gets `W0501` at `amount.format_currency("USD", "en-US")`, with the help line.

## Not tested

- The rest of the workspace's tests ran in CI only (`full-ci`), not here.
- Postgres: no test here touches a database through this check.
- A program split across modules: the facts are per file, so an amount that comes from an imported function's result is "not known" (warned), which is the safe side; no test holds a cross-module case.
