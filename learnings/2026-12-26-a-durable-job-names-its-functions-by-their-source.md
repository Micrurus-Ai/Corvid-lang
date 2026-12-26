# A durable job with a function-calling prompt runs on either engine

A prompt that lets its model call your functions can now run inside a durable job in a built program, as it already did under `corvid run`. The job's saved conversation is named by each function's source text, so a job one engine began is finished by the other. Nothing it was already answered is asked again, and no function whose result is saved runs again.

```corvid
calc stock_of(sku: String) -> Int:
    return 3

prompt answer(question: String, look_up: (String) -> Int, add: (Int, Int) -> Int) -> String:
    """Answer {question}."""

agent main() -> String:
    return answer("How many blue and red mugs are there?", stock_of, (a, b) -> a + b)
```

- **Changing a function's text starts its conversation again**, and so does changing a helper it calls ([what a function reaches](2026-12-26-a-durable-job-names-what-its-functions-reach.md)).
- **A lambda may not read a value from around it** in a durable job, on either engine. A lambda written next to a local it does not read is fine. The interpreter used to refuse that too.
- **Jobs saved by an earlier release** still resume under `corvid run` or the interpreter's worker. A built program refuses such a job and says to resume it on the interpreter.
