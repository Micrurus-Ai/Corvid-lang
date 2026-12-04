# 2026-12-04: read the fields of a grounded record

A field of a grounded record is now grounded by the record's sources. `result.item.text` on a search result is a `Grounded<String>`, so a prompt can cite the text strictly and the answer carries the row it came from:

```corvid
texts: List<Grounded<String>> = []
for result in closest(question):
    texts.append(result.item.text)
```

In ordinary code a grounded field reads as a plain value, so `log(doc.title)` works. In an agent marked `@grounded_pure`, keep it grounded or drop the sources explicitly with `.unwrap_discarding_sources()`. Before, reading a field of a grounded value was a compile error.
