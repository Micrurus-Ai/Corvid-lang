# The editor extension in a test release

**What was wrong.** `install/package_release.sh` stops unless the editor extension's version equals Corvid's. An extension's version cannot hold a prerelease part, so with the workspace at `0.2.6-beta.1` (#985) and the extension at `0.2.4`, the release archive check on main failed, and a `v0.2.6-beta.1` tag would have built for over an hour and then refused to package. Caught before the tag, from the red check on main. Mine: #985 said the extension would stay at 0.2.4 without checking what packaging required.

**What changed.** A test release carries the extension of the release it tests: the check compares the extension's version with the workspace's without its prerelease part (`0.2.6-beta.1` needs `0.2.6`). The extension is set to `0.2.6`, so the final release needs no further change to it.

**Tested.** The check, run on five cases: accepted for Corvid `0.2.6-beta.1` and `0.2.6` with extension `0.2.6`; refused for extension `0.2.4` with either, and for Corvid `0.2.7` with extension `0.2.6`. `bash -n` on the script.

**Not tested.** The whole packaging, which needs a release build; the release archive check on this pull request and on main is the proof.
