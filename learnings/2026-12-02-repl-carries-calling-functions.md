# 2026-12-02: The REPL keeps helpers that call your declarations

A function you bind at the prompt is kept for later turns even when it calls a tool, prompt or agent:

```text
>>> agent greet(name: String) -> String:
...     return "hello " + name
>>> welcome = fn (name: String) -> greet(name) + "!"
>>> welcome("ada")
"hello ada!"
```

- Each later turn declares the function again, so every check that turn runs also covers the function's calls. If `greet` changes, or a tool the function calls becomes `dangerous`, the turn that uses the function shows the error in the function's own text.
- The function keeps the values it read when you made it: rebinding one of them later does not change what it does.
- `:locals` marks such a function "carried as its source".
- A function that calls a declaration and is not bound directly to a lambda, such as one inside a list, is still not kept. The REPL says why.
