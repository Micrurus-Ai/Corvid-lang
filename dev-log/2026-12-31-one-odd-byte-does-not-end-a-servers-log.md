# One odd byte does not end a server's log

## What it is

A built server keeps one process for Python and passes what that process writes to its error stream to the server's log, line by line. The reader stopped at the first line that was not UTF-8. The automated review of #1534 found it.

A C library, or a program Python starts, can write such a line. The server then closed its end of the stream. From then on, nothing Python wrote reached the log, and a Python function that wrote to `sys.stderr` failed: its request was answered `500`, until the server was started again.

The process that watches live rows was read by a copy of the same loop. It writes only UTF-8 itself. An odd line would have made the server say that the listener stopped, and close every open live socket.

## Decision

One reader, `each_line`, for both. It reads to the end of the line whatever the bytes are, and shows a byte that is no text as `�`.

## Tested

- `what_python_prints_reaches_the_servers_output`: a Python function writes a line that is not UTF-8 straight to the stream, then prints a warning to `sys.stderr`. Both servers answer and log the warning. On the code before, the built server answers that request `500` and logs no warning.
- The tests of a built server that keeps Python between requests, and of its live rows, and the driver's tests of what it generates (53).

## Tried on Windows afterwards

The interop session ran the old code as a built server on Windows with Python 3.14, once for each case. What a function prints to `sys.stderr` or logs arrives as UTF-8, so it does not cause this. A second Python started with `subprocess.run` that prints "é" to its own error stream does: that line and every later one from Python were lost. Later requests were answered `200` there, where Linux answered `500`. The test file passes on Windows.

## Not tested

- An odd line from the live rows' process. No test makes it write one.
