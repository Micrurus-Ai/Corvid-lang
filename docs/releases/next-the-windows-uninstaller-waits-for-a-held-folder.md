# The Windows uninstaller waits for a held folder

## Fixed

- **The Windows installer and its `-Uninstall` try again for up to ten seconds when another program works in a folder they remove.** They already did for a file, and stopped at once for a folder.
