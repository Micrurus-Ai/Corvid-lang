# 2026-12-06: `with repair` on a typed stream with `corvid build`

```corvid
prompt reviews(topic: String) -> Stream<Review>:
    with repair 1
    """Review {topic}"""
```

This now builds with `corvid build`. As with `corvid run`, the prompt is answered whole: if an item does not fit `Review`, the model is asked again before the loop sees any item, and the loop then reads the repaired items one at a time.
