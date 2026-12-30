# A slow server start says what it is doing

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Changed

**A built server that is slow to start says which step it is on.** After three seconds without listening, and every ten seconds after, it prints `corvid: still starting, <n> s in: <step>`, such as `checking its settings and tables`. Before, a slow start printed nothing until it listened, which read as a server that hung.

**Who is affected:** anyone who reads a built server's log as it starts. A start under three seconds prints nothing new.

**What to do:** nothing.
