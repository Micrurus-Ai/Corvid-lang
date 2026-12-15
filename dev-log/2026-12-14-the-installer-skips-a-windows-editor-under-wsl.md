### The installer skips a Windows editor under WSL

**Why.** Market readiness item 132, from the second AI tester. Under WSL the installer found `code` on the path, which was the Windows editor. Given a file in the Linux home, the editor printed `ERR_UNC_HOST_NOT_ALLOWED` over the installer's progress line, the installer said "code extension installation failed", and then reported success.

**What this change does.**
- Under WSL (`WSL_DISTRO_NAME` is set), an editor whose command is on a Windows drive (`/mnt/c/...`) is not run when the extension is not on a Windows drive too. The installer says so in one line and gives the path to install from inside the editor.
- For every editor, what the editor prints is no longer written over the installer's lines. It is shown, indented, only when the editor fails.
- `CORVID_WSL_DRIVES` names where WSL mounts Windows drives when it is not `/mnt`. The install chapter says so.

**Decision.** Skip and say, as the finding asked, not copy the extension to a Windows folder and install it from there: that needs a Windows temp path found through `cmd.exe`, which is one more thing that can fail in an installer. Considered and left.

**Using all three tiers.** Nothing to design: this is the installer.

**Tested.** `install/test_upgrade.py` gains a case on Linux: a stand-in Windows `code` on a stand-in Windows drive is skipped, is never run, and none of its words reach the output; the same editor with the extension on a Windows drive is run, and when it fails its words are shown under the warning. The whole installer test passes, run with and without the WSL marker in the environment.

**Not tested.** A real Windows VS Code under WSL; the test uses a stand-in. A WSL editor installed inside Linux (not on a Windows drive) is treated as before, by the same test's other cases.
