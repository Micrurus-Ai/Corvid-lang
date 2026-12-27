# A built program and a built server call Python

This page is the record the next release's notes copy under its own heading. It is not a release's notes by itself.

## What changed

`corvid build` and `corvid build --target=server` build a program that imports Python. Until now they refused it ("native Python FFI is not implemented yet"). The built program calls the same functions through the same runtime as `corvid run` and `corvid serve`: the same answers, the same `Err` when a function declared `Result<T, String>` raises, the same refusal to start when Python or a module is missing, and the same `tool_call` and `tool_result` events in the trace. A recording replays with Python and the project's files gone, on either engine.

A program that imports Python declares which Python a built program opens, in `corvid.toml`:

```toml
[python]
library = "found"     # or the path of one Python's shared library
```

`corvid build` places the project's own `.py` files beside the binary, with their checksums built in, and Corvid's Python plugin in the build's `lib/`, then prints what the machine that runs it needs.

A declared path is now the Python both engines open. Before, the runtime read only `CORVID_PYTHON_LIBRARY`, which still overrides the line.

## Who is affected

- A program whose `corvid.toml` names a Python library by path: `corvid run` and `corvid serve` now open that library, and refuse to start, naming it, when it does not open. Before, they used the first Python found and ignored the line.
- A program that imports Python and declares `[python] library`: `corvid run` without `--target` now runs it as native code, as it runs every program native code can build. Without the line it stays on the interpreter and says why.

## What stays refused

A library build (`--target=cdylib`, `--target=staticlib`), a Python call whose effects need approval, and `--target=wasm`. Each refusal names what it refuses.

## What to do

Nothing, for a program that did not name a Python library. To build one that imports Python, add the `[python] library` line, build, and copy `target/` with its `bin/` and `lib/` folders together.
