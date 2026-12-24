# A job that asks a person is refused by name

[Proposal section](../docs/proposals/a-job-runs-with-its-projects-settings.md#the-decision-a-question-to-a-person-is-refused-where-no-one-can-answer). Readiness item 379, found with #1282.

## What it is

The runtime builder answers `ask` and `choose` from the terminal unless told otherwise, and neither the worker of `corvid jobs run` and `corvid schedule run` nor `corvid serve` told it otherwise. A job's `ask` printed its question to the worker's output and read the worker's standard input; a served request's `ask`, durable run or not, read the server's. Either hung on a terminal no one watches, or took whatever was on it as the answer.

Both now name `corvid_runtime::human::NoOneToAsk`, which refuses with a new `RuntimeError::NoPersonToAsk` naming the question, why no one can answer it and what to do.

## Decisions

- **A refusal, not an `Err`.** `ask` gives a `T`, not a `Result`, so the refusal stops the run. It is a decision, not an outage.
- **Two sentences, one answerer.** A job: "a job has no person waiting on it. Ask in an action a person calls, or give the job the answer as its input when it is enqueued". A served request: "a served request's caller is not at the server's terminal. Take the answer as the action's input, so the page or client asks for it".
- **Serve's public answer is fixed.** `500 no_person_to_ask`, from `public_failure_text::NO_PERSON_TO_ASK`, with no question text, since that can hold data. The server log carries the full sentence.
- **Holding the question for the caller** is the stronger design for a served request (as an approval is held). It is recorded in the proposal and not built here.
- **Native code** does not compile `ask` or `choose`, so a built job runner never reaches one. When it does, it must give the same refusal.

## Found

- The default answerer, the terminal, is a hidden default that every runtime with no person at a terminal must override by hand. A refusal at check time, or when serve starts, for an action or a job agent that can reach `ask` is recorded in the proposal as still to do.

## Tested

See the pull request.
