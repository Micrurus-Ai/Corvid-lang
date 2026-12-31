# A test holds every call it makes to its caller

In a test with a `caller:` line, a call inside `parallel:` or `parallel for` is decided for that person, as every other call the test makes. `assert refused outer(inner())` is about `outer`: when `inner` is refused, it fails and says so. Call `inner` in a test of its own. See [testing](../docs/book/15-testing.md).
