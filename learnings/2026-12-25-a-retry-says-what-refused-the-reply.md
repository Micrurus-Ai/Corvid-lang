# A retry says what refused the reply

A prompt with `with repair N` asks the model again when its reply cannot be used. The retry now tells the model what refused the reply:

- A reply that does not fit the prompt's type, or breaks a field's rule: "It failed schema validation: {why}" and "Respond again, matching the required schema exactly.", as before.
- An answer a `with judged` guard's judge scored below its floor: "A judge refused it: {the judge's verdict}" and "Respond again, with an answer the judge will accept." Before, this said the answer failed schema validation, which it had not.

This holds on the interpreter and in a built program.

A trace, a recorded answer or a durable job's journal holding a judged retry in the old words still matches it, because each matches a retry by the prompt's text and the refused reply, not its words. See [replay matches a repair retry by what it answers](2026-12-25-replay-matches-a-repair-retry-by-what-it-answers.md).
