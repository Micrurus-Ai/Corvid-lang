# Evaluations in the build

`corvid test <file>` runs the file's `test` declarations, then its `eval` declarations. Every prompt is answered from the project's recorded answers in `answers/` (see [first run without a key](../proposals/first-run-offline.md)), so the run needs no key, costs nothing and gives the same answers on every machine. Each eval gets a score, and a score below the committed baseline fails the run.

```console
$ corvid test src/main.cor
evals:
  starter_summary  0.39  (baseline 0.89)  REGRESSED
    assert summary.urgent: 0.00 (baseline 1.00)

FAILED: 1 eval regressed against the baseline. If the change is intended, record it with `corvid test --update-baseline`.
```

## Answers

- A prompt with no recorded answer for what it asked fails, showing the question, a line to paste into its [answers file](recorded-answers.md), and the command that records one: `corvid run --live --record`.
- `corvid test --live` asks a model instead. It costs money, so it is written out. A live run's scores are reported but vary, so record a baseline from recorded answers.
- A `mock` declaration for a prompt still answers before the recorded answers, as in any test.

## Scores

Each assertion scores from 0 to 1:

| Assertion | Score |
| --- | --- |
| `assert <expr>`, `assert called`, `assert approved`, `assert ... stops at`, `assert cost`, `assert ... before ...`, `assert_snapshot` | 1 when it passes, 0 when it does not |
| `assert <expr> with confidence P over N runs` | the share of the N runs that passed |
| `assert similar <a>, <b> min M` | the similarity it measured |
| `assert judged ... min M` | the judge's score |

An eval's score is the mean of its assertions' scores, or 0 when its setup fails. A report names each assertion by its source text, such as `assert summary.urgent`.

## The baseline

`corvid test <file> --update-baseline` writes each eval's score and each assertion's score to `.corvid-evals/<file>.json` beside the source, with schema `corvid.eval_baseline.v1`. Commit it with the change that moved the scores, so the pull request shows the change. Assertions are matched by their source text, in order.

A run with a baseline fails when:
- an eval's score is below its baseline score (the assertions whose scores fell are listed);
- an eval in the baseline is no longer in the file;
- a new eval, not in the baseline, does not pass every assertion.

A baseline that cannot be read, or has another schema, fails the run. It is never treated as missing, so a damaged file cannot switch the gate off.

With no baseline file, the evals run and are reported, and the run says how to record one. A failing eval does not fail the run then, because an eval measures quality that may start below its target. The baseline is the gate, so a team can adopt an eval at 0.7 and refuse only a drop.

A `test` declaration must always pass, as before.

## Not in scope

- Running evals in native code. They run on the interpreter, as tests do.
- Comparing live runs with the baseline. A live model's answers vary.

[Proposal](../proposals/evals-in-the-build.md).
