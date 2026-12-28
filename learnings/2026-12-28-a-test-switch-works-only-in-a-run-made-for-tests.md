# A test switch works only in a run made for tests

`CORVID_TEST_MOCK_LLM=1`, `CORVID_TEST_MOCK_TOOLS`, `CORVID_TEST_MOCK_INT_TOOLS` and `CORVID_APPROVE_AUTO=1` replace the model, a tool or an approval with a stand-in. They are test switches, and a run that is not a test now refuses them:

- `corvid serve`, `corvid jobs run` and `corvid schedule run` refuse to start with one set, name it and exit 1. Start them with `--for-tests` in a test.
- `corvid run` and `corvid act` honour a model or tool stand-in and say so on standard error as they start. They honour `CORVID_APPROVE_AUTO` only with `--for-tests`, and refuse to start with it set otherwise.
- `corvid test` and `corvid eval` are unchanged: the stand-ins work, nothing is printed, and approvals come from the test's `approvals:` line.

```text
$ CORVID_TEST_MOCK_LLM=1 corvid serve
error: this server cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a server started for tests reads it. Remove the setting, or start with `corvid serve --for-tests`.
```

Runs on the interpreter and `corvid serve`; a built program is open. A program, server or library made with `corvid build` still reads all four switches and says nothing. `corvid build --for-tests` is accepted today and changes nothing yet.

The reference is the book's [testing chapter](../docs/book/15-testing.md#test-switches) and the [CLI reference](../docs/reference/cli.md#test-switches).
