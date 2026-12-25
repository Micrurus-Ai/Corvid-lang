# A served action cannot ask a terminal

[Proposal](../docs/proposals/a-served-action-cannot-ask-a-terminal.md). Readiness item 393, found with 379 (#1298).

## What it is

An action, a route or a scheduled job that can reach `ask` or `choose` compiled, and failed only on the request or run that reached the question. It is now refused when checked, `E0747`, naming the entry, the calls that lead to the question and what to do. `corvid check`, `corvid serve` (before it listens) and `corvid build` all run the checker, so all three refuse it with one sentence, on both engines.

## Decisions

- **Reach is the effect analyzer's.** `effects::person_question_in_block` (`effects/person_question.rs`) walks breadth first with the analyzer's own body collector and import resolution, the ones that decide whether an agent reaches the `human` effect; it adds only the way there. `BodyEffects` gained `asks`, the first `ask` or `choose` a body writes, kept apart from the `human` effect name, which `uses human` also adds without asking anyone.
- **What counts.** Actions, server routes and schedule targets. `main` and `public` agents are not entries: they run where their caller runs. An action a schedule runs is refused once.
- **No warning period.** `docs/stability.md`, "New refusals": no one was ever at the terminal to answer, so no correct program changes.
- **The job sentence of #1298 changed.** It said "Ask in an action a person calls", which this makes wrong. It now says "Give the job the answer as its input when it is enqueued".
- **The runtime refusal stays** for an agent queued by name, known to be a job only when queued, and for a served request that still reaches a question some way the analyzer cannot see. The served half of #1298's test, an action that asked, is now refused before serve starts, so it moved to the new test as a refusal.

## Found

- The effect analyzer follows a call by name, not a call of an agent as a method (`value.helper()`). Such an agent's effects count for neither this check nor `@trust`. Filed for the readiness list.

## Tested

See the pull request.
