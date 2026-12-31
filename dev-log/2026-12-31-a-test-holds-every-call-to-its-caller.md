# A test holds every call it makes to its caller

## What it is

A test's `caller:` line says who is calling, and each action the test calls is decided for that person as a server decides a request. Two calls were not:

- **A call in a `parallel:` arm or a `parallel for`.** The arm ran without the caller, so an action the person may not call ran and the test passed. An arm now has the test's caller.
- **`assert refused outer(inner())`.** It passed when only `inner` was refused, though `outer` was never called. It now fails, and says that an argument's own call was refused first and which one.

Both were found by reading, in a review of #1086, and each is shown by a test.

## What it changes for a test that passes today

A test that called an action in a `parallel` arm as somebody who may not call it fails now, saying who lacks what. Programs and servers are not touched: `caller:` exists only in a test.

## Tested

The full run of #1694 passed: the workspace tests on Linux, with the new tests among them, and the checks on Windows and macOS.
