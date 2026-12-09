# 2026-12-09: a compiled program can return a stream from an agent

An agent can open a streamed prompt and hand it to its caller, and the program still builds natively:

```corvid
prompt explain(topic: String) -> Stream<String>:
    """Explain {topic}"""

agent opened(topic: String) -> Stream<String>:
    return explain(topic)

agent main() -> String:
    answer = ""
    for piece in opened("tides"):
        answer = answer + piece
    return answer
```

The caller reads the pieces as they arrive, through as many agents as pass the stream on, and can leave early. A stream returned and never read is cancelled when it is dropped. Streams of typed items work the same way.

Not yet: a streaming agent that `yield`s, a route that serves a stream, and `main` itself returning a stream still run on the interpreter.
