# A repair retry continues the conversation, with its functions

This page is the record the next release's notes copy under its own heading, because what a model is sent on a `with repair N` retry of a function-calling prompt changed for a program that worked on the last release. It is not a release's notes by itself.

## What changed

A prompt that lets its model call functions, with `with repair N`, asks again when its answer is refused (by a `with judged` guard, or by its type):

```corvid
prompt triage(text: String, lookup: (String) -> String) -> String:
    with repair 1
    with judged "names when the order shipped" min 0.5
    """Triage {text}"""
```

- **Before,** the retry was a new request: the prompt's text, the refused answer and why it was refused, with no functions and none of the conversation. The model could not see what `lookup` had told it.
- **Now,** the retry is one more turn of the same conversation. The model is sent every turn so far, every function result included, then its refused answer, then a message saying what refused it, in the same words as before ("A judge refused it: …" / "It failed schema validation: …", then "Respond again, …"). The functions are still offered. Calls made during the retry count toward the same limit of eight calls; once that is spent, the retry may only answer.

This is on the interpreter (`corvid run`, `corvid serve`, `corvid test`). A program built with `corvid build` still retries the old way until its half lands.

What is accepted or refused, and how many retries are made, are unchanged. The model reads more, so a retry costs more input tokens than before, and is likelier to be right.

## Who is affected

- A tool or test that reads the requests a function-calling prompt sends, and expects the retry as a request with no functions.
- A durable job's journal now holds the retry's turns with the conversation's own, not as a separate model call. A job saved by an earlier release still resumes on the interpreter without asking its retry again: the old retry is read from where that release saved it.
- A trace recorded by an earlier release, holding a retry of a function-calling prompt, does not replay at the retry: the run now sends a different request there. A trace recorded on this release replays, whatever words say why the answer was refused.

## What to do

Nothing, unless you read a function-calling prompt's requests yourself, or replay a trace of such a retry recorded on an earlier release; record that trace again.
