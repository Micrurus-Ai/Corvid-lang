# A failed citation check can be caught

Status: interpreter built 2026-12-11; compiled code built 2026-12-20. [Breadth test](../launch/breadth-test.md) finding 22.

## What was wrong

A prompt can require its answer to quote the grounded input it was given:

```corvid-fragment
prompt answer(question: String, found: List<Grounded<Note>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} using only these notes: {found}"
```

When the model's reply quoted nothing from the notes, the run stopped with "citation verification failed", and under `corvid serve` the request answered HTTP 500. The program had written the language's answer to a model that cannot answer:

```corvid-fragment
return try Ok(answer(input.question, found)) else Err("The notes do not answer that")
```

and the `else` never ran. A model declining, or answering from its own knowledge, is an ordinary day for an application that asks questions of documents.

## What changes

An answer that fails the check is an outage of kind `Model`, by the rule the language already has: an outage is "a tool, a model, a database or a provider that failed or answered unusably". So:

- `try ... else` answers it, and a fallback that binds the failure reads `Model`;
- `try ... retry` asks the model again, which is what a person would do;
- with no `try`, the run stops with the same words as before.

The uncited answer never reaches the program either way. Nothing new is written in source.

## Alternatives considered

- **Return `Option` or `Result` from every strictly cited prompt.** Every caller would unwrap, including those happy to stop, and the prompt's declared type would no longer be the type it returns. `try ... else` already exists for exactly this.
- **A separate failure kind, `Uncited`.** A fallback rarely needs to tell a model that declined from a model that was down, and a new kind is a new thing to learn. The message says which it was. A kind can be added later without breaking a program that matches `Model`.
- **Leave it a stop, because an uncited answer is a safety matter.** The check still refuses the answer; what changes is only that the program may say what happens next. Stopping the whole request added no protection.

## Compiled code

Built 2026-12-20. A program built with `corvid build` holds a failed check as it holds a model that is down: where a `try ... else` can take it, the uncited answer is released and the call unwinds to the fallback; otherwise the program stops with the same words (until then it stopped there whatever the program wrote around the call). One test runs each case on both engines: `crates/corvid-codegen-cl/tests/parity/citations.rs`.

## Replay

The check runs on the recorded reply in a replay, so the same outage is raised and the same fallback runs.

## Across the tiers

- **Backend:** a route that asks a question of stored rows can answer "the notes do not say" instead of failing.
- **Frontend:** the page shows that sentence in place of an error page.
- **Assistant:** an action an assistant calls returns a typed "not answered" result it can act on.
