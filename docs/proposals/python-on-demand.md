# Python on demand

**Status:** proposal, 2026-11-28. No grammar.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** the front of the [launch track](../backend-ai-roadmap.md#launch-track-decided-by-the-owner-2026-11-28). It blocks a first install on Ubuntu, found by the [first-hour audit](first-hour-audit-results.md).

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

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Bundle `libpython3.11` and its standard library in the archive | About 30 MB on every install, for a feature most programs do not use, and a second Python a security update must reach. |
| Build one archive per Python version | Users would have to pick an archive by their Python, and every release would multiply. |
| Ship the CLI without Python support | Removes a working feature (Python tools) instead of fixing how it loads. |
| Tell Ubuntu users to add a third-party package archive for Python 3.11 | Makes a first install depend on a third-party repository, and still links one version. |

## Slices

- [ ] PY-1. Move the `pyo3` code into `libcorvid_python` (stable ABI), loaded on the first Python tool call. A missing Python is refused by name at that call. The CLI no longer links Python.
- [ ] PY-2. A release check on stock Ubuntu 22.04 and 24.04 with no Python installed: install, doctor, `corvid new`, `corvid run`. A second check with Python 3.12 runs `corvid new --with-python-tools`.
- [ ] PY-3. `corvid doctor` reports whether Python tools can load, through the same lookup the runtime uses.

## Non-scope

- Choosing among several installed Pythons. The first `libpython3` found is used, and `CORVID_PYTHON_LIBRARY` overrides it.
