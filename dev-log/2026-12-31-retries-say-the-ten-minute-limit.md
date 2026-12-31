# The reference says what a retry gets when the first call never answered

At Desktop's request, from readiness 796. "Retrying a call safely" in `docs/reference/action-runs.md` said only that a retry while the first call still runs gets `409 retry_in_progress`. Only a proposal said the key is held for ten minutes.

It now says:
- what a retry gets after a call stopped without an answer: `409` for ten minutes from when the call arrived, then the action runs again, with nothing saying the first call may have done part of its work;
- that a call the server stopped at its time limit keeps its `504`;
- two limits, each with what is planned:
  - a stopped call can run twice;
  - a long call can run twice, because the ten minutes count from arrival, not from the call's last step, and `corvid serve` clears answers past the declared time even for a call that still runs.

Read from `corvid_runtime::answered_calls` (`UNFINISHED_AFTER_MS`, `arrive`, `sweep`), not reproduced. The long-call case is the next fix: a call that is still running keeps its key.

## Tested

The launch check passes. Documentation only.

## Not tested

A ten-minute wait was not run on either server; the behaviour is read from the store's code.
