# 2026-12-05: fields of untrusted records

A record from an untrusted source can now be taken apart by its fields, and each field stays untrusted:

```corvid
card = fetch_card(url)             # untrusted
if card.votes > 3:
    return trusted(card.title.trim())
```

Before, `card.title` was refused, so the whole record had to be vouched for with `trusted(...)` first.

A program built with `corvid build` can also read such fields and loop over an untrusted list now. A `for` over a grounded list was not supported by `corvid build` here, and did not run on the interpreter either (this note first said it did); both are fixed in [loops over grounded lists](2026-12-05-loops-over-grounded-lists.md).
