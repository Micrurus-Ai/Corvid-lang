# A program that calls Python is checked before it starts

`corvid run` and `corvid serve` now check, before a program does any work, that the machine has what its Python calls need:

- Python's shared library;
- Corvid's Python plugin, of this version;
- each installed module the program imports;
- each of the program's own Python files, and each module they import at their top level.

When one is missing, the program refuses to start and says what is missing and how to install it:

```text
error: main.cor cannot start: this program calls Python, and the Python it uses (3.12.3, /usr/lib/x86_64-linux-gnu/libpython3.12.so.1.0) has no module `numpy`, which `/srv/bakery/python/forecast.py` imports. Install it for that Python, for example: `python3.12 -m pip install numpy`. A package's name can differ from its module's
```

Before, a server started and failed the first request that called Python. The check runs none of the modules' code. An import inside `try` or `if` in your own file is left out, because the file has its own fallback there. `corvid replay` is not checked: a recording replays without Python.

A Python fault inside `try ... else` (a function that is not there, or an exception the declared type cannot hold) is caught as a failed call, as before:

```corvid
import python "math" as m effects: pure:
    fn isqrt(n: Int) -> Int

agent main() -> Int:
    return try m.isqrt(-1) else -7
```

prints `-7`. A built program will treat it the same way when it can call Python.

Corvid's Python plugin is now version 4. A `corvid` and a plugin from different releases are refused by name, with the command that brings them together.

Calling Python from a built program (`corvid build`) is still refused; it is being built.
