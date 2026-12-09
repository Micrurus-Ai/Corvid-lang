# 2026-12-09: streaming agents compile natively

A streaming agent, one that `yield`s, now builds and runs as native code:

```corvid
agent headlines(topics: List<String>) -> Stream<String>:
    for topic in topics:
        yield title(topic)

agent main() -> String:
    out = ""
    for headline in headlines(["tides", "moons"]):
        out = out + headline + ";"
    return out
```

The body runs only as its reader asks for items: `title` is called for the first topic when the loop wants its first headline. A loop that leaves early stops the body where it is, and what the body held is released. A failure inside the body reaches the reader, where a `try` catches it. Readers on `parallel:` arms each pull their own stream at once.

Not yet: a streaming agent with a `@budget` of its own, and a route serving a stream, run on the interpreter.
