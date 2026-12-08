# 2026-12-06: `parallel for` with `corvid build`

```corvid
agent score_all(leads: List<Lead>) -> List<Score>:
    return parallel for lead in leads, at most 8:
        score(lead)
```

A fan-out now compiles into a native binary. `corvid build` takes it, and `corvid run` picks the binary for it instead of the interpreter.

It behaves as it does on the interpreter:

- The body runs once per item, at most the written limit at a time, and the runs wait at once: three calls of half a second each under `at most 3` take about half a second.
- The value is a `List` of the results in the items' order, whatever order the runs finish in.
- The first failed item fails the fan-out, and a `try` around the agent catches it.
- A limit outside 1 to 256 stops the program before any item runs, with the same message on both tiers.
- Under `@budget`, the items times one item's worst case must fit what is left before any item starts.
- A recorded run replays: each item is served its own recorded answers.

The body can read any local of the agent around it, as before. WebAssembly builds still refuse a fan-out by name.
