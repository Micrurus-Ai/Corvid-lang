### The book's servers are compiled

**Why.** Market readiness item 137. The browser chapter's form example did not serve as printed (it had no `traces:` line) until a test took it from the chapter. Five more blocks in that chapter showed a `server` the same way: tagged `corvid-fragment`, which the book's test skips, and missing the `traces:` line a server needs. One also used `ui` without importing it.

**What this change does.**
- The five blocks are whole programs: each has its `traces: none` line, the one that lacked its import has it, and each is tagged `corvid interp`, so the book's test compiles it as a saved file.
- A new guard in `book_snippets_compile.rs`: on every guarded page, a block that declares a `server` may not be a `corvid-fragment`. The one exception is a file of a larger project, which shows it by importing a file beside it (the search example, held by its own test).

**Decision.** Whole programs, not "visibly a part". A reader copies a block with a `server` in it and serves it; it should serve.

**Using all three tiers.** Nothing to design: these are the chapter's pages-and-routes examples, and they now pass through the same compiler a reader's copy does.

**Tested.** The book test, six tests: the five blocks compile, and the new guard passes across every guarded page. Before the change the guard names the five blocks. Not run: serving each example in a browser; they are compiled, not served.
