# A built program groups a stream quickly, and `corvid build` takes it

```corvid
for group in readings().split_by("sensor"):
    ...
for reading in merge(readings().split_by("sensor")).ordered_by("fair_round_robin"):
    ...
```

- `corvid build` now builds a program that uses `split_by`, `merge` or `ordered_by`. Before, it refused them, although the built program could run them.
- A built program finds each item's group in one lookup, however many groups there are. One program putting 40,000 items into 40,000 groups took about 54 seconds and now takes about a tenth of a second (three runs each, by hand).
- Groups are still told apart by `==`: `0.0` and `-0.0` are one group, `2.50` and `2.5` are one group, and each `NaN` is a group of its own.
