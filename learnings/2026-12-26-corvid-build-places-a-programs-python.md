# A built program's Python is declared in `corvid.toml`

A built program cannot call Python yet: `corvid build` still refuses `import python`, naming the module. What it will need when it can is in place.

`corvid.toml` gains a `[python]` section with one key, `library`:

```toml
[python]
library = "found"          # the first Python 3 found where the program starts, as `corvid run` finds it
# or
library = "/opt/python3.12/lib/libpython3.12.so.1.0"
```

- A build of a program that imports Python will stop without it: "Python library required", naming both values. Which Python runs decides which code and packages run on a machine the author may never see, so Corvid never picks one for a built program.
- `corvid run`, `corvid serve` and `corvid test` do not ask for it and print nothing new. They use the Python on your machine.
- An unknown key under `[python]`, such as `libary`, makes `corvid.toml` unreadable, as an unknown key under `[models]` or `[jobs]` does.

When the build can call Python, it puts the program's Python beside the binary, so the folder runs wherever it is copied: each of your Python files at its path from the project (`target/bin/python/forecast.py`), and Corvid's Python plugin in `target/lib/`, where the program and a built server's route runner in `target/bin/` both look. The binary records each file's SHA-256, and a file changed after the build stops the program at start: "`python/forecast.py` changed after this program was built; build it again". The build prints what the machine needs: the Python declared, the plugin, each installed module, and each file with its checksum.

A program that declares a Python function and never calls it no longer stops with an internal compiler error. It used to fail whenever the program was compiled to run.

See [which Python a built program uses](../docs/guides/ffi-python.md#which-python-a-built-program-uses).
