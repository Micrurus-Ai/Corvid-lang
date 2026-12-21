# A version bump cannot leave the editor extension behind

Readiness item 262, found when the v0.2.7-beta.1 release failed to package on every platform.

**What was weak.** The release pull request set Corvid to 0.2.7-beta.1 and left the editor extension at 0.2.6. Only `install/package_release.sh` compared the two. That script runs in the release, and in the release archive check, which runs in the merge queue and on `main`. Merges now go straight to `main`, so nothing compared them before the bump landed. The release found it, after the tag.

**What.**

- `install/check_extension_version.sh` holds the comparison, and `install/package_release.sh` calls it. A test release carries the extension of the release it tests, and a release carries its own version.
- `ci`'s `cargo check --workspace` job runs that script and its tests first. That job runs on every pull request, documentation-only ones included.

**Tested.**

- `install/test_extension_version.py` has five cases. A release and a test release pass. A bump that leaves the extension at 0.2.6 is refused with the line that names the fix. An extension carrying the prerelease part is refused. The repository as it stands passes.
- The workflow parses. `scripts/test_merge_queue_checks.py` and `scripts/test_launch_check.py` pass.

**Not tested.** The new step runs for the first time in this pull request's own check. The release's call through `install/package_release.sh` runs again in this change's release archive check on `main`. On Windows the script runs under Git Bash, as the rest of `package_release.sh` does; no Windows run was made here.
