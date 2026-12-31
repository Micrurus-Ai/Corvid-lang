# A built program says when Python it imports is missing

This page is the record the next release's notes copy: "Changed" under "What changed meaning", the rest under "What breaks next". It is not a release's notes by itself.

## Changed

A built program that imports a Python module, only calculates and never calls that module, now checks its Python as it starts. When something is missing it prints a warning on its error stream, and then runs as before:

```text
warning: main.cor imports Python that is not ready on this machine: this program calls Python, and the Python it uses (3.12.3, /usr/lib/x86_64-linux-gnu/libpython3.12.so.1.0) has no module `numpy`, which the program imports. Install it for that Python, for example: `python3.12 -m pip install numpy`. A package's name can differ from its module's. Nothing this program runs calls that Python, so it runs. A release on or after 2027-06-30 will refuse to start it: make the Python ready, or remove the import.
```

Before, such a program said nothing, while the interpreter refused to start the same source.

## What breaks next

A release on or after 2027-06-30 will refuse to start the program, as the interpreter does now and as every built program that calls Python does.

## What to do

Install what the warning names, or remove the import. The program's answer, its output and its exit status are unchanged.

## Changed: `CORVID_PYTHON_CHECK=1`

With this variable set, every built program that imports Python now ends after its check, and runs none of its own code. A program that calls none of its Python used to ignore the variable and run.

When something is missing, a program that calls Python refuses with status 1. One that does not call it warns and ends with status 0, until the release that refuses it. A replay checks nothing.

The check no longer leaves a trace in the traces folder of a program that calls its Python.

`corvid build` with `[python] bundle` asks this check of the program it built, and now shows the warning. That build will be refused in the same release as the program.
