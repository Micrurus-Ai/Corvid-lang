# 2026-12-05: indexing a grounded or an untrusted list

`list[i]` and `map[key]` now work on a grounded or an untrusted list or map, and what they read keeps the sources or stays untrusted:

```corvid
tags = find_tags(topic)            # Grounded<List<String>>
first = tags[0]                    # Grounded<String>, with the list's sources

pages = fetch_pages(url)           # untrusted
title = trusted(pages[0].trim())   # pages[0] is untrusted until vouched for
```

Before, both were refused by the compiler and the only way to an item was a loop.

- A map read is the wrapped `Option`: `counts["owl"]` on a `Grounded<Map<String, Int>>` is a `Grounded<Option<Int>>`.
- Not yet: an index into a grounded map in a binary built with `corvid build` (it runs with `corvid run`), and a grounded or untrusted value used as the index itself.
