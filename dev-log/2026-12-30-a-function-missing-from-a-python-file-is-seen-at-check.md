# A function missing from a Python file is seen at `corvid check`

Readiness 1185, from the third round of testers. A program could import `forcast` from its own `python/sales.py`, which defines `forecast`, and `corvid check` said nothing. The first call stopped with Python's `AttributeError`.

## What changed

Warning `W0216` at the function's name in the import: "`python/sales.py` has nothing named `forcast`, so a call to it fails when it runs", with "did you mean `forecast`?" when a function of the file is within two letters. It covers the program's file and the modules it imports.

## Decisions

- **A warning, not an error.** Python can make a name while it runs, and the compiler reads the file without running it.
- **It speaks only when the text is enough.** A name that appears anywhere in the file is taken to be there, and a file that takes everything from another module, or uses `globals`, `setattr`, `__getattr__` and the like, is not judged. So a mistake can go unseen (a name that appears only in a comment), and a correct program is not warned about.
- **Installed modules are not looked at.** The machine that checks a program need not have them.
- **The file is not parsed with Python's own parser,** which would make `corvid check` need Python.
