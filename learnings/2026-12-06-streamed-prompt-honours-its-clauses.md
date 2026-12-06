# 2026-12-06: `cacheable`, `judged` and `calibrated` now apply to a streamed prompt

```corvid
prompt explain(topic: String) -> Stream<String>:
    cacheable: true
    """Explain {topic}"""
```

A prompt that returns `Stream<String>` used to skip `cacheable`, a `with judged` guard, `calibrated` and `cites strictly`: the answer streamed and the clause did nothing. Now a streamed prompt that declares one of them is answered whole, the clause is applied, and the loop reads the answer as one item. This is how a streamed prompt with a `route` already behaved.

What you will notice: such a prompt no longer arrives piece by piece. If you want pieces as the model writes them, leave these clauses off the streamed prompt.

`corvid build` runs `cacheable`, a `judged` guard and `calibrated` on a streamed prompt. It still refuses `cites strictly` on one, by name.
