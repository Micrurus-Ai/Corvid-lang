### A failed citation check is an outage `try ... else` catches

**Why.** Breadth-test finding 22: when a model's answer quoted nothing from the notes it must cite, the run stopped and a served request answered HTTP 500, even with `try ... else` written round the call. The notes example in the gallery had that `try ... else` and it never ran.

**What changed.**
- A new runtime failure, `AnswerNotCited`, of kind `Model`. The interpreter raises it where it used to raise a plain error, so the one outage rule makes it catchable by `try ... else` and retried by `try ... retry`. With no `try` the run stops with the same words as before.
- The message has one copy: compiled code's check prints the same failure instead of its own string.

**Decisions.** The alternatives are in the [proposal](../docs/proposals/a-failed-citation-check-can-be-caught.md).
- *Kind `Model`, not a new kind.* The outage rule already covers a model that "answered unusably"; the message says which it was.
- *The check is as strict as before.* The uncited answer still never reaches the program; only what happens next is the program's to say.

**Narrowing.** Compiled code still stops at a failed check rather than holding the outage. It refuses loudly and never lets the answer through. Holding it is filed.

**Three tiers.** Backend: a route that asks a question of stored rows can say "the notes do not answer that". Frontend: the page shows that sentence, not an error page. Assistant: an action returns a typed "not answered" it can act on.

**Tested.** Three tests run `corvid` on a real database with recorded answers: the fallback runs when the answer quotes nothing; with no `try` the run stops and says why; an answer that quotes the note is returned and the fallback does not run. The gallery's notes example and the recorded-answer tests pass beside them.

**Not tested.** `try ... retry` on this failure, and a fallback reading the failure's kind, have no test of their own; they follow from the kind. A replay of a run that took the fallback was not run.
