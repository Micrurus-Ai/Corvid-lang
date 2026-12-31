# The Windows uninstaller waits for a held folder

## What it is

Since 2026-12-21 the Windows installer tries a move or a removal again, for ten seconds, while Windows says that another program holds the file. For a folder it did not. A folder is removed with .NET's `Directory.Delete`, and PowerShell wraps what a .NET method throws in an error of its own. The installer looked only at the outside, did not see a held file, and gave up at once. The automated review of #1131 found it.

A folder is held whenever a program works in it: a terminal left open in Corvid's `std` folder made `-Uninstall` stop half way.

## Decisions

- **The error inside PowerShell's own is the one looked at.**
- **A path that is not there is thrown at once.** .NET counts it as the same kind of error, and it does not get better by waiting.

## Tested

On Windows Server 2022, PowerShell 5.1, with the two functions taken from the installer and a second program working in the folder for five seconds: before, the removal failed after 0.2 seconds with "being used by another process"; after, the folder was gone after about 4.5 seconds. A missing path is thrown at once in both.

`install/test_upgrade.py` now uninstalls while a second program works in `std`. It runs on Windows in the pull request's own run.

## Not tested

- The whole test file here, which has no Python on Windows.
- PowerShell 7.
- A folder held longer than ten seconds by an uninstall. It stops with Windows' own error, as before.
