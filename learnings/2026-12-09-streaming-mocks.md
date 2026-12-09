# 2026-12-09: mock a streaming prompt

A mock for a prompt that streams its answer now yields the items:

```corvid
prompt review(code: String) -> Stream<Finding>:
    "List the problems in {code}"

mock review(code: String) -> Stream<Finding>:
    yield Finding(3, "unused variable")
    yield Finding(7, "shadowed name")
```

`corvid test` hands the items to the reader one at a time, as a provider would, and a reader may stop early. Before this, `yield` in a mock was refused, so a streaming prompt could not be tested offline. A mock that yields must return a `Stream` of the yielded type.
