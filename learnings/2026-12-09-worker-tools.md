# 2026-12-09: background jobs can call your tools

`corvid jobs run` and `corvid schedule run` load a program's own tools the way `corvid serve` does:

```sh
cargo build -p my-tools --release      # a #[tool] crate with crate-type = ["cdylib"]
corvid jobs run --source app.cor --with-tools-cdylib target/release/libmy_tools.dylib
```

A `tools.py` beside the program is loaded without a flag. Before this, every job that called one of the program's own tools failed at the call.

The worker names at start any declared tool the library does not export. A job that calls a tool nothing implements fails with a message saying what to do:

```
no handler registered for tool `lookup_order`: start `corvid jobs run` with `--with-tools-cdylib <library>` whose `__corvid_tool_lookup_order` implements it, or implement it in `tools.py` beside the program
```

The same flag works with `[jobs] run = "native"`. Each compiled job loads the library and finds its tools there, so one cdylib serves both tiers. A native worker for a program that calls its own tools refuses to start without the flag, naming the tools.

A program whose actions take a `Caller` can now choose `[jobs] run = "native"` too. Its other agents run as compiled code, and its actions keep running through the action path, which checks `requires`.
