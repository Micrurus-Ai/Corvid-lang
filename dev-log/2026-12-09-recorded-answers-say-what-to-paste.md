### A missing recorded answer shows the question and a line to paste (market readiness 16)

**Why.** A project answers its prompts from `answers/<prompt>.jsonl` until a model is connected. The file's format was written down nowhere. The message for a question with no answer named the prompt and the record command only, so answering by hand meant guessing the exact text the prompt sent and the JSON form of its return type. A sum type's form could be learned only from compiler tests.

**What changed.**

- **The message.** `missing_answer` in `llm/recorded.rs` writes the question the prompt asked, the file to add to, and one JSON line to paste. Pasted unchanged, the line answers the call.
- **The line's shape.** `answer_template` fills the `answer` from the output schema the call already carries, the same schema a live model is given. Text is `""`, numbers are zero, a list is empty, an optional value is shown filled in, and a sum type is its first variant. A prompt with no schema gets `""`. The line is written field by field, question first: a JSON object's key order depends on a serde_json feature that the CLI build and the runtime's own tests set differently, which the end-to-end test caught.
- **The reference.** [Recorded answers](../docs/reference/recorded-answers.md) gives where answers live, the line format, what `asked` must match, and how each type is written. The quickstart, the evals page and the reference index link to it.

**Design.** The template is built from the schema, never from a second table of types, so a new type that reaches the schema reaches the message (single source of truth). The first variant of a sum type is chosen because a template must be one valid value; the reference says how to write the others. The message stays an error: a missing answer is still refused, never guessed.

**Three tiers.** AI: the prompt's declared return type shapes the line, so the answer a developer writes by hand is checked by the same decoding a model's answer is. Backend and frontend: a served route or a page that calls the prompt fails with the same message; reloading answers without a restart is item 17.

**Tested.** A runtime test with a schema holding a record, an optional number, a referenced sum type and a list checks the question, the line and that pasting it answers the call. A CLI test makes a project, runs it, pastes the printed line into `answers/triage.jsonl`, runs again, then edits the line to the other variant and runs again. The native tier was run by hand on the same project and printed the same message; it has no automated test of its own, and passes the runtime's text through `prompt_failure`. The tests were not run against the old code; both look for the line to paste, which the old message did not have.
