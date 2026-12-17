# The list-method loop writes in a lambda that reads names around it

**What.** Following [the capture-free step](2026-12-17-list-method-loop-inlines-its-lambda.md): a lambda passed to `map`, `filter`, `any`, `all` or `fold` that reads names from around it, such as `cards.filter(c -> c.owner == owner)`, is now written into the loop too. The locals it reads become parameters of the loop, under the same ids and names, and are passed at the call. So the body reads them as it did and no call is made per item. Which locals those are is `outage_lift`'s `free_locals`, the rule that already decides what a lifted lambda takes. Any function value that is not a lambda is still called through the value.

**Tested.**
- New `function_values::list_methods_with_a_lambda_that_reads_names_around_it`: filter, map, fold, any and all with lambdas reading text, a number and a list from around them, on records and numbers, on both tiers with the binary's allocations counted.
- The parity suite (374) and codegen lib (69).
- `cargo check --workspace --all-targets`.

**Not measured.** The benchmark's lambdas capture nothing, so this step was not timed. It removes the same per-item call the capture-free step removed, for lambdas that capture.
