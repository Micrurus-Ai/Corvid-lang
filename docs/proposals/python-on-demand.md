# Python on demand

**Status:** built, 2026-11-28. No grammar.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** the front of the [launch track](../backend-ai-roadmap.md#v020-the-launch-launch-track-decided-by-the-owner-2026-11-28). It blocks a first install on Ubuntu, found by the [first-hour audit](first-hour-audit-results.md).

## The problem

The `corvid` CLI is built with `pyo3` (the `python` feature of `corvid-runtime` and `corvid-driver`), so it links one specific Python shared library at build time: `libpython3.11.so.1.0` for the Bookworm-built Linux release. A machine without that exact library cannot start `corvid` at all, even for a program that never touches Python:
- stock Ubuntu 24.04 (Python 3.12);
- Ubuntu 22.04 (3.10);
- Fedora;
- any container without Python.

That is the first thing a newcomer on the most common Linux sees.

## The design

`corvid` starts with no Python. Python is loaded only when a program uses Python tools (`tools.py`), from whichever Python 3 the machine has:

- **A plugin:** the `pyo3` code moves into a shared library, `libcorvid_python`. It is built against Python's stable ABI (`abi3`) and linked to `libpython3.so`, the stable-ABI library every Python 3.8+ provides. The CLI no longer links Python.
- **Loading:** at the first Python tool call, the runtime loads the plugin with `libloading`, from beside the binary (`lib/` in the archive). The call crosses one narrow C boundary: tool name and JSON arguments in, JSON result or a typed error out. That is the shape the runtime already uses for tools.
- **No Python means a named refusal:** "this program calls Python tools from `tools.py`, and no Python 3 shared library was found. Install Python 3 (for example `apt install libpython3.12`)." It never fails at startup, and nothing that does not need Python is affected.
- **Single source of truth:** the tool registry (`@tool`, `_TOOL_IMPLS`, `invoke_tool`) and the marshalling stay as they are. Only where they are linked changes.

**Three tiers:**
- **Backend:** a server with no Python tools runs on any Linux image, including distroless ones without Python.
- **Frontend:** nothing changes.
- **AI:** an assistant's tool calls through Python tools keep every guarantee (effects, approval, replay), because the call path above the boundary is the same.

## The mechanism

**The plugin crate, `corvid-python` (cdylib).** It holds everything that touches `pyo3`:
- the JSON-to-Python conversion and back (`json_to_py`, `py_to_json`, `typed_python_result`);
- the traceback formatting;
- the `tools.py` import and registry read;
- the tool dispatch through `corvid_runtime.registry.invoke_tool`.

It exports three C functions:
- `corvid_python_abi()` returns the ABI version, so a stale plugin is refused by name.
- `corvid_python_request(json)` takes one JSON request and returns one JSON reply.
- `corvid_python_free(reply)` frees a reply.

The requests are:
- `{"op":"call","module","function","args","typed"}`, for an `import python` module call;
- `{"op":"load_tools","project_root","runtime_py"}`, which imports `tools.py` and replies with its tool names;
- `{"op":"invoke_tool","name","args"}`, which runs one tool.

A reply is `{"ok": value}`, or `{"error": {"module","function","traceback"}}`, which the host turns into the same `PythonFailed` and `ToolFailed` errors it raises today. The plugin keeps the loaded tool callables, so the host holds only names.

**The host loader, in `corvid-runtime` (no `pyo3`).** On the first Python call:
1. On Linux and macOS, it opens Python's shared library with global symbol visibility (`RTLD_GLOBAL`). It looks in this order: `CORVID_PYTHON_LIBRARY`, then the library `python3` itself reports (`sysconfig`'s `LIBDIR` and `LDLIBRARY`), then the usual `libpython3.N` names. It then opens the plugin, whose `Py*` symbols resolve against that library. The plugin uses only the stable ABI (`abi3-py38`), so any Python 3.8 or newer serves it.
2. On Windows, the plugin links `python3.dll`, the stable-ABI library every Python 3 installs, which the loader finds on `PATH`.
3. It finds the plugin through `CORVID_PYTHON_PLUGIN`, then beside the binary's `lib/` directory (the archive layout), then beside the binary itself (the cargo target directory).

Policy stays on the host. `PythonSandboxProfile`'s effect check runs before any request is sent, so a refused call never reaches Python.

**Packaging.** The release builds and stages `corvid_python` in the archive's `lib/`, beside the runtime static library. The macOS dependency check, which today reads the `corvid` binary, reads the plugin instead. `ci.yml` and the gate build the plugin before the tests that run Python tools.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Bundle `libpython3.11` and its standard library in the archive | About 30 MB on every install, for a feature most programs do not use, and a second Python a security update must reach. |
| Build one archive per Python version | Users would have to pick an archive by their Python, and every release would multiply. |
| Ship the CLI without Python support | Removes a working feature (Python tools) instead of fixing how it loads. |
| Tell Ubuntu users to add a third-party package archive for Python 3.11 | Makes a first install depend on a third-party repository, and still links one version. |

## Slices

- [x] PY-1. Move the `pyo3` code into `libcorvid_python` (stable ABI), loaded on the first Python tool call. A missing Python is refused by name at that call. The CLI no longer links Python.
- [x] PY-2. A release check on stock Ubuntu 22.04 and 24.04 with no Python installed: install, doctor, `corvid new`, `corvid run`. A second check with Python 3.12 runs `corvid new --with-python-tools`.
- [x] PY-3. `corvid doctor` reports whether Python tools can load, through the same lookup the runtime uses.

## Found after shipping (2026-11-29)

Every Python call runs on one long-lived thread, `corvid-python`. Python keeps state per calling thread and, from 3.14, tears it down in a thread-exit destructor, which crashed short-lived callers when they exited. A test calls Python from eight threads and checks every call ran on the same Python thread.

## Non-scope

- Choosing among several installed Pythons. The first `libpython3` found is used, and `CORVID_PYTHON_LIBRARY` overrides it.
