# A test runs in the order it is written

Market readiness, item 20b. Status: decided, to build.

## The problem

A `test` or `eval` body is its setup, then its assertions. A line of setup after the first `assert` is refused (`E0060`: move it up, or start another test):

```corvid
test a_card_moves:
    board = new_board()
    card = add_card(board, "Ship it")
    assert card.column == Todo
    moved = move_card(card, Done)        # E0060
    assert moved.column == Done
```

The natural test checks a step, takes the next step, and checks again. Today it must be written as two tests that repeat the setup, or with every step first and every check after, which no longer reads as the story it tells and cannot check a value before a later step changes it.

## The design

A test's lines run in the order written. An assertion checks the values as they are at its line.

```corvid
test a_card_moves:
    board = new_board()
    card = add_card(board, "Ship it")
    assert card.column == Todo
    moved = move_card(card, Done)
    assert moved.column == Done
```

That is the whole change for the person writing it: the example above is accepted.

What stays the same:

- **Every assertion is evaluated.** A failed assertion is reported and the test goes on, so one run shows every failure, as today. A step that fails (an error in a setup line) stops the test there: the assertions after it are reported as not run, naming the line that stopped it.
- **The report.** One line per failed assertion, quoting its source, with both sides of a comparison.
- **Scores and baselines.** An eval's score is still computed from its assertions in order.

## The parts with a choice

**An assertion repeated over runs** (`assert ... with confidence 0.9 over 20 runs`) runs the test's lines again for each run. It will run the lines *above it*, in order, and then check. Lines below it are not part of what it measures. This is what it does today when everything above it is setup, so existing tests mean the same.

**Assertions about what happened** (`assert called lookup`, `assert called a before b`, `assert approved ...`, `assert cost < $0.10`) look at the run's record. They will look at the record *up to their line*. So

```corvid
    assert cost < $0.05
    summary = summarize(notes)
    assert cost < $0.25
```

checks the cost before and after the model call. Today all such assertions sit after all setup and see the whole run; written last, they still do.

**A snapshot** (`assert_snapshot value`) is taken at its line.

## Why this form

- **It reads as it runs.** No rule to learn. The rule that existed ("setup first") was the thing to learn.
- **Nothing is added.** No new keyword, block or annotation.

Considered and not chosen:

- **Stop at the first failed assertion.** Simpler to build, and what many test tools do. Corvid's reports show every failure in one run, and an eval's score needs every assertion measured; stopping would change both.
- **`step:` blocks** grouping setup with its assertions. More to write for what order already says.
- **Keeping the rule and improving the message.** Done as `E0060`; this is the widening it promised.

## How it is built

1. **Syntax tree.** A test body becomes one ordered list of steps, each a statement or an assertion. `TestDecl` and `EvalDecl` keep exposing the assertions as a list, with each one's position among the steps, so the tools that read assertions (`corvid callers`, claim coverage, the dependency graph, baselines) are unchanged.
2. **Checker.** Names are in scope from the line that binds them. An assertion may use only names bound above it; using one bound below is the ordinary "undefined name".
3. **Runner.** The interpreter runs the steps in order, evaluating each assertion where it stands. A repeated assertion runs the steps above it per run; an assertion about what happened reads the record so far.
4. **`E0060`** is removed, with its reference entry.

One pull request for 1 to 3 on the interpreter, where tests run; one for the docs and the removal.

## Three tiers

A test of a whole feature crosses the tiers: call an action, check the stored row, render the page, check the form. That is a sequence of steps with a check after each, which this makes writable as one test.

## Tests

- Setup between assertions is accepted, and each assertion sees the values at its line: a value reassigned later does not change an earlier assertion's result.
- Every failed assertion is reported; a failing setup line reports the assertions after it as not run, naming the line.
- A repeated assertion in the middle of a test measures the lines above it only.
- `assert cost` and `assert called` before and after a call give different answers.
- A snapshot in the middle of a test holds the value at its line.
- Existing tests and evals, and their baselines, give the same results and scores.
