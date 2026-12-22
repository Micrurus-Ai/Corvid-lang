# The installers check the release they download

Readiness item 274, the installers' half. The image built by `corvid deploy package` is the other half, and follows #1135, which changes the same Dockerfile.

**What was wrong.** Every release since v0.2.0 publishes `SHA256SUMS.txt`, but `install.sh` and `install.ps1` never read it. They downloaded the archive over HTTPS, unpacked it, checked that the staged `corvid` starts, and installed it. A replaced or truncated archive served by a mirror, a proxy or a cache would have been installed, as long as it held something that ran.

**What.**

- After the download, each installer fetches the release's `SHA256SUMS.txt`, from the folder the archive came from, and reads the line for the archive's own name (`sha256sum`'s format, with or without the `*` of binary mode). It checks the archive's SHA-256 against it before unpacking anything.
- A release whose checksums cannot be downloaded, that lists no checksum for the archive, or whose checksum does not match, stops the install with the two digests or the reason. Nothing is installed, and it does not fall back to building from source: a download that does not match is a reason to stop, not a reason to try another way.
- `install.sh` uses `sha256sum` or, on macOS, `shasum -a 256`, and says so if neither is present. `install.ps1` computes it through .NET, in one function (`Get-Sha256`) that its message for a binary that will not start now uses too. The first run on Windows used `Get-FileHash` and failed: Windows PowerShell started from PowerShell 7, as the test does, could not load the module that holds it, and a person who starts the installer the same way would have hit that.

**Tested.**

- `install/test_upgrade.py`: the stand-in `curl` and `Invoke-WebRequest` now serve, for `SHA256SUMS.txt`, the real digest of the archive they last served under the name it was asked for. A new run serves a wrong digest and holds four things: the install fails, the message carries the release's digest, no source build is started, and the installed version is unchanged. On this Mac it passed with the fix and failed without it: the old installer installed the archive.
- `install/test_release_archive.py`: its stand-ins serve the candidate archive's real digest, as a release does. By hand on this Mac, `install.sh` with that stand-in `curl` printed "Checked against the release's SHA-256" for a test archive.
- `33 platform parity` runs the real installers against the newest real release on Linux, macOS and Windows, so the check runs there against a real `SHA256SUMS.txt`.

**Not tested.**

- The Windows half was not run here (no PowerShell on this Mac). It runs in `test-installers`' recovery job on Windows.
- `test_release_archive.py` was not run here. It needs a built release archive, and runs in the merge queue's release archive check.
