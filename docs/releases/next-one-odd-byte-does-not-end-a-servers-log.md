# One odd byte does not end a server's log

## Fixed

- **A built server goes on after a library or a program used from Python writes a line that is not UTF-8.** Until the server was started again, a Python function that wrote to `sys.stderr` failed its request with `500`, and nothing Python wrote there reached the log.
