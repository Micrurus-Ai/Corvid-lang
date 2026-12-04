#!/bin/bash
# Install dist/corvid-TARGET.FORMAT with the production installer outside
# the checkout, then build and serve an app from it (test_release_archive.py).
# On Linux the check runs in Debian 12, where the generated application
# container runs. Extra arguments go to test_release_archive.py.
#
# The release workflow and the pull-request release archive check both call
# this script, so a pull request that breaks the archive fails before it
# lands, not in the next release run.
set -euo pipefail
target="$1"
format="$2"
shift 2
id="$(cargo pkgid --locked -p corvid-cli)"
version="${id##*#}"
version="${version##*@}"
archive="dist/corvid-$target.$format"
if [ "$(uname -s)" = Linux ]; then
  docker run --rm -v "$PWD:/checkout:ro" -w /tmp debian:bookworm-slim \
    sh -ec 'apt-get update -qq && apt-get install -y -qq python3 libpython3.11 gcc libc6-dev &&
      archive="$1"; version="$2"; shift 2; python3 /checkout/install/test_release_archive.py "$archive" "$version" "$@"' \
    sh "/checkout/$archive" "$version" "$@"
else
  python install/test_release_archive.py "$archive" "$version" "$@"
fi
