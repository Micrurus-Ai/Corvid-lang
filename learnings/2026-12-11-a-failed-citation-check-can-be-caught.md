# 2026-12-11: catch an answer that cites nothing

A prompt that `cites ... strictly` refuses an answer that quotes nothing from its grounded input. You can now say what happens next:

```corvid-fragment
prompt answer(question: String, found: List<Grounded<Note>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} using only these notes: {found}"

agent asked(question: String, found: List<Grounded<Note>>) -> Result<Grounded<String>, String>:
    return try Ok(answer(question, found)) else Err("The notes do not answer that")
```

- The refused answer never reaches your program.
- `try ... else` runs the fallback; `try ... retry` asks the model again.
- With no `try`, the run stops with "citation verification failed for prompt `answer`", as before.
- The failure is of kind `Model`, the same kind as a model that is down.

This works under `corvid run` and `corvid serve`. A program built with `corvid build` still stops at a failed check; catching it there is planned.
