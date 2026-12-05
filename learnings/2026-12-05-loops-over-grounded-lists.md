# 2026-12-05: looping over a grounded list

A `for` over a grounded list now runs, and each item carries the list's sources:

```corvid
tags = find_tags(topic)            # Grounded<List<String>>
total = tags.length()
for tag in tags:                   # tag: Grounded<String>
    total = total + tag.length()
return total                       # Grounded<Int>, with the list's sources
```

Before, this passed the compiler and then stopped with a type error when it ran. It works with `corvid run` and in a binary built with `corvid build`.

- An item that is already grounded keeps its own sources.
- A `for` over a `Grounded<String>` grounds each character the same way.
- Not yet: `tags[0]` on a grounded list is refused by the compiler. Loop over the list instead.
