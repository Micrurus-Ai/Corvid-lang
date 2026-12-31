# A function missing from a Python file is seen at `corvid check`

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**`corvid check` warns about a function that is not in your own Python file you import it from** (`W0216`), and suggests the name you may have meant:

```text
`python/sales.py` has nothing named `forcast`, so a call to it fails when it runs
Help: did you mean `forecast`? The name after `fn` is the Python function's own
```

The mistake was first seen when the call ran. The file is read and not run, so the check needs no Python. A file that makes names while it runs, and installed modules, are not judged.

**What to do:** nothing. It is a warning, and a program that compiled still compiles.
