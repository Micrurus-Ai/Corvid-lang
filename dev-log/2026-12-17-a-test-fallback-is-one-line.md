# A test that takes a fallback is told in one line

2026-12-17. Market readiness item 154.

## What was done

A `try ... else` fallback that answers for a prompt with no recorded answer is announced on standard error. Under `corvid run` the notice shows the question and the line to paste, because the author may have meant to record it. A test often takes the fallback on purpose, and passes. Before, it printed that whole block on every `corvid test` run.

The runtime that `corvid test` and `corvid eval` run on (`source_runtime`) now announces it in one line:

```
corvid: prompt `triage` has no recorded answer, so its `try ... else` fallback answered
```

The setting lives on the `Runtime` (`with_brief_fallback_notices`), not on the interpreter. Sub-interpreters, such as those for parallel arms and calc rules, are created fresh but share the runtime, so a fallback taken inside one is announced the same way.

## Decisions

The finding offered two ways. A line in a test saying the fallback is expected would be new syntax, and it would still not quiet an eval. One line for every check needs no syntax and keeps the notice. Chosen: one line. Nothing is hidden: the check still says which prompt fell back.

## Tested

- `unrecorded_answer_falls_back::a_test_that_takes_the_fallback_is_told_in_one_line` (new): the test passes, standard error has exactly the one line, and no lines to paste. The existing test still holds the full notice under `corvid run`. 7 passed.
- `cargo check --workspace --tests` is clean.
- Not tested: an `eval` taking a fallback. It runs on the same runtime, but no test holds it.
