# A question with no recorded answer is a model that could not answer

Market readiness, item 93. Found by the first AI tester on 2026-12-11.

## The problem

A project that answers from recorded answers (`[models] answers = "recorded"`, the default for `corvid new`) fails on any question nobody recorded. Under `corvid serve` that is an HTTP 500 and the request's work is lost. A help desk that takes free text from strangers fails on every real ticket.

The language already has the answer to "the model could not answer": `try ... else`.

```corvid
agent submit(ticket: NewTicket) -> Result<Ticket, String>:
    label = try Some(triage(ticket.message)) else None     # None: not triaged yet
    ...
```

It catches a model that is down, a timeout, an unusable reply. It does not catch a missing recorded answer, which is raised as a plain error. So the fallback an author wrote for exactly this runs against a live model and not in the mode every new project starts in. The tester wrote none because no page connects the two; had it found `try ... else`, it would not have worked.

## The decision

**A question with no recorded answer is a `Model` failure.** `try ... else` catches it, `else failure -> ...` reads it (`failure.kind` is `Model`, `failure.message` is the message with the line to paste), and without a `try` it stops the run with the same message as today.

Why this is right: recorded answers are the model, for a project that has no other. A model that has no answer for a question is a model that could not answer. A program that handles that for a live model should behave the same offline, or the offline mode tests a different program.

**Nothing is hidden.** When a fallback answers for a missing recording, Corvid says so on standard error, with the question and the line to paste, the same text an uncaught one prints. An author who meant to record the answer sees that they have not; a test that passes through its fallback says it did.

## Alternatives considered

- **A stand-in model that answers anything** (the first choice of each type, or an echo). It would make every demo "work" and make every answer wrong without saying so. Refused: Corvid never guesses an answer.
- **A setting, `[models] unrecorded = "fallback"`.** A second place to say what `try ... else` already says in the program, and a project-wide switch for something that differs call by call.
- **Leave it a hard error and document `--live --record`.** That is the cure for the author at their desk. It does nothing for a running server that meets a question it has not seen.

## Every tier

- **Backend:** the route keeps the ticket and marks it untriaged instead of failing.
- **Interface:** the page shows the ticket with "not triaged yet", from the same `Option`.
- **AI:** a later run with a model, or a person, fills it in. Replay serves the recorded failure, so a replayed run takes the same fallback.

The interpreter, compiled programs and replay all read one rule (`RuntimeError::outage_kind`), so the change is made once.

## What does not change

- Without `try`, an unrecorded question stops the run and prints the question and the line to paste.
- A missing model (`no model is named`), a missing key, and a bug are still not failures a fallback catches.
- `corvid run --live --record` still records.

## Slices

1. The failure kind, the notice, and tests on the interpreter and under `corvid serve`; the book's prompts and errors chapters, the quickstart and the recorded-answers reference each say how to handle a question nobody recorded.
2. The same test for a compiled program. The rule is shared; the test proves it.

## Not in this proposal

A way to demo on unseen input with a real model and no account. That is hosting a model, the owner's decision.
