# A built program's table write no longer depends on the stack it was started with

A built program or built library does the runtime's work on a stack of its own: 8 MB, the same on Linux, macOS and Windows. This covers table writes, model calls and tools. Before, that work ran on the caller's stack, so a program started under `ulimit -s 1024`, or a library called from a host thread with a small stack, could be stopped by the system halfway through a table write, having written nothing.

The program's own code still runs on the stack it was started with. A built program has 8 MB there on every system. A host thread that calls a built library needs a few hundred kilobytes for the call itself: 256 KB was measured to be enough for a table write.
