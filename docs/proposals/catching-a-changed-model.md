# Catching a changed model

Proposal only. A help desk replaces the model that triages incoming tickets. One urgent ticket now goes to the ordinary queue. Its summary still reads well. A developer needs to know which ticket changed queues, where the answers first differed and whether the urgency evaluation caught it.

## Decision

Propose a single comparison operation under the replay command. Give it a manifest of recorded cases, the original application revision, a candidate model or release, and the project's reviewed eval baseline. Require an explicit comparison policy covering allowed changes, sample counts, data destinations and spending. Return one report for the terminal and a versioned JSON representation of the same data. The operation must leave recordings, approved answers and baselines untouched.

## Paired runs

1. **Establish the control.** For each stable case ID, bind the input, source revision, trace, model identity, generation settings, retrieval snapshot and optional eval case. Verify their hashes and replay the original program with recorded responses. Use the [driver's plain replay](../../crates/corvid-driver/src/replay.rs). A missing or redacted input, unsupported trace or failure to reproduce the recorded result makes the pair incomplete. Keep it in the totals.
2. **Change one thing.** For a model comparison keep the same program and inputs. Substitute candidate answers for only the selected model calls, keyed by case, call site, occurrence and request digest. Accept a supplied set of candidate recordings offline. For explicitly authorized live sampling, extend the driver's differential replay to scope the swap to that model. Require an allowed destination, data permission and a hard cost limit before any request. Refuse unbounded spend. Keep clocks, random inputs, retrieval and other calls fixed.
3. **Contain the run.** Never send mail, change a database or request a real approval. A changed tool argument or extra call is evidence of changed behavior. Stop there, show the first difference and mark the final answer unavailable. Never apply an old approval to new arguments or fall back to a live tool.
4. **Separate release changes.** Compare revisions using [trace impact](../../crates/corvid-cli/src/trace_diff/impact.rs) with the recorded model held fixed. If both code and model change, also compare both models on the candidate revision where compatible. Identify prompt, input and retrieval changes using [drift attribution](../../crates/corvid-cli/src/observe_helpers_cmd/eval_drift.rs). Label mixed changes as such. A provider alias without a resolved version gives evidence of changed answers but cannot establish a version change.
5. **Score the same evidence.** Feed matched candidate recordings to the [existing evals](../reference/evals.md) in an isolated answer store. Require a match for every evaluated prompt so old answers cannot mask a change. Use [the baseline comparator](../../crates/corvid-driver/src/eval_baseline.rs) for aggregate and assertion regressions. Show the control score too, so a pre-existing failure is visible. Report missing baselines and unmatched evaluations separately.

## Report

Illustrative output for synthetic tickets, with display of these fields explicitly allowed.

```text
triage-v3 to triage-v4
20 cases    19 comparable    1 incomplete
2 of 19 final answers changed (10.5%)
case 07    queue    urgent -> ordinary    first difference at classify
case 15    summary  wording changed       queue unchanged
case 18    new tool request stopped       final answer unavailable
urgent_queue    baseline 0.95    control 0.95    candidate 0.90    down 0.05
Review case 07 and supply a recording for the new request in case 18.
```

Compare typed fields exactly, ignore object key order, preserve list order and report numeric deltas. Count text changes separately from failed assertions. Hide raw values unless permitted. For variable answers require repeated paired samples under the declared policy and show counts and spread per version. A single observed difference cannot establish a trend.

Warn on changed answers even with passing scores. Fail on a baseline regression or a change forbidden by the policy. Give incomplete evidence a distinct nonzero status, including empty input or exhausted budget. Preserve any known failures in that report. Never refresh the baseline on comparison.

## Alternatives

Plain replay can reproduce yesterday's answer indefinitely. A trace comparison alone can show a changed call that has no visible consequence. An aggregate score can hide two cases moving in opposite directions. Pairing all three gives the reviewer a concrete case and a measure of its impact.

## Delivery

Start offline with fixed recordings and tests for identical answers, harmless wording, a flipped decision, a changed tool request, redaction and missing samples. Assert zero external dispatches and byte-identical baseline files. Next support release pairs, then separately authorized sampling with budget exhaustion tests. Keep orchestration in the driver and compare recorded results from either execution mode through one report. Refuse unsupported trace formats explicitly. No new language syntax, hosted monitoring, automatic model rollout or paid run is proposed here.
