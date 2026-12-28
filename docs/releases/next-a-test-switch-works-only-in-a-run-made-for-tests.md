# A test switch works only in a run made for tests

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## Changed meaning: a server started with a test switch set refuses to start

This changes what a correct program does, so it has its own heading. The owner approved the change, and shipping it with no warning release first, on 2026-12-28 (`docs/proposals/test-switches-work-only-in-a-test-build.md`).

Four environment variables replace a part of a running program with a stand-in: `CORVID_TEST_MOCK_LLM=1` (a stand-in answers every model call), `CORVID_TEST_MOCK_TOOLS` and `CORVID_TEST_MOCK_INT_TOOLS` (the tools they name answer from a list, or return a fixed number) and `CORVID_APPROVE_AUTO=1` (every approval asked at the terminal is answered yes).

| | Before | Now |
| --- | --- | --- |
| `corvid serve`, `corvid jobs run`, `corvid schedule run`, started with a switch set | honoured the model and tool stand-ins and said nothing | refuses to start, names each switch that is set and exits 1. With `--for-tests` it honours them and says which on standard error, once |
| `corvid run`, `corvid act`, with a model or tool stand-in set | honoured it and said nothing | honours it and says so on standard error as it starts |
| `corvid run`, `corvid act`, with `CORVID_APPROVE_AUTO=1` | did not read it on the interpreter; a native `corvid run` answered every approval yes | refuses to start and names it, on both engines. With `--for-tests`, every approval asked at the terminal is answered yes, on both engines, and the line says so |
| `corvid replay`, with `CORVID_APPROVE_AUTO=1` | did not read it | refuses to start and names it |
| `corvid run` on the interpreter, with `CORVID_TEST_MOCK_INT_TOOLS` | did not read it | the tools it names return their number, as in native code |
| `corvid test`, `corvid eval` | honoured the stand-ins; never read `CORVID_APPROVE_AUTO` | the same, and they say no line |
| A program, server or library made with `corvid build` | reads all four and says nothing | the same. Not built yet: it will refuse to start with a switch set unless it was built with `corvid build --for-tests` |

The line a run that honours a switch says:

```text
corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call). Not for production.
```

The refusal:

```text
error: this server cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a server started for tests reads it. Remove the setting, or start with `corvid serve --for-tests`.
```

## What to change

A built program or `corvid serve` started with `CORVID_APPROVE_AUTO`, `CORVID_TEST_MOCK_LLM`, `CORVID_TEST_MOCK_TOOLS` or `CORVID_TEST_MOCK_INT_TOOLS` now refuses to start. Remove the setting, or build with `corvid build --for-tests` (start with `corvid serve --for-tests`) where the run is a test.

In this release that holds for `corvid serve` and the jobs worker. A built program still starts with a switch set; build the ones your tests start with `corvid build --for-tests` now, so they keep starting when a built program refuses too.

- A deployment that sets one of the four: remove it. A server that answered from a stand-in was not answering from your model.
- A test or a CI job that starts `corvid serve`, `corvid jobs run` or `corvid schedule run` with a stand-in: add `--for-tests` to that command.
- A script that runs `corvid run` with `CORVID_APPROVE_AUTO=1`: add `--for-tests`, before the program's own arguments.
- A script that reads `corvid run`'s standard error exactly: it now begins with the line above when a stand-in is set.
- `CORVID_TEST_MOCK_LLM=0`, or the variable left empty, sets nothing and needs no change.

## What is new

- `--for-tests` on `corvid serve`, `corvid run`, `corvid act`, `corvid jobs run`, `corvid schedule run` and `corvid build`.
- `corvid doctor` names a test switch that is set in its environment, never its value.
- `CORVID_TEST_MOCK_TOOLS` that is not a JSON object of tool names is said on standard error. Before, it replaced no tool without a word.

## What did not change

- `corvid test` and its `approvals:` line.
- A request's approval on a server goes to a reviewer, and a job's is refused, whatever the environment says.
- `CORVID_TEST_MOCK_LLM_RESPONSE`, `CORVID_TEST_MOCK_LLM_REPLIES` and the other values the stand-in reads. They are read only when `CORVID_TEST_MOCK_LLM=1` is honoured.
