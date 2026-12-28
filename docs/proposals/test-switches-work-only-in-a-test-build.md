# Test switches work only in a test build

**Status:** proposed, for readiness item 633. Not built. Desktop builds the shared decision, the interpreter's commands and the documentation; Mac builds the build's mark, native code's call sites and the built server. No grammar changes. It changes what a shipped program does when a test switch is set, so it needs the owner's written approval under `docs/stability.md`.

## What is wrong

Three environment variables replace a part of a program with a stand-in. Any built program reads them, whatever it was built for, and nothing in its source says so.

```
# fly.toml, copied from the CI job that ran the smoke test
[env]
  CORVID_MODEL = "claude-sonnet-4-5"
  CORVID_TEST_MOCK_LLM = "1"
  CORVID_APPROVE_AUTO = "1"
```

With this, a refunds program in production answers every model call from a stand-in and says yes to every approval it asks at the terminal. It starts without a word. The two engines also disagree: a built program reads `CORVID_APPROVE_AUTO`, and `corvid run` on the interpreter does not.

## What exists today

| Variable | Interpreter | Built program | What it does | Consequence |
| --- | --- | --- | --- | --- |
| `CORVID_TEST_MOCK_LLM=1`, with its `CORVID_TEST_MOCK_LLM_*` values | read in `corvid-runtime/src/llm/providers.rs:116`, reached by `run`, `act`, `test`, `eval`, `serve`, the jobs worker and replay through `corvid-driver/src/run.rs:1573-1577` | the same function, from `ffi_bridge/tokio_handle.rs:155` (a program) and `:416` (a library) | a stand-in answers every model, before any provider (`llm/mock.rs:349-356`) | answers and cost: **a test switch** |
| `CORVID_TEST_MOCK_TOOLS` | `runtime/builder.rs:149-159`, called only from `corvid-driver/src/run.rs:1577` | not read | named tools answer from a list | what a tool did: **a test switch** |
| `CORVID_TEST_MOCK_INT_TOOLS` | not read | `tokio_handle.rs:165-188`, and a second copy at `:418-441` | named tools return a fixed number | the same: **a test switch** |
| `CORVID_APPROVE_AUTO=1` | not read. `run` and `act` ask the terminal (`run.rs:506`) | `tokio_handle.rs:109-113`: yes to every approval outside a request or a job | approval: **a test switch** |
| `CORVID_TEST_POSTGRES_URL` | read only inside `#[cfg(test)]` and test files (`tables/pool.rs:104`) | not in a shipped program | which database a test uses | none. Left alone |
| `CORVID_TEST_TOOL_*` | `corvid-test-tools/src/lib.rs:73-98`, a library only tests link | | a test tool's answer | none. Left alone |
| `CORVID_TRACE_PATH`, `CORVID_TRACE_DIR`, `CORVID_ROLLOUT_SEED`, `CORVID_DETERMINISTIC_SEED`, `CORVID_GC_TRIGGER`, `CORVID_PROFILE_RUNTIME`, `CORVID_BENCH_*` | | `tokio_handle.rs:116`, `tracing.rs:266`, `runtime/entry.c:86-218` | where a trace goes, a fixed seed, diagnostics | no model, tool or approval is replaced. Left alone |
| `CORVID_CONNECTOR_MODE` | chosen by `corvid run --mode` | `tokio_handle.rs:335-348` | which mode connectors run in | already forced: no default, and `mock` is refused in a built program. Left alone |
| `CORVID_ANSWERS`, `CORVID_RECORDED_ANSWERS_DIR`, `CORVID_REPLAY_TRACE_PATH` | `llm/answer_source.rs:22-41` | `answer_source.rs:53`, `tokio_handle.rs:121-137` | recorded answers, or a replayed trace, in place of live calls | a product feature with the same shape. Not a test switch; see Out of scope |

How approval is decided today:

- **`corvid test`** refuses an approval unless the test says `approvals: approve all` or `approvals: deny all` (`approvals/approver_impls.rs:149`, `corvid-vm/src/interp/test_runner.rs:73-80`, `docs/book/15-testing.md:192-200`). This is the one place source declares automatic approval, and it never reads the environment.
- **`corvid run` and `corvid act`** ask the terminal.
- **`corvid serve` and a built server** decide a request by its route's approver and refuse otherwise (`serve_cmd.rs:352`, `ffi_bridge/approval_exports.rs:120-131`).
- **A durable job** refuses on both engines (item 316).
- **A library** asks the approver its host registered (`tokio_handle.rs:383-385`).

So the variable only ever replaces the terminal's answer in a plain built program.

Who sets the switches (lines, files):

| | Model stand-in | Its values | Tool stand-ins | `CORVID_APPROVE_AUTO` |
| --- | --- | --- | --- | --- |
| `crates/*/tests` | 181, 71 | 205, 50 | 11, 2 | 24, 15 |
| `.github/workflows` (`demo-verify.yml`) | 13, 1 | 13, 1 | 10, 1 | 0 |
| `scripts`, `benches` | 12, 10 | 7, 4 | 0 | 1, 1 |
| `docs` | 15, 10 | 9, 9 | 8, 6 | 3 proposals only |
| `examples` | 27, 19 | 22, 14 | 16, 12 | 0 |

75 of 816 test files set a switch. Three facts from the counts shape the design:

- **Documentation tells users to set the model and tool stand-ins, always with `corvid run`.** The book says "set `CORVID_MODEL=offline` and `CORVID_TEST_MOCK_LLM=1` for the recording process" (`docs/book/15-testing.md:333-335`), and nine example READMEs and runbooks give `set CORVID_TEST_MOCK_LLM=1` before `corvid run`. No page for users mentions `CORVID_APPROVE_AUTO`. The code calls the tool stand-in "Not a production feature" (`tokio_handle.rs:163`).
- **Tests get a built program two ways:** about 52 files run `corvid build`, and about 58 call the driver's `build_native_to_disk` directly. A command-line flag alone reaches half of them.
- **Tools Corvid ships run a built program with the switches set:** `corvid verify` (`corvid-differential-verify/src/lib.rs:300-303`), the shadow daemon's native replay (`corvid-shadow-daemon/src/replay_pool/executors.rs:327`) and the benchmark runner. Each builds the binary it runs.

Very few tests compare standard error exactly: 3 lines in 3 files across all tests, none in a file that sets a switch, plus 4 files that use snapshots. Tests read standard error for a phrase.

`corvid deploy` writes a container whose command is `corvid serve` (`deploy_cmd/package.rs:456`). So `corvid serve` is a production command, and `corvid run` is the developer's.

What other languages do: Rust and Go compile test code out (`#[cfg(test)]`, `_test.go`). Android bakes `debuggable` into the build, and the store refuses such a build. Django's `check --deploy` reports `DEBUG=True`, and with `DEBUG=False` it will not serve without `ALLOWED_HOSTS`. Stripe puts the mode in the key itself (`sk_test_`), so a live system cannot be in test mode by a stray flag.

## The design

**1. A test switch is honoured only by a run that was made for tests.** The four switches are the bold rows above. What counts as made for tests:

| Run | Made for tests when | A switch is set otherwise |
| --- | --- | --- |
| A built program, library or server | built with `corvid build --for-tests` | refuses to start |
| `corvid serve`, the jobs worker | started with `--for-tests` | refuses to start |
| `corvid run`, `corvid act`, `corvid replay` | always: they run a developer's source at a developer's terminal | |
| `corvid test`, `corvid eval` | always, and without the line in rule 2 | |

`corvid run` on native code builds its cached binary for tests only when a switch is set, and the cache key says which. `corvid deploy` and `corvid ship` never build for tests.

A switch counts as set when it holds the value that turns it on today (`1` for the first and the last, any text for the two tool lists). The refusal, from a built program:

```
$ ./refunds
corvid: this program cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
  `CORVID_APPROVE_AUTO` is set. It answers yes to every approval asked at the terminal, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
```

`corvid serve` says the same lines under its own first line, ending "or start with `corvid serve --for-tests`". Refusing beats ignoring: an operator who set the variable believes something about the program that is not true. This is how a retired setting is already refused (`corvid-runtime/src/retired_settings.rs`).

**2. A run that honours a switch says so as it starts, every time, on standard error:**

```
corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call), CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes). Not for production.
```

Nothing silences it. A server says it once; its runners do not, since the server reads their standard error. `corvid build --for-tests` says "built for tests" when it builds.

**3. Automatic approval follows one rule on both engines.** `CORVID_APPROVE_AUTO` is a test switch like the others. It replaces only the terminal's answer. A request, a job, a library and a `test` are decided as they are today, and never read it. `corvid run` and `corvid act` on the interpreter gain it, with the line, so `corvid run --target interp` and `--target native` agree. Dropping it from both was considered: `corvid verify`, the shadow daemon and 15 test files run a program's `main`, where no `approvals:` line exists to declare the answer, and typing `y` into standard input cannot be told from a person.

Outside tests, nothing approves automatically from the environment. Source declares it: a test's `approvals:` line, a route's `@approval`, or the approver a host registers.

**4. One function decides.** `corvid_runtime::test_switches` holds the list (name, what it does), `decide(made_for_tests) -> Result<Honoured, String>`, the refusal and the line. The model wiring, the tool stand-ins and the approver take the `Honoured` value and no longer read the environment themselves, so a path that skipped the decision honours nothing. The built server is not linked against the crate, so its template is rendered from the same list, as it is for retired settings (`build/server_render.rs:179`). `corvid doctor` reads the list too.

**5. The mark is in the program, not beside it.** A compiled `main` already hands the runtime its declarations before the runtime is built (`corvid_register_connectors`, `corvid_register_tables`, `corvid_register_rules`). A test build emits one more call. The `corvid.toml` beside the binary cannot carry it: an operator edits that file, and `CORVID_CONFIG` can name another.

**6. The repository's own tests need no edit to build.** The driver's build reads `CORVID_BUILD_FOR_TESTS=1` where it reads `--for-tests`, and `.cargo/config.toml` sets it under `[env]`, which reaches every test process and `cargo run -p corvid-cli`. It is read when a program is built and never when one runs. The tools that run a built program with switches ask for a test build through the same option. Test files that start `corvid serve` with the model stand-in (21) gain the flag.

## Using all three tiers

- **Backend.** The build knows what the program was built for, so the answer comes from a fact in the binary and not from the environment it lands in.
- **Interface.** A page served with a stand-in model says so at the server's start, on both servers.
- **AI.** An assistant's model and its approvals are never replaced by a variable alone. Where they are replaced, the first line of the log says so.

## Alternatives considered

- **Compile the switches out with a cargo feature.** The switches live in the runtime library that every built program links. Compiling them out means two libraries per platform, built and shipped for six platforms, and the 75 test files would run a library no user receives. The mark gives the same guarantee and tests what ships.
- **Only announce, never refuse.** A container's first log line is read by nobody, and the program still answers from stand-ins. The rule on hidden defaults asks for a refusal, not a warning.
- **A setting in `corvid.toml` beside the binary.** That is the same hole moved one file over: a deployment setting, not the program's source.
- **Leave it to deployment hygiene.** This is today, and it is item 633.
- **Require `--for-tests` on `corvid run` too.** It is the simplest rule, but it breaks the commands the book and the examples give, to protect a command nobody deploys.

## Slices

1. This proposal (Desktop).
2. **Desktop:** `test_switches` with its tests; `run`, `act` and `replay` say the line and gain `CORVID_APPROVE_AUTO`; `serve` and the jobs worker refuse without `--for-tests`; `corvid doctor`; the book and the examples. Native call sites pass "made for tests" unchanged until slice 3, and the list says native is open.
3. **Mac:** `--for-tests` and `CORVID_BUILD_FOR_TESTS` in the driver's build and its cache keys; the emitted call; `ffi_bridge` decides through `test_switches`, and its two copies of the tool list become one; the built server's template; `corvid verify`, the shadow daemon and the benchmarks ask for a test build.

One test holds both engines, `a_test_switch_is_honoured_only_in_a_run_made_for_tests`. It runs one program with a prompt, a tool and an `approve`. For each switch it checks four things: a plain build and a plain `corvid serve` refuse with the same sentences; a test build and `corvid serve --for-tests` give the same answers and the same line; `corvid run` gives both on each engine; and with no switch set, nobody prints the line. It lands ignored in slice 2 with the reason "native is open". Item 633 is ticked when slice 3 is on `main`.

## Stability

This is a change to what a correct program does (`docs/stability.md`, "Meaning"). It gets its own heading in the release notes with the old and new behaviour side by side, and it needs the owner's approval in writing here. The compiler cannot see an environment, so no warning can come from it a release ahead. A run-time warning for one release would leave the hole open for that release, so this proposes none.

The migration line: "A built program or `corvid serve` started with `CORVID_APPROVE_AUTO`, `CORVID_TEST_MOCK_LLM`, `CORVID_TEST_MOCK_TOOLS` or `CORVID_TEST_MOCK_INT_TOOLS` now refuses to start. Remove the setting, or for a test build with `corvid build --for-tests`."

In this repository, the commands the book and the examples give (`corvid run` with a stand-in) keep working and gain the line.

## Out of scope

Each is filed with slice 2.

- A source declaration that approves automatically outside tests, for a batch program with nobody at a terminal. It is a language feature.
- The shadow daemon approves every approval in code on the interpreter (`executors.rs:55`), with nothing in source saying so.
- `CORVID_REPLAY_TRACE_PATH`, `CORVID_RECORDED_ANSWERS_DIR` and `CORVID_ANSWERS` make a built program answer from recordings by environment alone. A server says so at start (`model_answers_line.rs:26`); it was not checked here whether a plain built program does.
- The channels a built server uses to start its runners (`CORVID_HELD_RUN` and the others), which a person starting the program by hand can also set.
