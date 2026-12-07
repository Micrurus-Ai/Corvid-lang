### The first-hour steps on the release candidate, on clean Linux and on Windows

**Why.** The owner wants to launch. The honest gap was that nobody had installed the build that would be announced, and Windows had never had a first-hour run. A release run that publishes nothing keeps its archives, so those were unpacked and walked through today: run 6 in the [audit results](../docs/proposals/first-hour-audit-results.md).

**What it showed.** On a fresh `ubuntu:24.04` container and on a Windows Server machine, neither with a C compiler, a key or a model, every step worked: doctor, the first project and its AI step, tests, traces, a changed question, the web starter served over HTTP, the tour, and the refusals. The first `corvid run` works on both only because of last night's fallback to the interpreter; before it, a newcomer without a compiler, which is most of them, got a linker error on either system.

**Found.**

- `corvid --version` says `0.0.1`, and the release workflow refuses a tag that disagrees with the package version, so `v0.2.0` cannot be tagged until the workspace version is `0.2.0`. That is its own change.
- On Windows `corvid doctor` told the reader to `sudo apt install libpython3.12t64`. The hint now names the system it is printed on.
- The no-compiler note was as long as the install instructions and printed on every run. It is one short line that points at `corvid doctor`.

**Not covered.** The installer scripts, which fetch only a published release; the editor step; and macOS, where the release build's own install-and-run check is the only evidence while the Mac session is off.
