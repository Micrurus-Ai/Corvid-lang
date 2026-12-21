#!/bin/bash
# The editor extension is version-matched with Corvid: its version is the
# release's, or packaging stops (first-hour audit, macOS run 9: it said
# 0.0.1 in a 0.2.0 release). A test release (0.2.7-beta.2) carries the
# extension of the release it tests (0.2.7): an extension's version cannot
# hold a prerelease part.
#
# One comparison, run by install/package_release.sh before it packages and
# by every pull request's check, so a version bump that leaves the
# extension behind cannot merge (the v0.2.7-beta.1 release failed to
# package on every platform for it, 2026-12-21).
#
# Usage: install/check_extension_version.sh [ROOT], ROOT the repository
# (the current directory by default).
set -euo pipefail
root="${1:-.}"
workspace_version="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")"
extension_version="$(sed -n 's/^  "version": "\(.*\)",$/\1/p' "$root/extensions/vscode-corvid/package.json")"
release_version="${workspace_version%%-*}"
if [ -z "$workspace_version" ] || [ "$extension_version" != "$release_version" ]; then
  echo "the editor extension is ${extension_version:-unversioned} but Corvid is ${workspace_version:-unversioned}; set \"version\" in extensions/vscode-corvid/package.json to $release_version" >&2
  exit 1
fi
