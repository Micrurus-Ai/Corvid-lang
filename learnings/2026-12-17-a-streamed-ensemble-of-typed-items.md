# An ensemble can answer a stream of typed items

2026-12-17

A prompt that streams typed items can now take an ensemble's vote:

```corvid
prompt plan(goal: String) -> Stream<Step>:
    ensemble [a, b, c] vote majority
    """Plan {goal}"""
```

Each model answers with the whole list. The vote picks the list most models gave, and `for step in plan(...)` reads it item by item.

- Before, this failed with "the value is List where its type says Step": the vote compared each answer as if it were one item.
- The adversarial check and confidence escalation read a typed stream's whole answer the same corrected way, and so does a test's stand-in answer for any of them.
- On the interpreter today. A built program still refuses a typed stream with an ensemble by name; native code is being widened to run it.
