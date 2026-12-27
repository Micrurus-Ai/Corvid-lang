# A library calls Python

**Status:** building. Closes readiness item 368.

## What is wrong

A program, a server and a job runner built from a program that imports Python call it in native code. A library cannot: `corvid build --target cdylib` refuses it by name ("a library that imports Python"). A library's host calls its exported agents with no start of the program's own, so nothing checked Python before the first call, and nothing said where a library finds its Python files, its plugin or which Python to open.

A team that ships Corvid as a library to a host written in C, Rust, Go or another language therefore cannot use Python from it, though the same program runs under `corvid run`.

## The design, in a realistic program

```corvid
import python "statistics" as stats effects: unsafe

pub extern "c"
agent spread(values: List<Float>) -> Float:
    return stats.pstdev(values)
```

```toml
# corvid.toml
[python]
library = "found"
```

`corvid build src/main.cor --target=cdylib` now builds it, and lays it out so it runs wherever the folder is copied:

```text
target/release/
  libmain.dylib            the library
  corvid.toml              the project's, as a built program carries it
  libcorvid_python.dylib   the Python plugin, beside the library
  python/forecast.py       each of the project's own Python files
```

A host loads `libmain.dylib` and calls `spread`. On the first call the library:

1. installs the program's Python calls, with each project file found beside the library;
2. reads which Python to open: from the file `CORVID_CONFIG` names, else the `corvid.toml` beside the library. The program follows the same order, using the file beside its binary. `CORVID_PYTHON_LIBRARY`, set where the host runs, still overrides both;
3. runs the start check every built program runs (`check_python_at_start`): the Python opens, each module imports, and each file holds the checksum the build recorded.

If any of these fails, that call returns the check's words to the host through `corvid_last_failure`, and so does every later call. The refusal names the program: "error: src/main.cor cannot start: …". This is the same text a built program prints when it refuses to start.

## The decisions

- **Where the plugin is looked for.** Inside a library, only at `CORVID_PYTHON_PLUGIN`, then beside the library. A library is loaded into a host whose executable can be anywhere (`/usr/bin/python3`, a game engine), so looking next to the host's executable, as a program does, would find a plugin that does not belong to the library, or none. A plugin missing from beside the library is a refusal that names where it was looked for, never a plugin found by chance.
- **Which Python.** The library takes the program's order: the file its host names, else the configuration carried beside it. The library already reads the `corvid.toml` beside it to know which backend each imported model runs on, so this file is not new. The build refuses a program with no `[python] library` line, so a library always carries one: nothing is picked for it.
- **When it checks.** On the first call, inside the runtime start each call already passes through (`build_embedded_corvid_runtime`). This is where a library refuses a model catalog it cannot read. A library has no start of its own to check in, and checking on every call would cost a module import each time.
- **A host that runs Python already.** A Python program loading the library (the generated Python client, or `ctypes`) has a Python running in its process. Before the library opens its own, it reads where that Python's `Py_IsInitialized` is. If the library the plugin then opens is that same image, the two share it. If it is another one, the call is refused by name ("it is a library loaded by a program that runs another Python already"), because a second Python beside the host's can crash the host. While building this, a Python 3.12 host and a library that opened Python 3.14 beside it gave a right answer, but only by luck. On Windows every Python loads the one `python3.dll` the plugin links, so the two are always the same.
- **One placement.** The build places the files from the projection the library embeds (`python_calls_json`), as it does for a program, and checks the copies by the start check's own rule. Only the folder differs: beside the library, not `bin/` and `lib/`.

## Alternatives considered

- **Embed the `[python] library` line in the library at build time.** This would be a second copy of a setting a program reads from its configuration file. A deployment could not change which Python a library opens without rebuilding it, while it can for a program. Rejected.
- **Make the host name a configuration, and refuse otherwise.** This is safe, but it asks every host to set `CORVID_CONFIG` for a choice the author already wrote down. The library carries the author's file, so the choice is still the author's.
- **Look for the plugin in the host's `../lib/` as well.** Rejected for the reason above: what is beside the host is not the library's.

## The three tiers

- **Backend:** a library calls the same Python modules, under the same checks, as a built program and `corvid run`.
- **Interface:** none. A library has no pages.
- **AI:** an assistant that reaches the application through a host calls the same typed agents. Their Python is checked before the first call, so a missing module is a typed refusal the host can show, not a crash.

## Interpreter and native code

A library is a native target only. The proof runs one program both ways and compares the answers. `corvid run` calls the agent on the interpreter, and a host loads the built library and calls the same agent with the same arguments.

## Stability

Nothing that built before changes. A library that imports Python was refused before, and builds now. No message a working program prints changes.

## Out of scope, filed

- **A host whose Python is built into its executable** (as most Linux distributions build `python3`) has no shared library for a library to open. Opening one would put a second Python in the process, so that call is refused by name (see the decision above). Using the Python in the host's own executable is filed as item 398.
- **A library's job worker and a warm Python host** belong to a built server, not a library.

## Slices

1. This one: the build places Python beside a library, the runtime installs and checks it on the first call, and the plugin is found beside the library. Held by `a_library_calls_python`:
   - a host calls a library agent that calls Python and gets the interpreter's answer;
   - a missing module refuses the call in the start check's words;
   - a missing plugin refuses it, naming the library's folder;
   - a static library is refused by name;
   - a `python3` host shares its own Python, or is refused by name when its Python is built into its executable.
