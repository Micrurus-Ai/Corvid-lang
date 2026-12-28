# 2026-12-28: a built server says it is preparing Python, and refuses a changed file at once

A built server of a program that calls Python checks and starts Python before it listens, which can take seconds. It now says so first, on its error stream:

```text
corvid: preparing Python for this program's calls; the server listens once it is ready
```

A Python file changed after the build is now refused before Python is opened, so the refusal comes at once:

```text
error: ... cannot start: `python/counter.py` changed after this program was built; build it again
```

It used to come after 2 to 7 silent seconds. When both a file and this machine's Python are wrong, the changed file is now named first. Build the program again, then fix Python.

`corvid serve` records no checksum for a file, so there only a missing or unreadable file is refused sooner.
