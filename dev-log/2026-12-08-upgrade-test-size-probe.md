### The macOS release build hung on the installer's upgrade test

**What happened.** On 2026-12-08 both macOS jobs of the release build sat on `python3 install/test_upgrade.py` for over fifty minutes. The step took two seconds in the build that published v0.2.0.

**Cause.** #332 (2026-12-07) made `install.sh` ask a download's size with a `curl` request that has no `-o`. The upgrade test replaces `curl` with a fixture script whose loop was `while [ "$1" != "-o" ]; do shift; done`. With no `-o` among the arguments the loop only ends if `shift` with nothing left stops the script. Linux's `sh` (dash) does stop; the macOS job did not finish. The real installer is not affected, only the test's stand-in for `curl`.

**It was visible and missed.** The `offline upgrade recovery (macos-latest)` job was cancelled on #332's own pull request and on every push to `main` that touched `install/` since. It is not a required check and showed as cancelled, not failed, so the pull request merged and nobody looked. The release build is the first place it stopped anything.

**Fix.** The same loop was in three test fixtures (`test_upgrade.py`, `test_source_install.py`, `test_release_archive.py`). Each now stops when the arguments run out, and a request with no `-o` answers nothing, which is what the installer's size line is written to tolerate. The first push fixed one; the macOS job then passed that step in two seconds and hung on the next, which had the second copy.

**Not reproduced locally.** Running the unfixed fixture under bash as `sh` on Linux passes, so the exact shell behaviour on the macOS runner is inferred from the hung job, not shown here. The proof is the macOS job of this pull request.

**Filed.** A cancelled or timed-out job on a pull request should not be read as "not a failure". On the roadmap: the installer test's macOS job as a required check for changes under `install/`, with a timeout of a few minutes so a hang fails fast.
