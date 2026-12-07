# 2026-12-06: reading a grounded map with `corvid build`

```corvid
prompt find_counts(topic: String) -> Grounded<Map<String, Int>> uses retrieval:
    """Counts for {topic}"""

agent owls(topic: String) -> Grounded<Option<Int>>:
    counts = find_counts(topic)
    return counts["owl"]
```

This now builds with `corvid build`. The read answers a `Grounded<Option<Int>>` that carries the map's sources whether `"owl"` is in the map or not, as on `corvid run`. If the key is itself grounded (`counts[key]`), its sources follow the map's.

A prompt can also answer a grounded `Option` directly in a built binary:

```corvid
prompt find_size(topic: String) -> Grounded<Option<Int>> uses retrieval:
    """Size of {topic}"""
```

An answer of nothing (`null`) is a grounded `None`: "no size, according to this source".

Still on the interpreter, refused by name by `corvid build`: a grounded map whose keys are not `String`, a tool that returns a grounded `Option`, and a grounded `Option` passed to a prompt or a tool.
