# 2026-12-06: an unsure answer no longer breaks ordinary code

A prompt whose effect declares a confidence below 1.0 gives an answer that carries that confidence:

```corvid
effect unsure:
    confidence: 0.6

prompt pick(question: String) -> String uses unsure:
    """Pick {question}"""
```

Under `corvid run`, such an answer used to fail or misbehave in ordinary code: `.to_json()` and a served response could fail, `["yes", "no"].contains(choice)` and `scores[choice]` could miss, and a method call could fail with a type mismatch. All of these now treat the answer as the value its type says.

Nothing changes in how you write the program. A value typed `Grounded<T>` still writes its sources as JSON.

Still to come, in the proposal "confidence on values": reading a value's confidence in a program, and carrying it in a built binary.
