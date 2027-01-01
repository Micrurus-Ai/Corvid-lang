# A build waits for the program it replaces

The Windows run of the command line's tests failed once on main: a test kills a built server in the middle of a request and builds it again, and the request's runner still held `main-routes.exe`. Windows does not let a running program's file be replaced, and the author was told so by the linker.

Both places a build writes a program, the linked binary and the copied server, make way for it just before they write (`replaced_program.rs`): the old file is removed, waiting up to ten seconds on Windows while it is held, and the message names the program and says to stop it. Elsewhere removing the name is enough, and the running program keeps its file. Writing over it was refused, so a server could not be built beside the one that ran.

**Tested.** On Linux: a program replaced while it runs; the wait and the two messages with a stand-in for Windows's answer; a build over a build, and one that cannot link, which leaves the last program. **Not tested:** Windows itself, which the scheduled run of the command line's tests covers.

**Found by the same run on Windows:** a server built there ended with a compiler warning about a line of Corvid's own, `variable does not need to be mutable`. The test that holds a built server to none asks Cargo for plain text since #1814, and saw it at once. The line is one only Unix changes, and is marked so.
