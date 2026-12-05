# 2026-12-05: untrusted text in a native binary no longer crashes when used twice

A program built with `corvid build` that read text from an untrusted source, gave it a second name and used both could stop with `corvid_release on already-freed allocation`:

```corvid
page = fetch(url)          # Tainted<String>
copy = page
if trusted(copy) == expected:
    if trusted(page) == expected:
        ...
```

This is fixed. The same program on `corvid run` was never affected.

Two limits on tainted values remain, both on the roadmap: a built-in method on one (`page.to_upper()`) is refused by the compiler, and `corvid build` refuses joining tainted text with `+`.
