# 2026-12-03: Keep a list or record of functions in the REPL

A list, record or option of functions you write at the prompt is now kept for later turns, even when the functions call your agents, tools or prompts:

```text
>>> both = [fn (name: String) -> greet(name), fn (name: String) -> greet(name) + "!"]
>>> handlers = Handlers(fn (name: String) -> greet(name), 2)
```

Each later turn builds it again, so its calls are checked like any other. A list made by calling a function is still not kept; write it at the prompt instead.
