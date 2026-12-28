# A built program has the same stack on Windows, and a stopped program says so

This page is the record the next release's notes copy under "What was fixed". It is not a release's notes by itself.

## What was fixed

### On Windows, a built program has the stack it has on Linux and macOS

A program made by `corvid build` on Windows now has 8 MB of stack for its main thread, as a built program has on Linux and macOS. Before, it had the 1 MB a Windows program is given when its build does not ask.

On Windows, with the runtime the tests build, a built server answered every table write `500`, and `corvid run` of a program that wrote a table ended with nothing printed: the write needed more than 1 MB, and Windows ended the program. Reads were answered. A function that calls itself deeply also ran out sooner on Windows than elsewhere.

**What to do.** Build the program again with this release. Nothing in the program changes.

**Not covered yet.** A library built with `--target=cdylib` runs on its host's threads, with the stack the host gave them, on every platform; and a program on Linux or macOS started with a lowered stack limit (`ulimit -s`) has that smaller stack. A deep enough call there still ends the program, and it is now said to have been stopped. Giving native code a stack of a stated size everywhere is planned.

### A program the operating system stops is said to have been stopped

A program whose stack runs out, or that is killed, is ended by the operating system and writes nothing itself. What started it now says how it ended.

| | Before | Now |
| --- | --- | --- |
| `corvid run` of such a program, on native code | nothing printed | `error: the program was stopped by Windows: its stack ran out (status 0xC00000FD)`; on Linux and macOS, `error: the program was stopped by the operating system: its stack ran out, or it used memory it does not have (signal 11, SIGSEGV)` |
| the `corvid.server.failure` line of a built server, for a handler that wrote nothing | `"error":""` | `"error":"the program was stopped by Windows: its stack ran out (status 0xC00000FD); it wrote nothing to standard error"`, or, for a handler that ended by itself, `"the program ended with exit code 1 and wrote nothing to standard error"` |

The exit status of `corvid run` and the answer a caller gets (`500`, `handler_failed`) are unchanged. A handler that wrote to standard error is logged with what it wrote, as before.
