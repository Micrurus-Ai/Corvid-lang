# Python's `print()` works in a built server

A Python function that prints now works the same in a server built with `corvid build --target=server` as under `corvid serve`:

```python
# python/talker.py
import sys


def greet(name):
    print("hello from python, " + name)
    print("a warning from python", file=sys.stderr)
    return 7
```

What it prints goes to the server's standard output, and what it writes to `sys.stderr` goes to the server's error stream, on both servers. Before, a built server answered such a request with `500`, because the function's `print()` failed.
