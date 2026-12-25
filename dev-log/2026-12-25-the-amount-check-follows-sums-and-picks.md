# The amount check follows sums and picks

Readiness item 321, found with #1227 ([an amount the page cannot show](../docs/proposals/an-amount-the-page-cannot-show.md), slice 3).

**What was weak.** The check that an amount fits `format_currency` followed the digits after the point through literals, rounding, `+ - *`, whole numbers, ruled fields and parameters and locals, and nothing else. So `Expense.all().sum(e -> e.amount).format_currency("USD", "en-US")` got `W0501` though the column has `at_most_places(2)`. A warning on a correct program teaches people to ignore warnings.

**What it follows now** (`crates/corvid-types/src/checker/amount_places.rs`):

- A table's `sum` and `sum_by` of a column: at most the column's places, none at the fewest (no rows give zero, which has scale 0). Exact because `Runtime::answer_aggregate`, which both engines answer with, adds the stored texts with `corvid_decimal::checked_add`, as `+` does. `min` and `max` give one stored value, so the column's places. The query and its column are found through `table_ops::table_query_call` and `table_ops::query_column`, the functions the checker and lowering already use; no second reading of a query.
- A `match`, and `a if c else b`, which the parser makes a `match`: the fewest of the arms' fewest and the most of their most. So a choice between two places and three is `W0501`, and between two amounts of four is `E0519`.
- `Some(x)` and `Ok(x)` hold what `x` has; `None` and `Err(...)` hold no amount, the "nothing yet" that any other arm or write widens. A value that is still nothing at the call is settled to "not known" before it is judged, so it can never reach the error.
- A `Decimal` name a `match` pattern opens: `Some(amount)` or `Ok(amount)` out of an `Option` or `Result`, a bare name or `x @ ...` binding the scrutinee. A hook in `check_match` after the arms are typed records the local with its scrutinee. `Err(e)` is not followed. `x?` has what is inside.
- A local holding an `Option` or `Result` of a `Decimal` is followed as a `Decimal` local is: neither changes once made.
- An item read by `[...]` from a list or map made where it is read: a list literal, a map literal, or a call such as `sum_by(...)`. `+` on two lists joins them, so an item has either side's places, not the larger.

**Decided here: a list or map in a local is not followed.** Lists and maps are shared heap cells (`docs/book/05-types.md`): `xs.append(2.555)`, `xs[0] = 2.555`, or a write through another name changes what an earlier `xs = [1.50]` said, and the checker sees none of those as writes to `xs`. Following it would be a quiet "fits" on a program that stops. So it stays a warning. Stronger later would need the checker to see every change in place and every alias; that is not small, and is left out.

**Alternatives.** Following a `sum_by` map bound to a local when it is only ever read: needs a scan of every use of the name, and an alias passed to a function still escapes. Left as a warning.

**Example warnings.** `corvid check` over all 187 `.cor` files under `examples/` and `docs/`, with the checker before and after this change: the output is identical. None gave `W0501` or `E0519` before, so there was none to lose; none gives one now.

## Tested

- `cargo test -p corvid-types --lib`: 674 passed, among them 4 new tests in `tests/amount_places.rs`: the total of a ruled column (`sum`, `sum` after `where` in a local, `sum_by(...)["food"]` opened by a pattern, and a four-place column still warned); `max` and `min` opened by a pattern; a choice (two and three places: `W0501`; four and four: `E0519`; two ruled amounts or `0` from a `match`: nothing); an option (opened by a pattern, with a `None` default, with `?`, an unruled one still warned, a list in a local still warned). With the checker files put back to `main`'s, all 4 failed (the four-place choice gave a warning where the error belongs); with the change, all pass.
- `corvid-driver --test the_compiler_says_where_an_amount_cannot_be_shown`: 4 passed, among them a new case, an amount chosen by `if` and one opened from an `Option`, which compiles with no code and gives `$12.50 $12.50` on the interpreter and as a built binary. It was not run against the old checker; there it would have given two `W0501`.
- `corvid-cli --test examples_gallery`: 5 passed, 1 failed. `the_text_api_computes_its_statistics_through_a_python_library` answered "the request handler failed" on this WSL machine, where the Python library it calls is not set up as in CI. The change is in the checker only and changes no running program, so it cannot cause a handler failure; CI runs that test.
- `cargo check --workspace`: clean.

## Not tested

- The rest of the workspace's tests run in CI only.
- No test runs a table total through both engines with this check: the totals themselves are held by `native_table_queries.rs`; this change only stops a warning at compile time.
