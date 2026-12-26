# A stream's groups follow `==`

`stream.split_by("field")` puts two elements in the same group when their fields are equal under `==`, the same rule a map uses for its keys.

```corvid
type Reading:
    level: Float
    label: String

agent readings() -> Stream<Reading>:
    yield Reading(0.0, "first")
    yield Reading(2.5, "second")
    yield Reading(0.0 * -1.0, "third")

agent by_level() -> Stream<Reading>:
    groups = readings().split_by("level")
    return merge(groups).ordered_by("fifo")
```

`by_level` gives `first`, `third`, then `second`: the readings at `0.0` and `-0.0` share one group, because `0.0 == -0.0`. So do the `Decimal`s `1.0` and `1.00`. Before this, each pair made two groups, because the interpreter compared a text of the field and not the field itself. Groups still come in the order their first element arrived.

`split_by` runs on the interpreter. A built program refuses it by name; the native side is still to come.
