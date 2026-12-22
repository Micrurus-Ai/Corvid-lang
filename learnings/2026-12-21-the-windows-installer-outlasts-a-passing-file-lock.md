# The Windows installer waits for a file Windows holds for a moment

Windows often holds a program it has just run for a moment. The installer runs the new `corvid.exe` to check it before moving it into place, so the move could fail with "being used by another process" and the install stop. It now tries again for up to ten seconds.

If the installer cannot remove its working folder, `.corvid-installing` in the install folder, it warns and names the folder, and does not fail the install over it. If the install itself failed, that error is the one you read; before, the folder's error could replace it. The next install, if the folder is still there, tells you to delete it.
