# A model is told a broken rule in the same words

This page is the record the next release's notes copy under its own heading, because the words a model reads on a `with repair N` retry, and the message of a refused `from_json`, changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A value read as JSON that breaks a built-in rule (`between`, `len_between`, `not_blank`, `at_most_places`) is told the sentence a run, a built program and the compiler already say for it: the value's path, what to write (or the rule's `else` words), the value, and the rule as the source spells it. This holds for a model's reply (the text a `with repair N` retry sends the model, and the unusable-reply failure after the last retry), a tool's answer, and `T.from_json`, on the interpreter and in a built program.

- A rule without words. For `age: Int where between(0, 150)` and a reply with `969`:
  - before: "at `age`: expected a number between 0 and 150, found 969"
  - now: "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)"
- A rule with words. For `quantity: Int where between(1, 99) else "Order between 1 and 99"` and `100`:
  - before: "at `quantity`: Order between 1 and 99 (found 100)"
  - now: "`quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses)"

A model now reads different words when it is asked to repair a reply that broke a rule. What is accepted or refused, and how many retries are made, are unchanged.

## Who is affected

A tool, test or log reader that matches the `message` of a `JsonError` from `from_json`, a prompt's unusable-reply failure, a tool's unusable answer, or a recorded repair prompt, for a value a built-in rule refused. A trace recorded on an earlier release of a call that was retried after breaking a rule holds the old retry text, and still replays: replay matches a retry by the prompt's text and the reply that was refused, not by the words that say why. A recorded answer in `answers/` for such a retry is matched the same way, and still answers it. A durable job started on the earlier release and resumed on this one asks the model again at that retry, where it would have used the answer it recorded: the earlier release kept only a fingerprint of the retry's whole text, which cannot be read back. A job started on this release is named by what its retry answers, and resumes across a later rewording without asking again.

## What to do

Read the new words. `JsonError`'s `path`, `expected` and `found` are unchanged, so a program that reads those keys is not affected.
