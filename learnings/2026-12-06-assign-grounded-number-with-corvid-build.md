# 2026-12-06: assigning a grounded number into a field or an item with `corvid build`

```corvid
tally.seen = count_b("x")      # seen: Grounded<Int>
counts[0] = count_b("x")       # counts: List<Grounded<Int>>
```

Both now build with `corvid build`. The slot holds the new number with its sources, as with `corvid run`.

Not yet with `corvid build`: `tally.seen += n` where `n` is grounded, and `counts[i] = n` where the index `i` is grounded.
