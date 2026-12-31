# A built server forgets an answer once its time has passed

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built server no longer keeps answers for retries past their declared time.** With `retries answered for:`, a built server kept every answer in its data directory for good. The next call with an `Idempotency-Key` now removes those older than the declared time.
