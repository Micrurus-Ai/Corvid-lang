# A built server keeps an answer past a busy store

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built server no longer loses an answer kept for retries when its store is busy.** If another process held the store for more than five seconds just after an action ran, a built server gave up keeping its answer, and a later retry could run the action again. It now waits as `corvid serve` does.
