# A saved answer costs nothing

Readiness item 1117, which was read in the code and not run. It is real, and wider than it said.

## What was wrong

An answer from the prompt cache came back with a count of no tokens. A provider that reports no tokens is charged a bound, from the size of the call, and the interpreter could not tell the two apart. So it charged the saved answer, and a built program did not. On a model with no price, both charged the cost the prompt's effect declares. And a replay, whose answers all come without a count, charged a bound for a call the recorded run had not paid for.

## Decisions

- **The answer says it came from the cache** (`LlmResponse::from_cache`), and everything that charges an answer asks. A special count of tokens was the other way, and is what was misread.
- **The declared cost is not charged either.** It says what asking costs, and nobody was asked. It never stopped a run: the compiler counts a declared cost for every call, so a budget it accepts holds them all. It was in the spending a run reports.
- **A replay reads the hit from the trace,** where it is recorded between the call and its result. Older traces have it too.
- **A durable job's record keeps the mark,** so a job that runs again charges the same.
- **The compile-time bound is unchanged.** It is a worst case, and any call may be the first.

## Tested

On Linux (WSL), on both engines: a prompt asked the same question three times under a budget that holds one charge stops when it is not `cacheable`, and runs, and replays, when it is. A declared cost is spent once for a question asked twice, read from what each arm of a `parallel:` block reports. The libraries of the runtime (1,340) and the interpreter (353), and the tests of a call that moves to another model, of function-calling prompts and of the cache on both engines.

On the build of 30 December, `corvid run` stops the test's program at its second question ("used $0.0640 over budget $0.0600"), and a replay of the run recorded here stops there too.

## Not tested

The built program on the code before: only its replay was at fault. A durable job that runs again after a saved answer. A real provider. Windows and macOS before the pull request's own run.
