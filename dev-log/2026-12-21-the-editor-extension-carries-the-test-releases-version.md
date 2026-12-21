# The editor extension carries the test release's version

**What was wrong.** The v0.2.7-beta.1 release failed to package on every platform. The release pull request set the workspace to 0.2.7-beta.1 and left the editor extension at 0.2.6. `install/package_release.sh` requires the extension to carry the version of the release a test release tests (0.2.7, since an extension's version cannot hold a prerelease part), and stopped: "the editor extension is 0.2.6 but Corvid is 0.2.7-beta.1". The release archive check on `main` failed the same way.

**What.** `extensions/vscode-corvid/package.json` and its lock file carry 0.2.7.

**Tested.** The comparison `install/package_release.sh` makes, run locally on this branch, passes: the workspace is 0.2.7-beta.1 and the extension is 0.2.7. The packaging itself was not run locally; the release archive check on `main` runs it after the merge.

**Found.** The comparison runs only in the release and in the release archive check after a push to `main`, so a bump that forgets the extension merges. Filed as readiness item 262: the same comparison in the pull request's short check.
