# An unchecked budget says why

Asked for by Desktop before launch. A `@budget` whose worst case the compiler could not work out used to compile in silence: the budget was held only while the program ran, and nothing told the author that the compile-time check had not happened.

**What changed.** When an agent's cost bound is unknown, the compiler gives warning `W0252` on the agent's `@budget` line. It names each reason in the application contract's own words (the same `unknown_because` messages, each said once), and says the budget is still held while the program runs, against what each call actually costs. The warning travels with the lowering notes, so `corvid check`, `corvid run`, `corvid serve`, `corvid build` and the editor all show it, and the program still compiles.

**When effects declare a cost.** The type checker holds a budget to the costs its prompts' effects declare (`cost: $0.05`), and a call past them is refused (`E0250`). The `cost-budgets` tour shows exactly that. For such an agent, the warning says the budget is checked only against those declared costs, not against what the models charge, and gives the reasons. Saying "not checked" there would have been untrue.

**The book.** The gate that runs the book's programs refuses one that warns. `docs/book/04-syntax.md`'s `@budget` example now declares a priced model, a `max_tokens` and a longest input, so its budget is checked; the page says what the compiler works out and when it warns. The gate passed a word to `main` only when its parameter was a plain `String`; it now passes it to a `String` with a rule too (`scripts/book_runs.py`).

**Where else the warning shows.** Fourteen programs in `examples/` warn. Twelve are bundle fixtures whose source hash is recorded in a signed or recorded bundle (`failing_*`, `sentiment_classifier_bundle*`), so their text is left as it is. The other two are `shared_library_catalog` and `model_provider_routing`. The tours `cost-budgets` and `dimensional-effects` warn with the declared-costs wording; `dynamic-fan-out` does not warn. No test or gate refuses these warnings.

**Filed.** 762: a model's own `max_tokens` is sent on every call that sets none, but the bound does not count it.

**Why a warning and not an error.** The run's budget does hold such a program; refusing it would break programs that compile today and add no safety. An unbounded loop or recursion under a budget, and a billed model with no price, were already errors and stay errors.

**One source.** The reasons are the contract's `cost_bound` reasons, not a second list. The warning is built in `pipeline/priced_budgets.rs`, which already judged the known bound.

**Claims.** The README said "Where no limit is declared, the budget is enforced as the program runs" and "AI cost: Checked at compile time". Both now say the compiler says why when it cannot check. The front-page claims rows name the new tests; the limits note lists what a proven bound needs; the feature catalog's `@budget` entry says the same.

**Alternatives.** An error under `@budget` when the bound is unknown (rejected above). A note only in `corvid check` (rejected: a person who only runs `corvid run` or `corvid build` would still not be told).

**Tested (macOS).**
- New: `an_unchecked_budget_says_why` (2: the message carries the contract's reasons on the `@budget` line; the editor is shown it) and the cli test `check_run_and_build_each_say_an_unchecked_budget`.
- Also passed: corvid-driver lib 378, `error_reference` 7 (with `docs/reference/errors.md` regenerated), every driver and cli test that uses `@budget`, corvid-lsp tests, `a_built_server_compiles_without_warnings`, `bundle_integration`, `demo_project_defaults`, `shared_library_catalog`, the abi's embedded tests, bind generation, and `scripts/launch_check.py --on-a-pull-request`.
- The warning fires on 14 of the examples (for instance `model_provider_routing`); I read its output on those by hand.

**Not tested.** `corvid serve` printing the warning was not run by its own test; it reads the same lowering notes as `run`. Windows and Linux (CI runs them).

**Readiness.** 758 is filed by #1577; it is ticked, with its text corrected (loops and unpriced models were already errors), once #1577 is on `main`.
