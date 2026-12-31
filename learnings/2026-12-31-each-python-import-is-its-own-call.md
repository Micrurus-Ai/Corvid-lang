# Each Python import is its own call

Two Corvid files in different folders can each write `import python "./helper"`, and each runs the `helper.py` beside it. One module can also be imported twice in a program with different return types or effects. Before, such a program could run one import's function for the other.

Where two imports read alike and differ, a trace and an approval name each by its import: `python:./helper.total as helper in lib/second.cor`. All other calls keep the short name.

An installed module under nested folders with no `__init__.py`, as `google.cloud` packages are, no longer stops the program at its start.

A built program now refuses to start without a module it imports and never calls, as `corvid run` does.

[Who is affected](../docs/releases/next-each-python-import-is-its-own-call.md)
