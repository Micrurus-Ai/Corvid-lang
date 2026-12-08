# 2026-12-06: a grounded index with `corvid build`

```corvid
agent main() -> Grounded<String>:
    rank = find_rank("birds")     # Grounded<Int>
    tags = find_tags("birds")     # Grounded<List<String>>
    return tags[rank]
```

This now builds with `corvid build`. The item carries the list's sources and then the index's, as with `corvid run`. An item a grounded index chose out of a plain list (`["a", "b"][rank]`) is grounded by the index alone.

Not yet with `corvid build`: an index into a grounded map (`counts["owl"]` where `counts` is grounded), and a grounded key into a map.
