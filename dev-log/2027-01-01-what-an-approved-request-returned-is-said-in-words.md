# What an approved request returned is said in words

An AI tester of the fourth round read `{"ok":"...","tag":"ok"}` on the reviewer's page and on the requester's (readiness 1237). Two supervisors had approved two requests for one item, and the second did nothing; its page said "Approved" and showed the error inside JSON.

A form's own answer has said a returned error in words since #1637. The approval pages ask the same function now: `GaveBack::of` reads a `Result` by its case, and its words come from `in_words`, which both use.

**Decided.** The status stays `approved`: that is what the reviewer did, and programs read it. The page says what came of it.

**Tested.** On Linux: both pages with a value, a record, nothing and two kinds of error; a record of the program's own with a field named `tag`; the pages as both servers show them. **Not tested:** a browser, and the full suite, which CI runs.
