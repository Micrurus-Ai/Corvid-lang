### The Windows install took nine minutes because of a progress bar

**Found.** The first-hour runs against the `0.2.0` builds installed on Linux in about thirty seconds and on Windows in about nine minutes, from the same machine over the same link. I first recorded it as a slow link and no progress shown. The two numbers side by side say otherwise.

**Cause.** `install.ps1` downloaded the 228 MB archive with `Invoke-WebRequest`, and Windows PowerShell redraws its progress bar for every chunk it receives. On a large file the drawing costs far more than the download.

**Fix.** The installer asks for the archive's size, prints it ("228 MB to download"), and downloads with the progress bar off. On the machine that took 510 seconds it now takes 17. The README pipes the installer from `main`, so this reaches people without a new release.

**Also.** With a C compiler present, a first `corvid run` links the program against the runtime and printed nothing for about ten seconds. A build that takes more than a second and a half now says so in one line, and says that later runs reuse it. A cached binary says nothing, and neither does a link that fails at once for want of a compiler, so the note never precedes the fallback to the interpreter.

**Proof.** The installer timed here before and after against `v0.2.0` (510 s, then 17 s, the same archive). `quick_work_says_nothing_and_slow_work_says_so_once` for the note. The installer workflow exercises `install.ps1` on GitHub's Windows runner.

**A lesson recorded.** I filed the nine minutes as "a slow link" without comparing it with the Linux run made minutes earlier on the same link. The comparison was already on the page.
