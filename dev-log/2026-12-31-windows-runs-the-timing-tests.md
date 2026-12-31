# CI runs two tests it never ran

## What changed

CI's Windows job (`windows-runtime-record`) runs the three parity tests that measure a built program waiting for calls at once:
- `fan_out::compiled_runs_wait_at_once_up_to_the_limit`;
- `outages::a_call_past_the_timeout_takes_the_fallback_and_one_in_time_answers`;
- `parallel::compiled_arms_wait_at_once`.

They failed on a Windows machine because they counted the program's start-up as waiting. #1715 made them measure from the first call. CI ran no parity tests on Windows, so nothing held the fix there. This closes readiness item 794.

The TypeScript client's own tests of live subscriptions (`sdk/typescript/client/test/live.mjs`) also run now, with the client generated for a table with a composite key, checked against them. The session that builds interop found that no job ran them. Their build command in `docs/proposals/real-time.md` had stopped working: TypeScript 7, which CI installs, needs the source folder named (`--rootDir`). The proposal's command is corrected, and the step runs it in the job that already packs the client and has Node and TypeScript.

## Decisions

- **Only the three, not the parity suite.** The whole suite took 509 seconds on its first Windows run. The three tests are the ones whose result depends on the platform's timing. The rest are held on Linux and macOS, and native code generation is the same on Windows.
- **In the existing Windows job,** beside its other focused checks, so no new runner starts.

## Tested

- With TypeScript 7.1.2, as CI installs it, the client builds, the eight live tests pass, the client for `boards.cor` is generated, and `tsconfig.live.json` type-checks with it. Without `--rootDir`, the build failed with TS5011.
- On macOS, the step's command selects the three tests and passes them (3 passed, 516 filtered out, 217 seconds).
- On Windows, the session that builds interop ran the parity suite three times after #1715, and all three passed.

## Not tested

- The step on CI's Windows runner, until this pull request's full run.
