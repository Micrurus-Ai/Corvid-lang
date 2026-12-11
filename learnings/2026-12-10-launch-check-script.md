# 2026-12-10: one command says whether the release is ready to show

For contributors. From the repository:

```sh
python scripts/launch_check.py
```

prints each launch gate with `ok` or `FAIL` and the reason, and exits non-zero unless all pass. Today three pass and four fail; the failures are named, with what is missing.

If you add a page with `corvid` examples to the README, the book, the guides, the recipes or the reference, add it to the list in `crates/corvid-driver/tests/book_snippets_compile.rs`, or this check fails and names the page.
