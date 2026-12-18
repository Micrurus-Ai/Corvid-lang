#!/bin/sh
# Build the Linux release binaries for TARGET with the release feature set.
#
# The build runs in Debian 12 because the generated application container
# runs on Debian 12, so the binary links against the same glibc and Python
# ABI. The Rust image is the workspace's declared `rust-version`, so a
# dependency or a line of code that needs a newer Rust fails here, in the
# pull-request check, where the floor is declared. A release names the
# Rust it ships binaries built with in CORVID_RELEASE_RUST, which is
# newer than the floor: the floor says what builds, not what is shipped.
#
# The release workflow and the pull-request release archive check both call
# this script, so they build the same thing. CORVID_BUILD_SHA,
# CORVID_BUILD_DATE and CORVID_RELEASE_TAG pass through when set.
set -eu
target="$1"
rust_version=$(sed -n 's/^rust-version *= *"\(.*\)"/\1/p' Cargo.toml)
if [ -z "$rust_version" ]; then
  echo "Cargo.toml declares no workspace rust-version" >&2
  exit 1
fi
docker run --rm -v "$PWD:/src" -w /src \
  -e CORVID_BUILD_SHA -e CORVID_BUILD_DATE -e CORVID_RELEASE_TAG -e RELEASE_TARGET="$target" \
  "rust:${CORVID_RELEASE_RUST:-$rust_version}-bookworm" sh -ec '
    apt-get update -qq && apt-get install -y -qq python3-dev
    cargo build --profile native-runtime --locked --target "$RELEASE_TARGET" -p corvid-native-runtime --features corvid-native-runtime/local-models,corvid-native-runtime/onnxruntime
    cargo build --release --locked --target "$RELEASE_TARGET" -p corvid-cli -p corvid-lsp -p corvid-python --features corvid-cli/local-models,corvid-cli/onnxruntime
    python3 install/rust_notices.py "$RELEASE_TARGET" target/corvid-rust-notices.txt
  '
