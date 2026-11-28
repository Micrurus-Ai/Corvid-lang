# Evaluations in the build (B49)

**Status:** proposal, 2026-11-28. No grammar change (CLI flags and a committed file), so it is built without a review window.
**Owner:** backend (Mac session), launch track step 9.
**Roadmap:** B49 in [backend-ai-roadmap](../backend-ai-roadmap.md). Builds on B21 ([first run without a key](first-run-offline.md)) and the existing `eval` declarations ([Trace-Aware Evals](../reference/invention-catalog.md#trace-aware-evals)).

## The problem

A team changes a prompt, a model or the code around it, and the answers get worse. Nothing in the build notices. Corvid already has `eval` declarations, with assertions on values, on the process (`called`, `approved`, `before`), on cost, on similarity and by a judge. But:
- `corvid test` does not run them. Only `corvid eval` does, and that needs a live model and a key.
- An eval has no score. The ratio a `with confidence 0.8 over 10 runs` assertion observed, and the similarity an `assert similar` measured, exist only in a message.
- The only baseline is the previous run under `target/`, which is not committed, so a regression on one machine is invisible on another. A regression does not change the exit code.
- The test and eval runtimes are two hand-copied, older versions of `corvid run`'s model wiring; both lack the OpenAI-compatible adapter and B21's recorded answers.

## The design

```console
$ corvid test src/main.cor
tests: 4 passed
evals: 3 run from recorded answers
  refund_accuracy   1.00  (baseline 1.00)
  tone              0.90  (baseline 0.90)
  escalation        0.70  (baseline 0.80)  REGRESSED
    assert similar reply, expected min 0.6: 0.62 (baseline 0.81)
FAILED: 1 eval below its baseline. If the change is intended, record it with `corvid test --update-baseline`.
```

- **`corvid test` runs evals too, from recorded answers.** After the `test` declarations, it runs the file's `eval` declarations. Every prompt is answered from B21's `answers/<prompt>.jsonl`, so the run needs no key, costs nothing and gives the same answers on every machine. A prompt with no recorded answer fails with B21's message, which names `corvid run --live --record`. `corvid test --live` asks a model instead, written out because it costs money. `corvid eval` keeps answering as `corvid run` does, through `[models] answers` in `corvid.toml`.
- **One model wiring.** The test, eval and run runtimes are built by one function, `apply_env_llm_wiring` with the recorded-answers adapter in front. This replaces the two copies.
- **Each eval has a score.** An eval's score is the mean of its assertions' scores:
  - a pass-or-fail assertion scores 1 or 0;
  - `with confidence P over N runs` scores the share of runs that passed;
  - `assert similar` and `assert judged` score the value they measured.

  Each assertion's measured value becomes a field of its result instead of text in a message.
- **A committed baseline.** `.corvid-evals/<file>.json` beside the source holds each eval's score and each assertion's score. It sits beside `.corvid-snapshots/`, and like the snapshots it is reviewed in the pull request that changes it. `corvid test --update-baseline` writes it.
- **What fails the run.** A `test` failure, as today. And, when the file has a baseline:
  - an eval whose score is below its baseline;
  - an eval in the baseline that no longer exists;
  - a new eval with no baseline entry that does not pass every assertion.

  The report lists every regressed assertion with its measured value and its baseline value. Because the answers are recorded, the same code gives the same scores, so a lower score is a change in the program, never noise.
- **No baseline yet.** Without a baseline file, the evals run and are reported, and the run says to record one with `corvid test --update-baseline`. Failing evals do not fail the run yet, because an eval measures quality that may start below its target; the baseline is the gate. This is not a consequential default in the no-hidden-defaults sense, since it neither spends nor exposes anything. It is printed on every run, so nobody mistakes it for a gate.

## Alternatives considered

- **Fail on every failing eval, as tests do.** Evals measure quality that may start below its target. A team adopting evals would have to make them all pass before the build could go green, or delete the ones that don't. Gating on the baseline lets an eval start at 0.7 and refuses only a drop.
- **Keep the baseline under `target/`.** It is not committed, so CI and the next developer never see it.
- **A tolerance per eval** (`fail below baseline - 0.05`). With recorded answers, scores are exact, so there is no noise to tolerate. `--live` runs vary, but they are not the gate.
- **A second recorder for evals.** B21's answers already key a prompt by its normalized rendered text, and `--record` builds them from a run's trace. Evals use the same files, so recording once serves both.

## Across the tiers

- **Backend:** a pull request that makes an agent worse fails CI, with the cases that regressed.
- **AI:** a model or prompt change is judged by the team's own evals, offline, before it ships. An assistant changing a prompt can run `corvid test` and read the regressions.
- **Frontend:** nothing yet. The dev console could show eval scores beside an action later. That is not part of this slice.

## Slices

- [x] E1 (2026-11-28). One model wiring for `corvid run`, `corvid test` and `corvid eval` (the two copies removed). `corvid test` answers prompts from recorded answers, with `--live` to ask a model.
- [x] E2 (2026-11-28). `corvid test` runs `eval` declarations. Each assertion's measured value is a field, and each eval has a score.
- [x] E3 (2026-11-28). The committed baseline in `.corvid-evals/`, `corvid test --update-baseline`, regressions fail the run with the cases listed, plus the docs, the tour and the invention catalog's Trace-Aware Evals entry.

## Not in scope

- Running evals in native code. Evals run on the interpreter, as tests do.
- Generating eval cases. `corvid eval promote` and feedback fixtures already do.
- A live-model eval gate. `--live` reports scores but is not compared with the baseline, because a live model's answers vary.
