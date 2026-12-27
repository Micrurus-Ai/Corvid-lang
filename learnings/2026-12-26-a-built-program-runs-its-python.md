# A built program and a built server call Python

A program that imports Python builds with `corvid build`, and a server with `corvid build --target=server`, once its `corvid.toml` says which Python a built program opens:

```toml
[python]
library = "found"     # or the path of one Python's shared library
```

```corvid skip
import python "./python/forecast" as forecast effects: pure:
    fn next_week(sales: List<Float>) -> Result<Plan, String>

import python "statistics" as stats effects: pure:
    fn median(values: List<Float>) -> Float
```

The built program answers as `corvid run` does, and a built server's route answers as `corvid serve` does:

- the same value, with the same typed decode of Python's answer;
- the same `Err` when a function declared `Result<T, String>` raises, holding Python's one line (`ValueError: …`); a route answers it with 422 on both servers;
- the same refusal to start when Python, the plugin or a module is missing, in the same words, before any work and before a server listens;
- the same `tool_call` and `tool_result` events in the trace, and a recording that replays with Python and the project's files gone.

`corvid build` puts the project's `.py` files beside the binary (`target/bin/python/forecast.py`), with each file's SHA-256 built in, and the plugin in `target/lib/`, then prints what the machine that runs it needs. Copy `target/bin` and `target/lib` together. A file changed after the build stops the program at start: build it again.

A declared path is the one Python both engines open. A relative path is read from the folder of the `corvid.toml` the program runs with, which for a built program is `bin/`. A library that does not open stops the program, naming the path. `CORVID_PYTHON_LIBRARY`, set where the program runs, overrides the line.

`corvid run --target native` needs the line too and places the same files beside its cached binary. `corvid run` without `--target` runs a program without the line on the interpreter, and says why.

Still refused, by name: a library build (`--target=cdylib`, `--target=staticlib`), a call whose effects need approval (it runs on the interpreter until approval of a Python call moves into the runtime), and `--target=wasm`.

A built server runs each request in its own process, so each request that calls Python starts Python and imports its modules. The dev-log entry of 2026-12-26 gives the measured cost.
