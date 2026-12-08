# 2026-12-06: `Stream<Review>` with a `route` with `corvid build`

```corvid
prompt reviews(topic: String) -> Stream<Review>:
    route:
        _ -> fast
    """Review {topic}"""
```

A stream of typed items that names its model now builds with `corvid build`. As with `corvid run`, the prompt is answered whole and the loop then reads its items one at a time. The same holds for a typed stream with a `rollout`, `progressive` stages, `cacheable`, a `judged` guard or `calibrated`.

Not yet with `corvid build`, refused by name: `escalate_to` on a stream of typed items, and an `ensemble` or `adversarial` streamed prompt.
