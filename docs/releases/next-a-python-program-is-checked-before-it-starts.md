# A program that calls Python refuses to start without what it needs

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A program that imports Python is now checked before it does any work, by `corvid serve` and by `corvid run` (and `corvid act`) on the interpreter. The check looks for:

1. Python's shared library;
2. Corvid's Python plugin, of this version;
3. each installed module the program imports;
4. each of the program's own Python files, and each module those files import at their top level.

Before, all of this was found out at the first call to Python. A server started, listened, and failed the first request that called Python. Now the server never listens, and says what is missing:

```text
error: main.cor cannot start: this program calls Python, and the Python it uses (3.12.3, /usr/lib/x86_64-linux-gnu/libpython3.12.so.1.0) has no module `numpy`, which `/srv/bakery/python/forecast.py` imports. Install it for that Python, for example: `python3.12 -m pip install numpy`. A package's name can differ from its module's
```

A missing Python and a missing or mismatched plugin are refused in the words the first call used to use.

The check runs none of the modules' code. An import inside `try` or `if` in your own Python file is not looked for, because the file has its own fallback there.

## Who is affected

A program that imports Python and runs on a machine missing one of the four. Such a program could not answer a request that called Python before either; now it refuses to start instead of failing that request.

A server whose routes that call Python are never requested on that machine also refuses to start now. Install what it names, or take the import out.

A replay (`corvid replay`) runs no Python and is not checked, so a recording still replays on a machine without Python.

## What to do

Install what the message names, for the Python it names. If the plugin is missing, install Corvid again, or set `CORVID_PYTHON_PLUGIN` to the plugin's path.

## The plugin is version 4

The plugin learned the question the check asks, so its version went from 3 to 4. A `corvid` and a plugin from different releases are refused by name, with the command that brings them together, as before.
