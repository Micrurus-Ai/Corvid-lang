# Test switches work only in a test build

**Status:** approved by the owner on 2026-12-28, for readiness item 633. Built: slice 2 in #1519, slice 3 after it; readiness 633 is ticked. The parent's check that its handler carries the same mark waits for the built server's held start and is readiness 740. Desktop builds the shared decision, the interpreter's commands and the documentation; Mac builds the build's mark, native code's call sites and the built server. No grammar changes. It changes what a shipped program does when a test switch is set.

**Owner's approval of the change of meaning: given on 2026-12-28.** Asked, in the working session, for approval of this proposal's change (the two things under [Stability](#stability)), the owner answered: "approves it". The session that asked reads that as both: the change itself, and shipping it with no warning release. If the owner meant only the first, the second is reopened here. What the change alters in this repository is listed under [What this changes in this repository's own programs](#what-this-changes-in-this-repositorys-own-programs).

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
| `corvid serve`, the jobs worker | started with `--for-tests` | refuses to start. A worker that starts built job programs (`corvid-cli/src/native_jobs.rs`) refuses in the worker, before it starts one |
| `corvid run`, `corvid act`: the model and tool stand-ins | always: they run a developer's source at a developer's terminal | |
| `corvid run`, `corvid act`: `CORVID_APPROVE_AUTO` | started with `--for-tests` | refuses to start |
| `corvid replay`, and every other replay: `corvid jobs replay`, `corvid test --from-traces`, `corvid trace-diff`, the shadow daemon's interpreter replay | always for the stand-ins, with the line in rule 2; never for `CORVID_APPROVE_AUTO` | refuses to start |
| `corvid test`, `corvid eval` | always, and without the line in rule 2 | |

`corvid run` decides before it builds or starts anything, so both engines refuse alike. On native code it builds its cached binary for tests only when it honours a switch, and the cache key says so. `corvid deploy` and `corvid ship` never build for tests.

A switch counts as set when it holds the value that turns it on today (`1` for the first and the last, any text for the two tool lists). The refusal, from a built program:

```
$ ./refunds
corvid: this program cannot start with a test switch set:
  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
  `CORVID_APPROVE_AUTO` is set. It answers yes to every approval asked at the terminal, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.
```

`corvid serve` says the same lines under its own first line, ending "or start with `corvid serve --for-tests`". `corvid run` and `corvid act` say the `CORVID_APPROVE_AUTO` line, ending "or start with `corvid run --for-tests`". Refusing beats ignoring: an operator who set the variable believes something about the program that is not true. This is how a retired setting is already refused (`corvid-runtime/src/retired_settings.rs`).

**Amended 2026-12-28, as built in slice 2.** The clause "only a program built for tests reads it" is true only of a built program, so each kind of run says who reads the switch in its own words, from one place (`MadeFor`): a built program "only a program built for tests reads it"; `corvid serve` "only a server started for tests reads it"; the jobs worker "only a worker started for tests reads it"; `corvid run` and `corvid act` "only a run started for tests reads it"; a replay, which refuses only `CORVID_APPROVE_AUTO`, "a replay never reads it", and its line ends at "Remove the setting." The rest of each line is as above. The same amendment adds the other replay paths to the table: they build their runtime in the one function `corvid replay` uses, so each says the line and refuses `CORVID_APPROVE_AUTO` (`corvid test --from-traces` included, which is a replay and not a `test` block's run).

**2. A run that honours a switch says so as it starts, every time, on standard error:**

```
corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call), CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes). Not for production.
```

Nothing silences it. A server says it once; its runners do not, since the server reads their standard error. `corvid build --for-tests` says "built for tests" when it builds.

A refusal ends the process with the code a refused program already ends with, `1`, on both engines.

Each process decides from its own mark. A built server starts other processes of the same build: the start holder, a runner per route, the Python host, the run checker. Each stays silent about the line, and each decides whether to honour a switch from the mark it carries. None honours a switch because the variable reached it from its parent.

**3. Approval has one rule on both engines: only in a run asked for as a test run.** `CORVID_APPROVE_AUTO` is honoured by a program built with `--for-tests`, and by `corvid run --for-tests` and `corvid act --for-tests`, always with the line. Without the flag and with the variable set, `corvid run` and `corvid act` refuse to start and name it, exactly as a program not built for tests does. The interpreter never gains an approval from the environment alone. The variable replaces only the terminal's answer: a request, a job and a library are decided as they are today. `corvid test` keeps its `approvals:` line and never reads the variable.

The stand-ins and the approval are treated differently on `corvid run` on purpose. A stand-in answer is wrong text on a developer's screen, and the book tells users to set it with `corvid run`. An approval lets the next call happen: money moves, a record is deleted. So a stand-in needs the line, and an approval needs the person to have asked for a test run on the command itself.

Dropping the variable from both engines was considered. `corvid verify`, the shadow daemon's native replay and the benchmark runner run a program's `main`, where no `approvals:` line exists to declare the answer, and typing `y` into standard input cannot be told from a person. All three build the binary they run, so they ask for a test build. Of the 15 test files that name the variable, 12 run a built program or library with it and ask for a test build through the helpers in rule 6; 2 only remove it; 1 checks that a job refuses it. None passes it to `corvid run`, so the flag on `corvid run` and `corvid act` is new surface that nothing in the repository needs to adopt.

Outside tests, nothing approves automatically from the environment. Source declares it: a test's `approvals:` line, a route's `@approval`, or the approver a host registers.

**4. One function decides.** `corvid_runtime::test_switches` holds the list (name, what it does), `decide(made_for) -> Result<Honoured, String>`, where `made_for` says separately whether the run may honour the stand-ins and the approval, the refusal and the line. The model wiring, the tool stand-ins and the approver take the `Honoured` value and no longer read the environment themselves, so a path that skipped the decision honours nothing. The built server is not linked against the crate, so its template is rendered from the same list, as it is for retired settings (`build/server_render.rs:179`). `corvid doctor` reads the list too.

**5. The mark is in what was built, not beside it.** One option on the build, set by `--for-tests`, puts it in each thing the build makes:

- **A program.** A compiled `main` already hands the runtime its declarations before the runtime is built. A test build emits one more call, beside `corvid_register_rules`.
- **A library.** It has no `main`, so the mark is in the library's own start, where its runtime is built (`ffi_bridge/tokio_handle.rs`, near `:416`): an exported constant, or a call its constructor makes. A library built for tests and a plain one differ.
- **A built server.** The parent is generated Rust with no runtime, so its template gets a rendered constant from the same option. The handler binary carries the emitted call. Both come from one build with one flag. The handler reports its mark through the start holder (`CORVID_SERVER_START_HOLD`), and the parent refuses to start if the two disagree.

The `corvid.toml` beside the binary cannot carry the mark: an operator edits that file, and `CORVID_CONFIG` can name another.

The mark is part of three cache keys: `corvid run`'s native cache, the shared server build cache (template and handler), and the per-program object cache, the last only if the mark reaches generated objects. The aim is to keep it to the one call in `main`, so objects are reused between a test build and a plain one.

**6. A test asks for a test build through a helper only tests can reach. No environment variable asks for one.** There are two helpers:

- a test-only constructor of the build's options, for tests that call a build function directly (`build_native_to_disk` in the driver and in `corvid-codegen-cl`);
- a function in `corvid-test-paths` that makes the `corvid build` command and adds `--for-tests` to that child alone, for tests that run the command. `serve_support::built_server_of` calls it.

Of the 75 test files that set a switch, about 27 call a build function, about 11 run `corvid build` themselves, and 9 build a server through `built_server`. The counts are by pattern and overlap. Seven of the 27 share one helper in `corvid-codegen-cl/tests/parity.rs`. So about 30 files change how they build, and 21 that start `corvid serve` gain `--for-tests` on it. The 16 that use `corvid run --target native` change nothing. The tools that run a built program with switches (`corvid verify`, the shadow daemon, the benchmark runner) set the option in their own code.

## Using all three tiers

- **Backend.** The build knows what the program was built for, so the answer comes from a fact in the binary and not from the environment it lands in.
- **Interface.** A page served with a stand-in model says so at the server's start, on both servers.
- **AI.** An assistant's model and its approvals are never replaced by a variable alone. Where they are replaced, the first line of the log says so.

## Alternatives considered

- **Compile the switches out with a cargo feature.** The switches live in the runtime library that every built program links. Compiling them out means two libraries per platform, built and shipped for six platforms, and the 75 test files would run a library no user receives. The mark gives the same guarantee and tests what ships.
- **Only announce, never refuse.** A container's first log line is read by nobody, and the program still answers from stand-ins. The rule on hidden defaults asks for a refusal, not a warning.
- **A setting in `corvid.toml` beside the binary.** That is the same hole moved one file over: a deployment setting, not the program's source.
- **Leave it to deployment hygiene.** This is today, and it is item 633.
- **Require `--for-tests` on `corvid run` for the stand-ins too.** It is the simplest rule, but it breaks the commands the book and the examples give, for a switch whose worst result on a developer's terminal is a wrong answer. The flag is required where the consequence is an action: the approval.
- **Let `corvid run` honour `CORVID_APPROVE_AUTO` with the line alone.** It would make the engines agree by giving the interpreter a way to approve from the environment that it does not have today. Rejected in design, by the session that wrote this, not by the owner: the engines agree by both asking for the flag.
- **Set one variable for every test in `.cargo/config.toml` under `[env]`** (`CORVID_BUILD_FOR_TESTS`), so no test file is edited. This was the first draft. The variable would also reach `cargo run -p corvid-cli -- build`, so a contributor, a CI job that builds an example and `demo-verify` would each get a test build without asking for one. The helpers cost about 30 edited files and cannot be reached from outside a test.

## Slices

1. This proposal (Desktop).
2. **Desktop:** `test_switches` with its tests; `run`, `act` and `replay` say the line for a stand-in; `run` and `act` gain `--for-tests`, honour `CORVID_APPROVE_AUTO` only with it and refuse the variable without it; `serve` and the jobs worker refuse without `--for-tests`; `corvid doctor`; the book and the examples. Native call sites pass "made for tests" unchanged until slice 3, and the list says native is open.
3. **Mac**, about a day by its own estimate: the `--for-tests` option in the build and the three cache keys; the mark in a program, a library and a built server, and the parent's check that it agrees with its handler; `ffi_bridge` decides through `test_switches`, each runner from its own mark, and its two copies of the tool list become one; the worker's refusal in `native_jobs.rs`; the two test helpers and the test files that use them; `corvid verify`, the shadow daemon and the benchmarks ask for a test build.

One test holds both engines, `a_test_switch_is_honoured_only_in_a_run_made_for_tests`. It runs one program with a prompt, a tool and an `approve`. For each switch it checks five things: a plain build and a plain `corvid serve` refuse with the same sentences and both exit `1`; a test build and `corvid serve --for-tests` give the same answers and the same line; `corvid run` with a stand-in gives the same answers and the same line on each engine; `corvid run` with `CORVID_APPROVE_AUTO` refuses on each engine without `--for-tests` and approves with it; and with no switch set, nobody prints the line. It lands ignored in slice 2 with the reason "native is open". Item 633 is ticked when slice 3 is on `main`.

## What this changes in this repository's own programs

`docs/stability.md` asks that a change of meaning be run against every example, recipe and reference application, and that what it alters be listed. Nothing was run for this proposal. This list was made by reading every file outside `crates/` that names a switch, and slice 2 runs each one before it merges.

| Where | Files | How a switch is set | What must change |
| --- | --- | --- | --- |
| `examples/{code_review_agent, knowledge_base_assistant, local_model_chat, model_provider_routing, support_escalation_bot}`: `README.md`, `benchmark.md`, `docs/real-providers.md`, `docs/runbook.md`, one `provider_modes.json` | 20 | model and tool stand-ins, before `corvid run`, `corvid test` and `corvid eval` | nothing. `corvid run` gains the line; each page gains a sentence saying so |
| `examples/shared_library_catalog/host_c/*.c`, `host_py/demo.py`, `host_rust/src/main.rs` | 5 | the host sets the model stand-in, then loads the built library | the library is built with `corvid build --for-tests`; the example's build line and README say so. A library built without it refuses each call |
| `docs/reference/reference-apps/*/real-providers.md` | 5 | the same variables as the examples, with `corvid run` | nothing but the sentence about the line |
| `docs/book/15-testing.md` | 1 | model stand-in with `corvid run --target interp` | nothing but the sentence about the line |
| `.github/workflows/demo-verify.yml` | 1 (13 steps set a switch) | model and tool stand-ins on `corvid run` (4 steps), `corvid test` and `corvid eval` | nothing. None sets a switch for `corvid serve` or a built program, and its `corvid build` step stays a plain build |
| `scripts/book_runs.py` | 1 | model stand-in in the environment of every command it runs, `corvid serve` among them | its `corvid serve` command gains `--for-tests` |
| `scripts/verify_fan_out_progress.py` | 1 | model stand-in with `corvid run` | nothing |
| `scripts/benchmark_*.py`, `scripts/verify_{browser_stream, native_authoring, reading_list, stream_renderer}.py`, `benches/analysis/application.py` | 7 | `CORVID_TEST_MOCK_LLM="0"`, which turns nothing on | nothing: a switch that is off is not set |
| `benches/corvid/runner/src/main.rs`, `benches/corvid/README.md` | 2 | model stand-in and `CORVID_APPROVE_AUTO` on a built program | the runner builds its program for tests |
| `crates/*/tests` | 75 | all four switches | about 30 files ask for a test build through the two helpers; 21 that start `corvid serve` gain `--for-tests`; 16 that use `corvid run --target native` change nothing |

No example, recipe or reference application sets `CORVID_APPROVE_AUTO`.

## Stability

This is a change to what a correct program does (`docs/stability.md`, "Meaning"). It gets its own heading in the release notes with the old and new behaviour side by side.

**The owner was asked to approve two things (approved 2026-12-28, see the top of this page):**

1. The change itself: a built program, `corvid serve` or the jobs worker that is started with a test switch set, and was not made for tests, refuses to start; `corvid run` and `corvid act` refuse `CORVID_APPROVE_AUTO` without `--for-tests`.
2. That it ships with no warning release first. The stability page asks for a warning a release ahead "wherever the compiler can see the affected code". The compiler cannot see an environment, so the only possible warning is at run time. A release that warns and still honours the switch leaves production answering from stand-ins and approving everything for that release, and a warning in a container's log is what "only announce" already loses on. The choice is to refuse from the first release that has the rule.

The migration line: "A built program or `corvid serve` started with `CORVID_APPROVE_AUTO`, `CORVID_TEST_MOCK_LLM`, `CORVID_TEST_MOCK_TOOLS` or `CORVID_TEST_MOCK_INT_TOOLS` now refuses to start. Remove the setting, or build with `corvid build --for-tests` (start with `corvid serve --for-tests`) where the run is a test."

## Out of scope

Each is its own item, filed with slice 2. None is filed yet.

- **A source declaration that approves automatically outside tests,** for a batch program with nobody at a terminal. It is a language feature.
- **The shadow daemon approves in code.** On the interpreter it answers yes to every approval (`corvid-shadow-daemon/src/replay_pool/executors.rs:55`), with nothing in source saying so.
- **Recorded answers and a replayed trace are chosen by environment alone.** `CORVID_RECORDED_ANSWERS_DIR`, `CORVID_ANSWERS` and `CORVID_REPLAY_TRACE_PATH` make a built program answer from recordings. A server says so at start (`model_answers_line.rs:26`). Whether a plain built program announces it was not checked here, and the item starts by checking.
- **The channels between a built server and its runners can be set by anyone who starts the binary by hand** (`CORVID_HELD_RUN` with its granted calls on standard input, and the others).
