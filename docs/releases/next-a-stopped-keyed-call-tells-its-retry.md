# A keyed call that stopped part way tells its retry so

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Changed: what a retry of a stopped call is answered

**A retry of a call that stopped before it answered is told so, and the action does not run again under its key.** Before, a call sent with an `Idempotency-Key` whose server stopped or crashed mid-call, or whose caller left, held its key as still running for ten minutes. A retry was told `409 retry_in_progress` for those ten minutes. After them the key was free, and a retry ran the action again, though the first call may already have done part of its work, such as a payment.

Now a retry gets the following at once when the caller left, and once the first call has been silent for three minutes when the server stopped or crashed:

```
409 {"error": "call_stopped_part_way",
     "detail": "the first call with this key stopped before it answered, and may have done part of its work; look at what it did before you send it again with a new key",
     "run": "<the first call's run>"}
```

This answer is kept for the server's declared `retries answered for:` time, like any other answer. If the first call answers after all, its answer replaces this one.

**What to do:** an app that retries with the same key should handle `call_stopped_part_way`. It should show the person that the first attempt may have done part of its work, check what that run did, and use a new key only to run the action again.
