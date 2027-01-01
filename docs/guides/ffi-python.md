# Calling Python from a Corvid service

## Direct imports in an interpreted program

```corvid interp
import python "math" as numbers effects: pure:
    fn gcd(left: Int, right: Int) -> Int

agent main() -> Int:
    return numbers.gcd(18, 12)
```

The name after `fn` is the Python function's own, so a function named like a word Corvid keeps for itself (`test`, `error`, `nothing`) cannot be imported as it is. Give it another name in the Python file, or add a line there that does: `check_stock = test`.

Run `corvid run main.cor` with a Python-enabled CLI and a compatible Python installation. The example prints `6`. Direct imports run on the interpreter (`corvid run`, `corvid serve` and `corvid test`) and in a built program or built server (`corvid build`, `corvid build --target=server`), with the same answers, the same refusals and the same trace; see [Which Python a built program uses](#which-python-a-built-program-uses). A library (`--target=cdylib`) calls Python too, and checks it on its first call. Three builds still refuse a program that imports Python, by name: a static library (`--target=staticlib`), which has no file of its own to keep its Python files beside; a call whose effects need approval, which runs on the interpreter until approval of a Python call moves into the runtime; and `--target=wasm`, because a browser has no Python to load. Install third-party modules on the deployment machine in the embedded interpreter's import path. Before the program does any work, `corvid run`, `corvid serve`, a built program and a built server check that Python, Corvid's Python plugin and every module the program imports (and every module its own Python files import at their top level) can be found, and refuse to start otherwise, naming what is missing and how to install it. The check runs none of the modules' code, and a replay skips it. Direct imports use synchronous Python functions. Values cross the boundary by copying, and Corvid checks the returned data against the declared type. A Python exception includes the function name and traceback. The import effect list applies to each member. Replay can supply the recorded result even when the module is absent. For an operation whose declared trust level requires approval, use the imported function's qualified name.

```corvid interp
effect reviewed:
    trust: human_required

import python "math" as numbers effects: reviewed:
    fn gcd(left: Int, right: Int) -> Int

agent main() -> Int:
    approve numbers.gcd(18, 12)
    return numbers.gcd(18, 12)
```

The approval statement shows the module, function and argument values to the reviewer. The following call executes after acceptance. Each approval covers one invocation with those argument values in the enclosing block. Bind computed arguments to locals first when both statements should use the same result.

`corvid check` reads the Python files of your own that a program imports, without running them. A function whose name is nowhere in its file is warned about (`W0216`), with the name you may have meant. It does not look inside installed modules.

## Which Python a built program uses

A built program runs on a machine you may never see, so which Python it opens is written in `corvid.toml`, never picked for you:

```toml
[python]
library = "found"          # the first Python 3 found where the program starts, as `corvid run` finds it
# or
library = "/opt/python3.12/lib/libpython3.12.so.1.0"
```

- `corvid build` of a program that imports Python stops without this line, with "Python library required", and names both values. `corvid run --target native` does too; `corvid run` without `--target` then runs the program on the interpreter and says why.
- `corvid run`, `corvid serve` and `corvid test` do not ask for it. They use the Python on your own machine, or the one the line names when you write it.
- A path is that library and no other, on both engines. A relative path is read from the folder `corvid.toml` is in, which for a built program is `bin/`, beside the binary. A library that does not open stops the program before it does any work, naming the path: "the Python library `corvid.toml` declares, `…`, did not open".
- `CORVID_PYTHON_LIBRARY`, set where the program runs, overrides the line. It is the deployment's own choice, written down at the deployment.
- On Windows a path names `python3.dll`. It is opened by its whole path before the plugin, so Windows uses that one and searches for no other.
- An unknown key under `[python]` is refused, so a misspelt `library` is never ignored.
- For a machine with no Python, `bundle = "<version>"` carries one beside the program instead; see [A built program that carries its own Python](#a-built-program-that-carries-its-own-python).

`corvid build` puts what the program needs beside the binary, so the folder runs wherever it is copied. `corvid run --target native` places the same files beside its cached binary, by the same function:

```text
target/
  bin/main                 the program (a built server's route runner is bin/main-routes)
  bin/corvid.toml          with its [python] line
  bin/python/forecast.py   each of your project's Python files, at its path from the project
  lib/libcorvid_python.so  Corvid's Python plugin (corvid_python.dll on Windows, .dylib on macOS)
  server/main_server       a built server, which starts its route runner in bin/ for each request
```

The server is named for the source file: `corvid build src/shop.cor --target=server` writes `target/server/shop_server` (`shop_server.exe` on Windows).

The binary records each file's SHA-256. A file changed after the build is refused when the program starts: "`python/forecast.py` changed after this program was built; build it again". The build then prints what the machine that runs it needs: the Python declared, the plugin, each installed module the program imports, and each of its files with its checksum.

A built program that only calculates, and calls none of the Python it imports, warns when something is missing and then runs. A release on or after 2027-06-30 will refuse to start it, as `corvid run` on the interpreter does today. Install what the warning names, or take the import out.

A built server checks, before it listens, that the machine has what the Python calls need, and does not start otherwise, in the words `corvid serve` uses.

**A built server starts Python once and keeps it**, as `corvid serve` does. A server whose program imports Python starts one Python when it starts, and every request sends its Python calls there. So:

- A module is imported once. What it keeps between calls (a loaded model, a cache, a counter) is still there for the next request, on both servers.
- Python calls take turns, one at a time, on both servers.
- If the server's Python stops, the server says so on its error stream and starts it again, each time; what the modules held starts fresh. When it keeps stopping soon after it starts, the server waits longer before each new start, up to a minute, and calls answer that Python is not available until then. A call that was running when it stopped answers that Python is not available, and is never run twice.
- A function that calls `os._exit` ends its own call, with an error in the server's log, and not the server, on both servers. A program run with `corvid run` or built ends, as in Python.
- A crash inside a Python package, such as one that uses memory it does not have, cannot be stopped. The log says which Python line it happened on, on both servers. `corvid serve` holds Python inside itself, so it ends too; a built server starts Python again.
- What Python writes to `sys.stderr` goes to the server's log a whole line at a time, with the secrets the server knows replaced by `<redacted>`, on both servers. What Python prints to its standard output is passed on as it is.
- A server whose program imports no Python starts nothing extra and needs no Python installed.

**A Python file changed after the build.** The check of each file's SHA-256 is made when the server starts, not on each request:

- A server started after the change refuses to start: "`python/forecast.py` changed after this program was built; build it again".
- A server that is already running keeps a module it has imported. It does not use the changed file and does not refuse the request. Build again and start the new server to use the change.

The file that is checked is the build's copy, `target/bin/python/forecast.py`. A change to the project's own `python/forecast.py` reaches a built server only through a new build. `corvid serve` reads the project's own file, and makes no such check.

## A built program that carries its own Python

For a machine with no Python at all, `corvid.toml` can ask the build to carry one:

```toml
[python]
bundle = "3.12.8"
```

`corvid build` then fetches that exact standalone CPython (the python-build-standalone build `uv` installs), checks it against the SHA-256 Corvid pins for it, and unpacks it beside the binary:

```text
target/
  bin/main
  bin/corvid.toml          with bundle = "3.12.8"
  bin/python/forecast.py
  lib/libcorvid_python.so
  python-3.12.8/           the standalone Python, about 78 MB unpacked on Linux
```

Copy the whole `target/` folder to the machine and run `bin/main`. The program opens the Python beside it and no other: it does not ask `python3`, and it reads its standard library from the bundle, not from a Python installed on that machine.

- **Which versions.** Corvid pins each version it offers. Today that is 3.12.8, for Linux (x86-64 and ARM64) and macOS (x86-64 and ARM64). Another version is refused, listing the versions there are. Only Linux x86-64 has been run end to end so far.
- **Windows is not built yet.** A bundle on Windows is refused by name; use `library` there for now.
- **The standard library only, for now.** The bundle carries Python's standard library and your project's own files. Installing your project's locked packages into it is planned. Until then, a program that imports an installed package, such as `numpy`, is refused when it is built, naming the module, and you use `library` for a Python that has the package installed.
- **No network.** The file is fetched over HTTPS once and kept in your cache folder (`CORVID_PYTHON_CACHE_DIR` moves it). With `CORVID_OFFLINE=1`, or on a machine with no network, download the file the error names, then build with `corvid build --python-from <file>`. That file is checked against the same pin; a different file is refused.
- **`corvid run` keeps your own Python**, where your packages are installed: it runs the program on the interpreter and says so. `corvid run --target native` places the same bundle beside its cached binary, as `corvid build` does, and runs that.
- `library` and `bundle` together are refused: declare one. A `bundle` line in a project whose program imports no Python is a warning, and nothing is fetched.
- The build checks the bundle against the program by running the built program's own start check (`CORVID_PYTHON_CHECK=1`, which ends a built program after the check), so a module the bundle cannot serve stops the build, not the machine you copy it to.
- A security fix to Python reaches your program by building it again with a newer pinned version.

## Your project's own Python file

Write the path to import a Python file that belongs to your project:

```corvid skip
import python "./python/crunch" as crunch effects: pure:
    fn total(values: List<Int>) -> Int
```

A string that starts with `./` or `../` is a file, found from the folder of the Corvid file that names it. You may leave out `.py`. Any other string is an installed module, such as `numpy`. You do not set `PYTHONPATH`.

- `corvid check` refuses a file that is not there (`E0330`), and one outside the project (`E0344`). The project is the nearest folder with a `corvid.toml`, or the program's own folder when there is none.
- The file can import installed modules. It cannot import another Python file beside it yet: put both in one file, or install them as a package.
- Your file never replaces an installed module of the same name, and two files of one name in different folders stay apart.
- `corvid build --target web` and the Dockerfile that `corvid deploy` writes include the file.
- `corvid replay` works after the file is gone, because a replay runs no Python.

## When Python raises an exception

Declare the function to return `Result<T, String>`, and handle its exception like any other failure:

```corvid interp
import python "math" as numbers effects: pure:
    fn sqrt(value: Float) -> Result<Float, String>

agent main() -> String:
    return match numbers.sqrt(-1.0):
        Ok(root) -> root.to_string()
        Err(problem) -> "no root: " + problem
```

The `Err` holds the exception's name and message, such as `ValueError: ...`. A value the function returns is the `Ok`. The Python needs no change, with one exception: a dictionary with exactly one of the keys `ok` and `err` is read as the `Result` itself. If your own value has such a key, return it as `{"ok": value}`.

A missing module or function, a value of the wrong type, and `SystemExit` always stop the run, because they are faults and not answers.

## When to use it

- A numpy / scipy / sklearn calculation Corvid doesn't ship as
  stdlib.
- A trained model loaded via PyTorch or HuggingFace.
- An existing Python function you don't want to rewrite.

## Tool-declaration entry path (shipped today)

The host-side Rust glue calls into Python via PyO3;
the Corvid source declares the typed interface as a `tool` that
the host implementation wraps.

```corvid
effect py_call_effect:
    cost: $0.0001
    trust: model_only

tool score_features(features: List<Float>) -> Float uses py_call_effect

agent rank_one(features: List<Float>) -> Float uses py_call_effect:
    return score_features(features)
```

The host-side implementation of `score_features` loads the
Python module and invokes the function; the typechecker enforces
the effect row + cost ceiling at the Corvid layer.

## Type bridging (runtime contract)

The PyO3 bridge converts these types in both directions:

| Corvid | Python |
|---|---|
| `Int` | `int` |
| `Float` | `float` |
| `Bool` | `bool` |
| `Decimal` | `decimal.Decimal` |
| `String` | `str` |
| `List<T>` | `list` |
| `Nothing` | `None` |
| `Option<T>` | `Optional[T]` (None ↔ None) |
| `type` (a record) | `dict`, with a key for each field |
| `choice` | `dict`, such as `{"tag": "variant", "type": "Style", "variant": "Rye", "fields": []}`. An option with no data may be returned as its name, `"Rye"` |

A Python `dataclass` cannot be returned as a record yet: return `dataclasses.asdict(card)`. A record handed to Python is a `dict`, whatever the Python function's own annotation says.

A `Decimal` is Python's own exact number, both ways, wherever it is: the
value itself, a list's item, a map's value or a record's field.
`cost * 2` is exact, and a function may return a `decimal.Decimal` or its
text, but not an `int` or a `float`: write `Decimal(3)`. Two things to know:

- Compare it with a number, not with text: `cost == "12"` is false in
  Python, with no error. Write `cost == 12`.
- Do not mix it with a `float`: Python stops `cost * 1.05` with a
  `TypeError`. Write `cost * Decimal("1.05")`.

A function in `tools.py` receives a `Decimal` as its text.

A value of the wrong type stops the run with an error that names the
function. An exception stops it too, with Python's traceback, unless you
declare that the function can fail (below).

## Effect rows + the typechecker

A Python call carries the `py_call_effect` effect (or whichever
effect the host declares on the tool). If the Python code does
dangerous things (filesystem writes, network calls, money-moving
operations), the wrapping Corvid tool MUST declare the
corresponding effects on its own row — the FFI does not infer
them transitively. Mark the tool `dangerous` if the Python code
mutates state irreversibly, and the typechecker will refuse to
call it without a matching `approve` boundary (the existing
`approval.dangerous_call_requires_token` rule applies).

## Host execution

Direct imports run inside the host Python interpreter. The declared effect list is used by the Corvid checker and by the runtime's policy checks for recognized host calls. Use trusted Python code in this process.

## Shipping a Python tool with a Corvid service

Declare the return type in Corvid and register the implementation by name in the project's root `tools.py`. For a Corvid tool declared as `tool measure(value: String) -> Stats uses calculate`, where `Stats` has a field `largest: Int`, a synchronous implementation is:

```python
from math import gcd
from corvid_runtime import tool

@tool("measure")
def measure(value):
    return {"largest": gcd(18, int(value))}
```

`corvid build src/main.cor --target web` includes the root `tools.py`. Extract the archive and run `corvid serve src/main.cor` with a Python-enabled Corvid installation. Install any third-party Python packages on the destination host. The host owns the registered callable for the service lifetime. Each call exchanges values: a Python dictionary becomes a Corvid record after its fields have been checked. A mismatched field or a Python exception fails that request. The same server can handle another call afterward.

## Replay

Python calls are recorded by the same lineage path LLM calls
use. `corvid replay <trace>` serves the cached return values
without re-executing the Python — the replay-quarantine property
(no real provider call leaks out of a replay session) applies to
Python tool calls the same way it applies to LLM calls.

## Pointers to the registry contracts

| Property | Registry id | Class | Where |
|---|---|---|---|
| Dangerous Python tool requires approve | `approval.dangerous_call_requires_token` | Static | `crates/corvid-types/src/checker/` |
| Lexical-scope approve enforcement | `approval.token_lexical_only` | Static | `crates/corvid-types/src/checker/` |
| Effect rows propagate through call graph | `effect_row.body_completeness` | Static | `crates/corvid-types/src/effects.rs` |
| Replay quarantine for tool calls | `jobs.replayable_side_effects` | RuntimeChecked | shipped; cross-surface corpus at `crates/corvid-runtime/tests/replay_quarantine_corpus.rs` |
