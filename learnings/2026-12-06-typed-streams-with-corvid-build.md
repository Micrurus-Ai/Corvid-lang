# 2026-12-06: `Stream<Review>` with `corvid build`

A prompt that streams typed items now builds with `corvid build`:

```corvid
type Review:
    title: String
    stars: Int

prompt reviews(topic: String) -> Stream<Review>:
    """Review {topic}"""

agent main() -> Int:
    total = 0
    for review in reviews("films"):
        total = total + review.stars
    return total
```

Each item reaches the loop when the model finishes writing it. An item that is not a `Review` fails the stream after the items before it, and a `try` catches it as an unusable reply.

Changed for `corvid run` too:

- `with min_confidence` now applies to a stream of typed items. It was ignored there.
- The failure for a malformed item names that item's own place ("item 2 of the answer").

Not yet with `corvid build`, each refused by name: a typed stream `with repair` or with a grounded argument, and `Stream<Partial<T>>`.
