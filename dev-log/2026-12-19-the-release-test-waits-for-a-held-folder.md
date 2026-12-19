# The release test waits for a folder Windows still holds

**What.** The beta.3 release run failed on x86_64 Windows only, in "Build and serve an app from the candidate archive": `install/test_release_archive.py` could not rename the starter project (`PermissionError: [WinError 5] Access is denied`) right after `corvid build --target web`. Something still held the folder: a scanner reading the fresh `.exe`, or a `corvid` process not yet gone. The same step passed on aarch64 in that run and on x86_64 in beta.1 and beta.2.

**Change.** `install/held_folders.py` retries a refused rename for ten seconds. If it is still refused, the failure names every `corvid` process still running (from `tasklist` or `ps`), or says none is, so a leftover process of ours shows as a finding and is not mistaken for a scanner. Anything other than a refusal fails at once. Reported by Desktop, who asked for it after v0.2.6.

**Tested.** `python -m unittest install/test_held_folders.py`: six tests, covering a moment's hold, a lasting hold with and without a corvid process, a non-refusal failure, and reading `tasklist` and `ps` output. The test-installers workflow runs them on each platform. Not tested: a real Windows hold; nothing here reproduces the scanner. The release run is the proof when it next runs on Windows.
