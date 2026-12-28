# A job that runs again pays for nothing twice

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A durable job that runs again no longer repeats an embedding, speech, an image, a transcript, a reranking, a call to an imported model file or a streamed connector call.**

- **Before:** a job's journal held its prompts and its tool calls. Every other call to a model was made again each time the job ran again, after a failure, a wait or an approval, and a hosted one was paid for again.
- **Now:** each of these calls is recorded in the job's journal when it answers, and a job that runs again is served the recorded answer: the same vector to the bit, the same bytes, the same segments. A call that failed records nothing and is made again. A transcript and a streamed connector call are recorded when the stream ends; one that failed, or that the program stopped reading, is made again.
- It holds on the interpreter and in a built program, which keep one journal: a job one of them began, the other resumes without asking again.
- The journal keeps each answer in full in the queue's database, a generated picture or recording included.

**What to do:** nothing. A job that began on an earlier release resumes on this one: what its journal holds is served, and a call it does not hold is made once and recorded.

A program that relied on a retried job asking again, for a fresh picture or a fresh vector, now gets the first answer back for the rest of that job. A new job asks again.

## What did not change

- A prompt and a tool call were already journaled, and are named in the journal as before.
- A tokenizer runs in-process and is not journaled.
- Outside a durable job nothing is journaled.
- A request held for approval on `corvid serve` still makes these calls again on each approval. Its record does not hold them yet.
