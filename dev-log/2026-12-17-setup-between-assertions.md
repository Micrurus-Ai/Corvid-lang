# Setup between assertions

Proposed one ordered sequence so a check can observe the board before and after a write. Retain the current mean and zero on setup failure. Keep earlier results when later setup fails.

The local CLI reported E0060 for both interleaved test and eval. Both checked successfully after moving setup first. Reviewed the interpreter and baseline code. No grammar change, native execution or full suite. Allow one working day for grammar review.
