# A built program honours a test switch only when built for tests

`CORVID_TEST_MOCK_LLM=1`, `CORVID_TEST_MOCK_TOOLS`, `CORVID_TEST_MOCK_INT_TOOLS` and `CORVID_APPROVE_AUTO=1` now work in what `corvid build` makes only when it was built with `--for-tests`, as they work in `corvid serve` only with `--for-tests`.

- A program or server built without the flag, started with a switch set, refuses to start, names the switch and exits 1.
- A library built without it refuses each call while a switch is set, and answers again once the host removes it.
- A program or server built with the flag honours the switches and says which are on, once, as it starts.

```text
$ CORVID_TEST_MOCK_LLM=1 ./target/bin/main
corvid: this program cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
```

What a build is made for is in the code it makes. Nothing in the environment, or in a file beside the binary, can turn a plain build into a test build.

- `corvid run --target native` builds its own copy for tests when the run honours a switch, and keeps it apart from the plain copy in its cache.
- `corvid jobs run --for-tests` and `corvid schedule run --for-tests` build their job runner for tests too.

**If your tests start a built program, server or library with a test switch set,** add `--for-tests` to the `corvid build` line they use. A library a host loads with the model stand-in, as `examples/shared_library_catalog` does, is built the same way. Ship the build made without it.

The reference is the book's [testing chapter](../docs/book/15-testing.md#test-switches) and the [CLI reference](../docs/reference/cli.md#test-switches).
