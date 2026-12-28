# 2026-12-28: a built server's Python start says what it does, and refuses a changed file first

Readiness items 744 and 748, found by an AI tester on the nightly of 2026-12-28.

**What changed.**
- **744.** A built server whose program calls Python now prints one line, `PREPARING_PYTHON` in `build/server_render.rs`, before it runs the Python check and starts its Python host. Both start a runner before the server listens. A program without Python prints nothing new.
- **748.** The Python start check (`corvid_runtime::python_start_check`) compared each project file's checksum after opening Python's shared library. That comparison needs no Python, so it now runs first, and a changed file is refused at once. This is pc's file; pc agreed to the change and asked that the proposal's step list (`docs/proposals/python-in-a-built-program.md`) be kept alike, and it is.

**What a person sees, in pc's words.**
- Each refusal says what it said before; only when it comes has changed.
- When both a file and Python are wrong, the file is now named first. That is a different first message for that case.
- `corvid serve` records no checksum (`python_calls.rs` sets `sha256` to `None`), so there only a missing or unreadable file is refused sooner, not a changed one.

**Three tiers.** This is backend start-up only. The start line goes to the server's error stream, through the same `say!` redaction as every other line.

**Tested.**
- New: `crates/corvid-cli/tests/a_built_server_s_python_start_says_what_it_does.rs`.
  - One test builds a Python-calling server, asks it a request, and checks that the line appears once.
  - The other changes the placed `counter.py`, points `CORVID_PYTHON_LIBRARY` at nothing, and expects the changed file to be named.
  - Each fails without its fix. With the old order, the refusal named the missing Python; without the line, it never appears.
- Passed: the four other CLI files that run a built server calling Python, `python_plugin` (8), runtime lib's Python tests (32), and driver lib (378).

**Not tested.** The test doesn't measure how long a refusal takes. It holds the order: the changed file is named while Python cannot open at all.

**Not done here.** 746, a built server listing its routes as `corvid serve` does, is the next PR. Desktop agreed to lifting `corvid serve`'s list into one shared function.
