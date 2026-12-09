### Plan recorded: pure functions as a headline feature

The owner set a seven-phase project on 2026-12-09: rename the pure function keyword `fn` to `calc`, drop the keyword from lambdas, and build on the guarantee that a calc only computes (validation in every tier from one rule, compile-time evaluation, checked promises, calcs in database queries, caching, calcs as assistant tools).

Recorded as [the plan](../docs/proposals/pure-functions-as-a-headline.md) and on the launch track of the backend and AI roadmap, ahead of the announcement. No code changes here. Each phase writes its own proposal when it starts.

Counted for Phase 1's migration: 219 `fn` declarations and 16 lambdas in `.cor` files, and about 49 declarations and 100 lambdas in documentation code blocks.

Left for Phase 1's proposal: how a function type is written once `fn` is gone from lambdas, and what the grammar reference says during the release in which `fn` is still accepted.
