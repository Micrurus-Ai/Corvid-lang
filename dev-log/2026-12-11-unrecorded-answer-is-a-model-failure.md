### A question nobody recorded is a model that could not answer

**Why.** The first AI tester's help desk failed on every ticket it had no recorded answer for: HTTP 500, ticket lost (market readiness, item 93). It found no way to handle that. There was none: `try ... else`, the language's answer to a model that cannot answer, did not catch a missing recording. I confirmed it with the tester's program before changing anything: with `try triage(...) else Normal` the request still failed.

**Decision** ([proposal](../docs/proposals/unrecorded-answer-is-a-model-failure.md)). For a project that answers from recordings, the recordings are its model. A question outside them is a `Model` failure, which `try ... else` catches.

**What changed.**
- The runtime's error for a missing recording has its own kind, `NoRecordedAnswer`, classed as a `Model` outage by the one rule the interpreter, compiled code and replay all read. It was the catch-all `Other`, which nothing can catch.
- When a fallback answers for one, the interpreter prints the message (the question, the line to paste) on standard error, headed "answered by a `try ... else` fallback".
- The recorded-answers reference, the errors chapter and the quickstart each say how to handle a question nobody recorded, with a compiled example.

**Alternatives refused.** A stand-in model that answers anything: every demo would run and every answer would be wrong without saying so. A project setting: a second place to say what the program's own `try ... else` says, and one switch for something that differs call by call.

**Three tiers.** The route keeps the request's work; the page shows "not triaged yet" from the same `Option`; a later model run or a person fills it in, and a replay takes the same fallback because the failure is recorded with its kind.

**Tested.** `unrecorded_answer_falls_back`: a fallback answers an unrecorded question and says so, and stays quiet for a recorded one; the failure reads as `Model`; without a `try` the run stops with the line to paste; a served route answers 200 from its fallback while a route that handles nothing still answers 500. Before the change the served case was a 500 (seen with the tester's program). The related command-line tests (22), the interpreter's and runtime's unit tests (1,052) and the docs examples pass.

**Not tested.** A compiled program: the outage rule is shared, and no test here runs a native build against a missing recording (the proposal's second slice). The notice is printed by the interpreter; whether a compiled program prints it is not checked.
