### A failing example names the error it shows

**Why.** A block tagged `corvid-error` passed the docs example test when it failed to compile for any reason. A typo, or a function the example never declared, passed as the refusal the page describes.

**What changed.** The fence names the error code: `corvid-error E0101`. The test compiles the block and requires that code among its errors. A block that names no code, fails with other codes only, or compiles, fails the test, and the message lists what the block does fail with.

**What it found.** Two of the seven failing examples did not show their error:
- The approval chapter's prompt-injection example failed only with three "undefined name" errors. The compiler never reached the rule the page is about.
- The invention catalog's copy of it failed with two undefined names and "called without a prior approve", again not the injection rule.

Both are now whole programs that fail with exactly `E0115`, untrusted content cannot parameterize an approval-requiring call. Each approves the call first, which shows that an approval does not make an untrusted argument acceptable.

**Decisions.**
- *The code after the tag,* as `corvid in NAME` already puts a name there; no comment line inside the block for the reader to see.
- *One code, required among the errors, not the only error.* The grounded chapter's example reports a type mismatch and an ungrounded return together, and both are the point. Holding a block to its full set of codes would make every new compiler check break pages.
- *A bare `corvid-error` is refused,* not allowed as "fails for any reason": that is the weakness.
- *The code, not the message,* because a code never changes when a message is reworded.

**Tested.** `a_failing_example_is_held_to_the_error_it_names`: an example passes with its code, the same example with a typo fails, one that names no code fails, one that compiles fails. The whole test failed on all seven blocks before they were tagged and passes after.

**Not tested.** Nothing checks that the prose around a block describes the same error as its code; a reader of the page does.
