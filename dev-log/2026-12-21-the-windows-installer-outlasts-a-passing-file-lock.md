# The Windows installer outlasts a passing file lock

Readiness item 272.

**What was wrong.** On `main` at 65d74b91e, `33 platform parity (windows-latest)` failed in `install/install.ps1`, a file the commit did not touch. The staged `corvid.exe` passed its version check. Then a step that moves the new files into place failed, and the installer put the old files back. Its `finally` block then tried to remove the workspace and failed with "The process cannot access the file …\.corvid-installing\new\bin\corvid.exe because it is being used by another process". The job passed on the five commits before and again when it was run again, so the lock was passing: Windows often holds a file it has just run for a moment, while a scanner reads it or the exiting process lets go.

There were two weaknesses. Nothing waited for a passing lock, so a moment's hold failed the install. And the error thrown in `finally` replaced the install's own, so the log showed a locked file and not the step that failed. The step that failed is still unknown, because its error was the one that was lost.

**What.**

- `Invoke-PastPassingLock` tries a move or a removal again while Windows refuses it as held, for ten seconds, and throws any other error at once. Ten seconds is the patience `install/held_folders.py` gives the release check for the same weather. That helper is Python and the installer is PowerShell that a person runs with nothing else installed, so the rule is written in both, and each says where the other is.
- It wraps every move that activates or restores the package, the uninstaller's removals, and the workspace's removal.
- The workspace's removal never throws. If the file is still held after ten seconds, the installer warns, names the folder and says to delete it before installing again. The install's own result, success or its error, is what the person gets.
- The workspace is also the lock that keeps two installers apart, so one left behind stops the next install. `Enter-InstallLock` now says so: another install is running, or an earlier one could not remove the folder, and if none is running, delete it. Before, the person read PowerShell's "An item with the specified name … already exists".

**Tested.** On the Mac, `python3 install/test_upgrade.py` passed, which runs the Unix installer; it does not run the PowerShell. The Windows half of `install/test_upgrade.py` gains three runs, which run on `windows-latest` in the `offline upgrade recovery` job of this pull request:

- A move of the staged `bin` refused three times, then allowed: the install succeeds.
- A removal of the replaced `corvid.exe` refused three times: the install succeeds and leaves no workspace.
- An activation that fails while the staged `corvid.exe` is held for good: the person reads the activation's error and a warning naming the workspace, the old version still runs, and the next install is refused with the words to delete the folder.

The lock is made by the test's stand-ins for `Move-Item` and `Remove-Item`, as the test already does for a failed activation, and not by a second process holding the file. That makes it the same on every run. The real lock's error being an `IOException` or `UnauthorizedAccessException` is from Windows' documentation and the failed log, not from a run here.

**Not tested.** No PowerShell on the Mac, so nothing PowerShell was run before the push. The `windows-11-arm` leg runs only by hand.

The new runs were not seen failing before the fix: that would need a Windows run of the old installer. Read against the old installer, the first run stops at the refused move, and the third reports the locked file and not the activation's error.
