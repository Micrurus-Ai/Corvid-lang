# The Python and building guides say what runs

Five AI testers built an application each on the nightly of 1 January, from the public pages alone. These pages told them something untrue, or left out what they needed:

- The Python guide said a library (`--target cdylib`) refuses a program that imports Python. It calls it; only a static library refuses.
- The same guide said a Python `dataclass` may be returned as a record. It is refused; a `dict` is read. The table now shows what a `choice` looks like in Python, and that an `int` is not read as a `Decimal`.
- The building chapter's list for another machine left out `target/lib/`, without which a server that calls Python does not start.
- What works today said the starter board cannot be built. A test builds it as a server on every change.
- The Approve chapter said a built program is not shown the risk its policy declares, which it is; and that there is nothing at run time, one line above the section about the approval a person gives at run time.
- The errors chapter showed `@status` on a `type` only. Two testers wrote its bars under a `choice`, where they are refused.

What the round left is filed as readiness items 1227 to 1251.

**Tested.** On Linux: every example of the book compiles, and the check of the documentation against the command line. Each page was compared with the code or with a test that holds what it says. **Not tested:** copying a built server to another machine, which a tester did.
