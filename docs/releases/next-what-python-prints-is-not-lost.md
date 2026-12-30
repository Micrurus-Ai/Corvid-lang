# What Python prints is not lost

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**What a Python function prints now reaches the program's output when that output is a pipe or a file.** Under `corvid run` on the interpreter, `corvid serve` and in built programs and servers, a `print()` was shown only on a terminal. Sent to a log file or another program, it was lost, unless the function printed with `flush=True`.

**Who is affected:** any program that calls Python and prints there. Its output now has lines it did not have. A program whose standard output another program reads should print from Python to `sys.stderr` instead.
