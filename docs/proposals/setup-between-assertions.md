# Setup between assertions

Proposed 2026-12-17 for grammar review. Allow one working day for feedback from the interface team before changing the grammar. Today the second assignment below gets E0060.

```corvid-fragment
calc double(n: Int) -> Int:
    return n * 2

test doubles:
    first = double(2)
    assert first == 4
    second = double(first)
    assert second == 8
```

Allow the same order in an eval. An app can check an empty board, call the action its button and assistant share, then check the saved card. Moving the write above both assertions would destroy the observation of the empty board. Splitting the test would give the second half a fresh database.

## What runs

Keep the existing test header, trace fixture and approvals policy. At the top level of the body allow any existing setup statement or assertion in source order. Keep current requirements on the presence of assertions. No new keyword, nested assertion, early return or change to binding rules. A later binding is invisible to an earlier assertion. Evaluate each expression once. Capture comparison operands and the result at that line so later changes cannot alter a failure report.

Create the isolated database, mocks, approval policy, replay cursor and local scope once per test. A failed comparison records its failure and execution continues, including later setup. An assertion is no guard for a later write. A setup error stops execution at its own line. Keep prior outcomes and label the remaining assertions as unrun in the report. Never send a later prompt, request approval or write a later snapshot after that stop.

Assertions on recorded fixtures keep reading the supplied trace. Assertions about calls during this run see only calls made up to their line. Keep model usage and costs cumulative across the body. An eval that measures a reply before a second prompt must judge the first reply there, once.

## Representation and scoring

Replace separate setup and assertion lists in TestDecl and EvalDecl with one ordered sequence of statement or assertion steps, preserving source spans. Normalize old serialized bodies into setup followed by assertions on read. Resolve, check effects and lower in that order. Keep one assertion iterator over the sequence for diagnostics, snapshot names, filtering and baselines. Number only assertions. Inserting a setup line must leave snapshot numbers and the occurrence number of repeated labels intact.

Reuse TestExecution's scoring rule. A completed eval takes the arithmetic mean of the same assertion scores it uses today. Scores of 1 and 0.6 give 0.8 regardless of how many setup lines run. A setup failure anywhere scores zero, even after a pass. Preserve the existing empty-run score. Do not invent a numeric measurement for an unrun assertion or count it as a pass. Keep a setup failure visible to the baseline comparison and prevent a partial run replacing a good baseline.

## Interpreter and native code

Use a single ordered test plan. The interpreter keeps one evaluator and executes each setup step or existing assertion evaluator in turn. For native execution lower the steps into one test entry with locals live across assertions. Pass each assertion's index and evaluated values to the same reporting and scoring logic. A setup failure branches to cleanup with the failing span and accumulated results. Release locals and end the test database on either exit. Do not re-run setup to obtain a comparison value. The test harness owns fixture loading, scoring and report formatting for both paths.

## Other forms considered

A separate setup block before each assertion makes short tests harder to read and raises questions about scope. A helper returning all intermediate values hides when an effect happens. Sorting two lists by source location loses order for generated steps and makes every runner reconstruct it.

## Slices and proof

1. After review, update the grammar, parser, formatter and source tooling together. Round-trip alternating steps, reject use before binding, and retain errors for misplaced directives. Keep E0060 reserved.
2. Carry order through checking and lowering. Load a legacy fixture and compare its assertion labels, repeated labels and snapshot numbers with a newly lowered one.
3. Run the same programs in both execution paths before shipping. Check empty, write, read and a second isolated run. Prove a failed comparison continues and a failing setup stops before a mocked tool. Compare spans, values, traces, approval counts and snapshots.
4. Exercise test and eval entry points, filters and baseline updates. Prove the 0.8 and zero cases above. Update the testing chapter and the reference together when the examples run.
