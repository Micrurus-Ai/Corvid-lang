# A library calls Python

A program that imports Python now builds as a library with `corvid build --target cdylib`, once its `corvid.toml` says which Python it opens:

```toml
[python]
library = "found"     # or the path of one Python's shared library
```

```corvid skip
import python "./python/tally" as tally effects: pure:
    fn doubled(value: Int) -> Int

pub extern "c"
agent summary(value: Int) -> String:
    return "doubled " + tally.doubled(value).to_string()
```

The build puts everything the library needs beside the library file, because the host that loads it can be anywhere:

```text
target/release/
  libmain.dylib            the library
  corvid.toml              the project's
  libcorvid_python.dylib   the Python plugin
  python/tally.py          each of the project's own Python files
```

Copy the folder together. On its first call, the library reads which Python to open from the file `CORVID_CONFIG` names, else the `corvid.toml` beside it. It then checks, as a built program does when it starts, that the Python opens, each module imports and each file is the one it was built with. A failed check refuses that call and every later one, and the host reads why with `corvid_last_failure`, in the words `corvid run` refuses to start with. `CORVID_PYTHON_LIBRARY` and `CORVID_PYTHON_PLUGIN`, set where the host runs, override where the library looks.

A host that is itself a Python program shares its Python with the library when the library opens that same Python: declare the host's own shared library in `[python] library`. If the library would open another Python beside the host's, which can crash the host, the call is refused by name. That includes a `python3` built with Python inside its executable, as most Linux distributions build it.

Still refused, by name: a static library (`--target staticlib`), which has no file of its own to keep its Python beside. Build a `cdylib` instead.
