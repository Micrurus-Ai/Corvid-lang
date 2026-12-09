# 2026-12-09: a streaming agent's budget holds its model calls

A streaming agent's `@budget` now counts the model calls its body makes:

```corvid
@budget($0.05)
agent headlines() -> Stream<String>:
    for topic in ["tides", "moons", "rain"]:
        yield title(topic)
```

If the `title` calls would pass $0.05, the body stops at the call that would pass it, and the reader's loop fails with the budget it passed. Before, a streaming agent's `@budget` counted only what its yielded items carried, so its model calls could spend past it.

On the interpreter this holds now. A compiled program still refuses a streaming agent with its own `@budget` by name; native support is next.
