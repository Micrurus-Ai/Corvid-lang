# Recorded answers match a repair retry by what it answers

A prompt with `with repair N` asks the model again when its reply does not fit the prompt's type. The retry's text holds the prompt, the reply that was refused, and why it was refused. The words saying why can change between releases.

Every record of a model call now matches a retry as replay does, by the prompt's text and the refused reply, not by those words:

- **Recorded answers** in `answers/<prompt>.jsonl`. An answer recorded for a retry still answers it after the words change. A retry of another prompt text, or for another refused reply, is a new question and is refused by name, as before. Every other question is still matched by its own text.
- **A durable job's record of a model call**, and the record of a request held for approval. A job resumed by a release that words a refusal differently uses the answer it recorded at the retry, and does not ask the model again.

The same holds on the interpreter and in a built program: both go through the same records.

One case is not covered: a job started on a release before this one and resumed on this one, at a retry whose words changed in between. That release kept only a fingerprint of the retry's whole text, so the job asks the model again at that retry. A job whose retry words did not change resumes as before.
