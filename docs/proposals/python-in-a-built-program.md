# A built program calls Python

Status: slices 1 to 3 built, 2026-12-26. A built program and a built server call Python; a library build, an approval-gated call (slice 5) and `--target=wasm` still refuse it by name.

## The gap

`import python "..."` runs only on the interpreter. `corvid run`, `corvid serve` and `corvid test` call an installed module or a project's own `.py` file as a typed function. `corvid build` refuses the program:

```text
program imports Python module `numpy` - native Python FFI is not implemented yet
```

The refusal is in `corvid-driver/src/native_ability.rs` (`NotNativeReason::PythonImport`), with backstops in `corvid-codegen-cl/src/lib.rs` and `corvid-codegen-wasm/src/lib.rs`.

So a program that imports Python cannot be built, and cannot be served as a built server. The owner made interop (Python, TypeScript, C and HTTP on both engines) the first priority for the January launch. AGENTS.md's rule "Done means the interpreter and native code" counts a feature as done only when both run it. This is the largest interop gap left.

## The program this makes buildable

A bakery's planning service. It forecasts next week's bread with NumPy in the project's own file, and takes a median from Python's standard library.

```corvid
import python "../python/forecast" as forecast effects: pure:
    fn next_week(sales: List<Float>) -> Result<Plan, String>

import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float

type Plan:
    loaves: Int
    low: Int
    high: Int

type Week:
    bakery: String where len_between(1, 80)
    sales: List<Float>

agent plan_baking(week: Week) -> Result<Plan, String>:
    return match forecast.next_week(week.sales):
        Ok(plan) -> Ok(plan)
        Err(problem) -> Err("No plan for " + week.bakery + ": " + problem)

agent typical_day(week: Week) -> Float:
    return stats.median(week.sales)

traces:
    location: "runs"
    keep: 7 days

server bakery:
    route POST "/plan" body Week -> json Result<Plan, String>:
        return plan_baking(body)

    route POST "/typical" body Week -> json Float:
        return typical_day(body)
```

```python
# python/forecast.py: an ordinary module that knows nothing of Corvid.
import numpy as np

def next_week(sales):
    if len(sales) < 7:
        raise ValueError(f"need at least 7 days of sales, got {len(sales)}")
    recent = np.array(sales[-28:])
    expected = float(recent.mean()) * 7
    spread = float(recent.std()) * 7 ** 0.5
    return {"loaves": round(expected), "low": round(expected - spread), "high": round(expected + spread)}
```

```toml
# corvid.toml
[python]
library = "found"
```

After this proposal is built:

```text
$ corvid build --target server src/main.cor
placed Python file `python/forecast.py` beside the binary
placed the Python plugin `lib/libcorvid_python.so` beside the binary
built target/server/bakery

$ ./target/server/bakery          # on a machine whose Python has no NumPy
`bakery` did not start: this program calls Python, and the Python it uses
(3.12, /usr/lib/x86_64-linux-gnu/libpython3.12.so.1.0) has no module `numpy`,
which `python/forecast.py` imports. Install it for that Python:
`python3 -m pip install numpy`
```

With NumPy installed, the server starts. `POST /plan` answers what `corvid serve` answers for the same body, in the same words, and leaves the same trace. Three days of sales give `{"tag":"err","err":"No plan for Rye & Co: ValueError: need at least 7 days of sales, got 3"}` on both.

## How a built binary reaches Python

### Option A: load the same `corvid_python` plugin at run time

The built program's runtime opens the plugin the interpreter already opens (`corvid-runtime/src/python_plugin.rs`), from the same places:

1. `CORVID_PYTHON_PLUGIN`;
2. the binary's `../lib/`;
3. beside the binary.

It reaches the plugin through the runtime call that every native tool call already makes. Nothing new crosses from compiled code into the runtime.

### Option B: link libpython into the binary

The binary links one Python's shared library, or embeds it statically.

### Option C: run Python as a subprocess that speaks JSON

The runtime starts a `python3` child process and sends it each call over a pipe.

### Weighed against the rules

| | A: plugin at run time | B: link libpython | C: subprocess |
| --- | --- | --- | --- |
| **One marshalling, one checking path** | Yes. The plugin's JSON boundary, its typed decode (`json.dumps` with `allow_nan=False`) and its exception line are the interpreter's own. The runtime's `dispatch_tool` (policy, recording, replay, the job journal, secret scrubbing, `Err` mapping) is shared already. | Only if the plugin's code is linked in as a library. Otherwise there are two copies. | No. A second encoder on the Python side, a second exception mapping and a second module loader, unless the interpreter moves to it as well. |
| **Which Python, declared or refused** | The library is opened by a declared path, or by the declared `found` lookup. A missing one is a refusal to start, naming what is missing. | The build machine's Python is baked in. On a machine without that exact library, the system loader stops the binary before Corvid can say anything. | The `python3` on the PATH unless declared. A user's `print()` corrupts the channel unless the protocol moves to another descriptor. |
| **A machine with no Python** | The binary starts and links no Python. A program that imports Python refuses to start, by name. A program that does not import Python never looks. | The binary does not start at all, even for a program that never calls Python on that path. The message is the loader's, not ours. | Starts. The first call fails unless a start check is added. |
| **Reproducible builds** | Yes. The binary holds module names, project-relative paths and checksums, never a machine's path. | No. The output depends on the build machine's Python, and building for another platform is impossible. | Yes. |
| **Deployability** | The binary, `lib/`, the Python files and a Python 3.8 or newer with its shared library. The plugin uses the stable ABI, so any Python 3.8 or newer serves it. | Needs the exact Python the build machine had. | Any `python3`, but each process also runs a child. |
| **Isolation** | A crash in a C extension takes down the process. For a built server, that is one request's runner process, not the server. | Same as A. | A crash takes down only the child. This is C's real advantage. |
| **Work** | Small. See the slices. | Large, and it fights the release's "no libpython" check (`release.yml`). | Large: a protocol, a process lifecycle, a second loader. |

**Recommendation: A.**

- It is the only option with one marshalling path and one checking path for both engines. Because the boundary is already one JSON request and one JSON reply, every behaviour the interpreter has (typed decode, NaN refused, `Err` from an exception, secret scrubbing, replay, the job journal) is the interpreter's own code, not a copy.
- It is the only option in which a machine without Python gets Corvid's words and not the loader's.
- It keeps builds reproducible, and keeps the binary free of Python.
- C's isolation can come later without changing this design, because the plugin's request and reply are already JSON. A subprocess transport behind the same `python_plugin::request` would serve both engines at once. It is not needed to close the gap.

## What the compiler emits for a typed Python call

The lowering already turns each imported function into a tool named `python:<module>.<function>` (`corvid-ir/src/lower.rs`), with `IrTool::python` set. Native code calls every runtime-owned tool through `lower_runtime_call` and `corvid_runtime_call` (`ffi_bridge/typed_json.rs`). That call:

- encodes each argument with the public JSON mapping;
- runs `Runtime::call_tool`;
- decodes the answer into the declared type through the embedded plan, with `corvid_public_json::decode` and `UnknownFields::Ignore`.

The interpreter's `tool_json::tool_result` uses that same decoder. So a Python call needs no new lowering. It needs the runtime to know, from the name alone, what the interpreter knows from the IR.

**What becomes shared:**

1. **`corvid_runtime::python_calls`**, new, shaped like `connectors.rs`:
   - `PythonCallSpec { module, member, file: Option<ProjectFile>, effects, returns }`, with `ProjectFile { path, sha256 }`. The path is relative to the project.
   - `python_calls_from_ir(&IrFile)`, and the JSON pair `python_calls_json` and `python_calls_from_json` that a native binary embeds.
   - `RuntimeBuilder::python_calls(specs)`.
2. **`PythonReturns::for_declared(&Type)`.** The `match` on `Type::Result(_, String)` moves from `corvid-vm/src/interp.rs` into `imported_python.rs`, so there is one rule for "an exception is an `Err`".
3. **`Runtime::call_tool("python:…")`** finds the installed spec and takes the existing Python branch of `dispatch_tool`. That branch is unchanged: the policy check, `PythonRuntime::call(.., typed: true)`, `PythonReturns::answer`, and the secret scrub of the `Err` line.
4. **Both engines call through it.** The interpreter installs the same specs and calls `call_tool` / `call_tool_revealing_secrets`. Then `call_imported_python` and the interpreter's hand-built `ImportedPython` are removed. One path, so the engines cannot drift.
5. **`host_tools::is_host_tool`** returns false for a tool with `python` set. Native lowering, the native ability scan and the job workers share this rule, so all three treat a Python call as runtime-owned. No `#[tool]` symbol is linked for it.
6. **`corvid-native-runtime`** turns on `corvid-runtime/python`. The feature adds only `libloading` code and links no Python.
7. **The generated `main`** calls `corvid_register_python_calls(json)` before the runtime starts, as it calls `corvid_register_connectors` today. `tokio_handle.rs` installs the specs and runs the start check (below).

## Which Python, declared

The interpreter today uses the first Python 3 library it finds, with `CORVID_PYTHON_LIBRARY` to override it. A built program runs on a machine its author may never see, so which Python it runs is a choice with a security consequence: which code runs, and with which installed packages. Under "No hidden defaults", it is declared.

```toml
[python]
library = "found"          # look it up as `corvid run` does, when the program starts
# or
library = "/opt/python3.12/lib/libpython3.12.so.1.0"
```

- `corvid build` refuses a program that imports Python when the `corvid.toml` it carries has no `[python] library`. The message names the setting and both of its values.
- `CORVID_PYTHON_LIBRARY`, set where the program runs, overrides a declared path. This is the deployment's own choice, written down at the deployment.
- At start, the program says which Python it opened, on its error stream, in one line.
- On Windows the declared path names `python3.dll`. The runtime opens it by its full path before the plugin, so Windows' search order picks nothing else. `found` keeps today's search.

**Alternatives considered.**

- A declaration in the Corvid source. Rejected: the path differs from machine to machine, and source should not hold it.
- `corvid build` writing the Python it found at build time into the build's configuration. Rejected: that still picks silently, only earlier.
- Requiring the declaration on the interpreter too. Proposed for `corvid serve` after one release of warnings, under the stability page's rule for a changed default. `corvid run` and `corvid test` are a developer's own machine and keep today's lookup.

## Start check: refuse to start, never crash at the first call

A built program, or a built server, that imports Python checks before it does any work. The check is shared runtime code, `python_plugin::start_check(&[PythonCallSpec])`, and `corvid serve` calls it too, so both servers refuse with the same words. It runs these steps in order, and stops at the first that fails, naming what failed:

1. **The declared Python opens.** This uses `no_python()`'s existing words.
2. **The plugin is found and speaks this runtime's version.** This uses the existing words of `load()`.
3. **Each installed module the program imports can be found.** This is a new plugin request, `{"op": "check", "modules": [...], "files": [...]}`, so the plugin's version goes from 3 to 4. It uses `importlib.util.find_spec`, which runs none of the module's code.
4. **Each project file is beside the binary, unchanged.** Its SHA-256 must match the one the program was built with. This is the same rule native local models follow (`build/models_beside.rs`). A changed file says: "`python/forecast.py` changed after this program was built; build it again".
5. **The modules each project file imports at its top level can be found.** These are read with Python's own `ast` module, without running the file. An import inside `try` or `if` is skipped, because the file has its own fallback there.

**A replay skips the check.** When `CORVID_REPLAY_TRACE_PATH` is set, no Python runs, so the program needs none.

**In a built server, the server asks its route runner at start.** This is the pattern of the table check (`a-built-server-checks-its-tables-against-the-migrations.md`): a new `CORVID_PYTHON_CHECK` setting, answered like `CORVID_READY_CHECK`. A failure means the server never listens. `/readyz` does not repeat the check, because Python cannot disappear from under a running process.

## Errors

- **An exception becomes an `Err`** when the function is declared `Result<T, String>`. The `Err` holds Python's one line, such as `ValueError: …`. This is the existing `dispatch_tool` branch, now reached from both engines.
- **A secret in an exception is not in the `Err`.** `RevealedToolArguments::scrub_text` runs in that same branch. Native code already passes the revealed arguments to `call_tool_revealing_secrets`. `a_secret_in_an_exception_is_not_in_the_err` gets a built-binary half that checks the program's output and the trace folder.
- **Faults stop the run the same way, in the same words.** A missing function, a value of the wrong type, `SystemExit`, and an exception the declared type cannot hold are all faults. On the interpreter, a fault is `RuntimeError::PythonFailed` with the traceback. In native code, `corvid_runtime_call` stops with `corvid: \`<tool>\`: <error>` through `outage::fail_error`.
  - The parity test compares the two error streams' fault lines. Where they differ, native code takes the interpreter's words through one formatter in the runtime. The exact present wording on each side has not been compared yet; slice 2 does it first.
- **A reply that does not fit its type** is an unusable reply on both engines, worded by `corvid_public_json::unusable_answer("tool", …)`. That is already shared.
- **A NaN argument** is refused by the public JSON encoder on both engines. A NaN result is refused by the plugin's `json.dumps(allow_nan=False)`, which both engines reach.

## Replay and durable jobs

Both already happen in `dispatch_tool`, before the Python branch, so they need no new code:

- **A replay is served from the trace.** `replay_source()` answers before the plugin is touched, so a built program replays a recorded Python call on a machine with no Python, as the interpreter does. `every_recording_replays_without_python_or_the_price_tool` and `a_program_imports_its_own_python_file` get built-binary halves that delete the Python files, hide Python, and replay.
- **A durable job's retry is served the recorded result.** `journal_lookup` answers before the call, so a job attempt that already called Python does not call it again.
- **The trace events** (`tool_call` and `tool_result` under the `python:` name) are written by the same code on both engines.

## Built servers, job workers and the GIL

**One plugin per process, one Python thread per process.** This is unchanged. `python_plugin.rs` runs every call on one long-lived thread, because Python 3.14 crashes a short-lived caller thread when it exits. Within a process, Python calls take turns, on both engines.

**A built server runs each request in its own route runner process.** So concurrent requests run Python in parallel processes, with no GIL shared between them. But each request pays for starting Python and importing its modules. NumPy takes a noticeable share of a second to import.

- Slice 3 measures it and writes the number down, saying how many runs, on what machine, and on what date.
- Keeping Python warm is a later slice (below). The precedent is `CORVID_RUN_CHECK=serve`, where one long-lived runner answers every such check.

**A job worker** reaches a Python call as a runtime-owned call, through the shared rule in step 5 of "What becomes shared". It loads the plugin once per worker process.

**Free-threaded Python builds** (`3.13t`) are not served. The plugin uses the stable ABI, which they do not offer. The start check says so by name.

## Packaging

**`corvid build`** places these beside the binary:

- **The plugin.** It is copied from the `corvid` installation's own `lib/`, found by the same lookup (`python_plugin::plugin_candidates`, made `pub`), into the build's `lib/`. The runtime looks for it there first.
  - The plugin and the native runtime archive come from the same release, and the ABI check refuses a mismatch by name.
  - A `corvid` without the plugin refuses to build a Python program: "this `corvid` has no Python plugin to put beside the binary".
- **The project's own Python files.** Each goes at its path relative to the project, such as `target/bin/python/forecast.py`, with its checksum built into the binary.
- **`corvid.toml`**, which carries `[python] library`. It already travels with the binary (`carry_config_beside`).

**The layout (decided in slice 3, answering the native review's point 6).** The plugin goes in the build's `lib/`, which is the binary's `../lib/`, the runtime's second place to look:

```text
target/bin/<program>            the program, or a built server's route runner
target/bin/<program>-jobs       a job runner
target/bin/corvid.toml
target/bin/python/forecast.py   each project file, at its path from the project
target/lib/libcorvid_python.so  the plugin
target/server/<program>         a built server, which starts target/bin/<program>
```

A built server's route runner is the program in `bin/`, so the runner, the program and the job runner all find the one plugin at `../lib/`. The server itself runs no Python. The project folder the files are written from is the one `corvid check` holds every import inside (`python_project_root`), and the embedded calls are written from that same folder (`PythonBuild::embedded`), so the binary and the placed files cannot disagree.

**Why the project's own files are copied beside the binary**, and not built into it or read from the project:

- **Not built into the binary.** Python reads a module from a file. Tracebacks name its file and line, and `__file__` lets it open data beside itself. Running it from a string inside the binary breaks both, and the tracebacks a developer reads would point nowhere.
- **Not read from the project.** That would put a machine's absolute path into the binary, so the build is not reproducible, and a binary moved to a server finds nothing.
- **Copied.** This keeps the paths relative, so the binary and its folder are one bundle that runs from anywhere. It matches what the interpreter's package already carries (`python_files_imported_by`, used by `corvid build --target web` and `corvid deploy package`). The checksum means a file changed after the build is refused, never run silently.

**`corvid deploy package`** already copies the Python files for an image that runs `corvid serve`. When it packages a built server, it carries the same folder. The image must also install the declared Python with its shared library, and the program's installed modules. What `corvid build` prints as needed is the list the Dockerfile writer reads, so there is one list. The image starts from the official Python image and installs the program's packages from a locked file with hashes, as the owner decided (below).

## The three tiers

- **The backend** gets every Python library in a built binary and a built server: NumPy, scikit-learn, a vendor SDK. They are typed at the boundary, traced, replayable without Python, and journaled in durable jobs. The server checks at start that the machine has what the program needs. It does not find out at the first request.
- **The interface.** A route or action backed by Python is still a route or action. Its contract, form validation and conflict handling come from its declared types, whichever engine serves it, and the page sees nothing Python-specific. A Python exception declared as `Result<T, String>` arrives as the typed `Err` the generated clients already handle.
- **An assistant** reaches a Python-backed action only through the actions the author declared. The import's declared effects are part of that action's effects, so approval, cost and the trace apply to the assistant's call. The timeline shows the `python:` call like any tool call.
- **A coding AI** gets a new answer. `corvid build` knows, from the IR alone, which modules and files a program needs on the machine and which Python it declared. The build prints that list, and a coding AI can ask for it before a deployment fails. Measured gain: a missing module becomes a refusal before the server listens, where a separate stack ships the server and fails at the first request.

## Slices

Each slice ships on its own. Under "Done means the interpreter and native code", the feature stays open until slice 3's test passes. Until then, [what works today](../reference/what-works-today.md) keeps saying "a built program refuses it".

**Slice 1: one Python path for both engines.** Owner: the backend and AI session (mine). Runtime shared code:

- `python_calls` (specs, JSON form, builder);
- `PythonReturns::for_declared`;
- `call_tool` routing for `python:` names;
- the interpreter moved onto `call_tool`, with `call_imported_python` removed;
- `is_host_tool` excluding Python calls;
- plugin request `check` (plugin version 4) and `start_check`, which `corvid serve` and `corvid run` call at start, except in a replay;
- the `python` feature on `corvid-native-runtime`.

No program's behaviour changes, except that `corvid serve` refuses to start where it would have failed at the first Python call. That change gets its own heading in the release notes. The existing interpreter Python tests are the proof. Native code still refuses.

**Slice 2: native code calls Python.** Owner: the native session (Mac: `ffi_bridge`, `codegen-cl`).

- `corvid_register_python_calls`, emitted in every generated `main`, route runner and job runner that has Python calls;
- `tokio_handle.rs` installing the specs and running `start_check`;
- the route runner answering `CORVID_PYTHON_CHECK`;
- the backstop in `corvid-codegen-cl/src/lib.rs` removed;
- fault words matched to the interpreter's.

Proven by `codegen-cl`'s own tests, which build a Python program directly. The driver still refuses, so users see no change yet.

*Built 2026-12-26.*
- `corvid_register_python_calls(specs, program, check_at_start)` is emitted once, in `emit_runtime_start`.
- `tokio_handle.rs` installs the calls, with each project file found beside the binary, and a built program and a job runner run `check_python_at_start` as the runtime is built. A refusal reads `error: <program> cannot start: <problem>`, as on `corvid run`.
- A route runner runs once per request, so it checks only when its server asks with `CORVID_PYTHON_CHECK=1` (`ffi_bridge::PYTHON_CHECK_ENV`), and then ends.
- The backstop is gone for programs, servers and job runners.
- A library that imports Python is still refused by name, because its host calls it with no start of its own to check Python first. Filed as readiness 368.
- Held by `crates/corvid-codegen-cl/tests/native_python_calls.rs`, outside the parity suite, because a parity test builds only what `corvid build` builds. Slice 3 moves it into the suite.

**Slice 3: `corvid build` builds it.** Owner: mine (driver, CLI, docs).

- `NotNativeReason::PythonImport` lifted;
- the `[python] library` declaration required;
- the plugin, the files and their checksums placed beside the binary;
- the needed list printed;
- the built server's start check;
- the guide (`docs/guides/ffi-python.md`), [what works today](../reference/what-works-today.md), the learnings entry, and the measured first-call cost in a built server.

**The test** is `crates/corvid-cli/tests/a_python_call_runs_alike_on_both_engines.rs`. It runs the bakery program above with `corvid run` and as a built binary, then with `corvid serve` and as a built server, and compares, for each:

- **the value**: an `Ok` plan, an `Err` from an exception, and a median;
- **the refusal**:
  - a fault from a function that is not there;
  - a reply of the wrong type;
  - a start on a machine with no Python, in the same words on both servers;
  - a project file changed after the build, built binary only;
- **the trace**: the same `tool_call` and `tool_result` events, and a replay of each engine's recording with the Python files deleted and Python hidden.

The secret test and the replay tests named above get their built halves in the same slice. This slice ticks the feature done.

**Slice 4: the build fetches a standalone Python when the source asks for it.** So a built program can be copied as one folder to a machine with no Python and run (owner, 2026-12-26).

- The source declares it, never by default: `[python] bundle = "3.12.8"`.
- `corvid build` downloads that exact standalone CPython build (python-build-standalone, the builds `uv` uses), checks it against a pinned hash, and places it beside the binary with the program's locked packages and `.py` files, in the folder slice 3 already writes. The start check finds it there.
- The `corvid` release does not carry it. A security fix reaches a program by rebuilding, as with the base image; Corvid never ships a Python release of its own.
- For a site with no network, the build takes an already-downloaded copy of the same file (`--python-from <file>`), checked against the same hash.
- The test runs a built program, after a Python call, on a machine with no system Python. Owner: mine, with Mac for anything in the native start-up.

**Slice 5: an approved Python call in a built program.** The interpreter keeps the approval of a `human_required` import in its own environment (`corvid-vm/src/env.rs`, `record_python_approval` and `consume_python_approval`), so native code has no way to check it.

- The record of which invocation was approved moves into the runtime, and both engines use it. That part is mine.
- Native `approve` of a `python:` call records into it. That part is Mac's.
- Until this slice ships, `corvid build` refuses an import whose effects need approval: "a Python call that needs approval runs on the interpreter for now; native support is planned". This is a narrowing, scheduled here and on the list.

**Slice 6: a built server keeps Python warm.** Only if slice 3's measurement shows a cost that matters. One long-lived runner per server holds Python and answers the route runners' Python calls, as `CORVID_RUN_CHECK=serve` does for run checks. Owner: Mac for the runner, mine for the runtime side.

## Out of scope, with reasons

**Stays refused by name after slice 1:**

- **WebAssembly (`--target wasm`).** A browser has no CPython to load. Pyodide would be a second Python with different packages, so it is a design of its own. The refusal in `corvid-codegen-wasm` stays.
- **Python source generation (`--target python`).** It is unaffected.
- **Approval-gated Python imports in a built program**, until slice 5.

**Not covered by this proposal, and filed:**

- **A project-managed, locked virtual environment** (roadmap B02's full row). The `[python]` section is where it goes, as `environment = ".venv"`, which names both the Python and its packages. It is not needed to close the gap and is larger: locking, creating and placing the environment.
- **Async Python functions, Python objects held as typed handles, and iterators** (also B02). The interpreter does not have them either.
- **`tools.py` `@tool` implementations in a built program.** That is a second Python entry path (`load_tools` and `invoke_tool`). A built program does not serve a `tool` whose only implementation is in `tools.py`. How it refuses one has not been checked for this proposal. If it is not already a refusal that names `tools.py`, making it one is filed as its own item. Typed imports are the path to recommend.
- **Choosing among several Pythons by version** (`library = "3.12"`). A path or `found` covers deployment. A version selector can come with the virtual environment.
- **Free-threaded Python.** The stable ABI does not cover it yet.

## Stability

Read against [what may change, and how you will be told](../stability.md):

- No program that builds today changes, because every program that imports Python is refused by `corvid build` today.
- `corvid serve` refusing to start without Python, where it used to fail at the first call, is a change to what a program does. It gets its own heading in the release notes.
- Requiring `[python] library` on `corvid serve` would come only after a release of warnings, if adopted.
- The plugin's version changes from 3 to 4. The runtime already refuses a plugin of another version by name and says how to get a matching one.

## Decided by the owner (2026-12-26)

1. **Corvid does not ship a Python.** The `corvid` release does not bundle one: a developer who imports Python already has the Python their packages are installed in, and a second, bundled one would not see them. Corvid would also have to patch CPython, OpenSSL and SQLite on its own schedule.
2. **A deployment image starts from the official Python image.** When a program imports Python, `corvid deploy package` builds on the official Python base image for the version `corvid.toml` declares (for example `python:3.12-slim`). Python's maintainers keep that image patched, and its licence notices come with it.
3. **A deployment image installs the program's packages from a locked file with hashes, at build time.** `corvid.toml` names the file (for example `[python] packages = "requirements.lock"`), installed with hashes required (`pip --require-hashes`, or a `uv.lock`). `corvid deploy package` refuses to build when the program imports a module the locked file does not cover, and names the module. Nothing is installed that the source did not ask for, every build gets the same packages, and a missing package fails the build, not the first request. The start check stays as the backstop on any machine.

4. **Containers by default, and plain machines too.** For a server or virtual machine without containers, `corvid deploy package` prints what the machine needs (the Python version and its shared library, the locked packages, the program's own files and their checksums) as a readable list and as a manifest a provisioning tool can read, from the same one list the image writer reads. The built program checks itself (`--check`) and reports what is present and what is missing, in the same words its start check uses. Corvid writes no install scripts for each Linux distribution.
5. **Offline and air-gapped deployments work.** An image builds from the official Python image mirrored into the site's own registry, and installs the same hash-locked packages from a local folder of package files declared in source (`[python] wheels = "./wheels"`) instead of PyPI. A plain machine with no Python and no network uses slice 4's standalone Python, given as a file.
6. **A standalone Python fetched at build time comes straight after the core work** (slice 4 above), so "copy one folder and it runs" is real before the preview.

## The native session's review (2026-12-26)

Option A holds. Seven points the slices follow:

1. **One call site.** `emit_runtime_start` in codegen's entry already runs for every compiled main, route runner and job runner, and it is where `corvid_register_connectors` is emitted. `corvid_register_python_calls` goes there once, not three times.
2. **One rule for "is this a host tool".** `corvid_runtime::runtime::is_native_runtime_tool` returns true for `python:` names, in the runtime, so `native_ability`, codegen's `is_host_tool` and the job workers read the same rule (slice 1).
3. **Python is never unloaded.** A native run ends through C `exit`, so `corvid_runtime_shutdown` runs at exit. Dropping the Python runtime and unloading the plugin or libpython while Python's thread exists can crash or hang the process after it has answered. The loaded plugin and libpython are kept for the life of the process (slice 1). Slice 2's test ends a built program and a built route runner after a Python call on Linux, macOS and Windows, and checks the exit status and stderr, not only the answer.
4. **A Python fault under `try` is treated alike.** Native runtime-call failures are catchable outages. The interpreter's handling of a Python fault inside `try ... else` is made to agree, and the parity test includes a fault inside `try` (decided in slice 1).
5. **The new export** updates the runtime's library-catalog test (slice 2).
6. **Where the plugin is found.** A built server's route runner must find the plugin placed beside the server. Slice 3 states where the runner binary sits relative to `lib/`, and the start check names the path it looked in.
7. **Job runners check at start too,** with the same words, so a worker never fails at its first job (slice 2, through the same `emit_runtime_start`).
