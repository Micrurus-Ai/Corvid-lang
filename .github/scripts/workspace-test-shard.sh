#!/usr/bin/env bash
# What each shard of the workspace tests runs (ci.yml,
# workspace-test-shards). This is the one place that says it, so a shard
# is changed here and nowhere else.
#
#   cli             corvid-abi, corvid-differential-verify, and every
#                   corvid-cli test file but the built-program ones below
#   built-programs  the corvid-cli test files that build and run a
#                   program for most of their tests
#   native          corvid-host-compliance-tests and corvid-codegen-cl
#   rest            every other package, so a new crate is tested without
#                   touching this list
#
# Usage: workspace-test-shard.sh <shard>
set -u
shard=${1:?a shard: cli, built-programs, native or rest}

# Measured on main 2026-12-17: native_routes 13.5 minutes and build_server
# 3, out of 35 for the whole cli shard before it was split. A new test
# file lands in the cli shard; move it here when it is as slow.
built_programs=(native_routes build_server)

for name in "${built_programs[@]}"; do
  if [ ! -f "crates/corvid-cli/tests/$name.rs" ]; then
    echo "::error title=workspace-test-shard.sh::crates/corvid-cli/tests/$name.rs is listed as a built-program test but does not exist; update the list in .github/scripts/workspace-test-shard.sh"
    exit 2
  fi
done

# `--test NAME` for each corvid-cli test file that is (want=yes) or is not
# (want=no) a built-program test.
cli_tests() {
  local want=$1 file name listed
  for file in crates/corvid-cli/tests/*.rs; do
    name=$(basename "$file" .rs)
    listed=no
    for built in "${built_programs[@]}"; do
      [ "$name" = "$built" ] && listed=yes
    done
    [ "$listed" = "$want" ] && printf -- '--test %s ' "$name"
  done
}

case "$shard" in
  cli)
    cargo test --locked -p corvid-abi -p corvid-differential-verify --tests --no-fail-fast
    first=$?
    # shellcheck disable=SC2046 # one word per argument
    cargo test --locked -p corvid-cli --bins $(cli_tests no) --no-fail-fast
    second=$?
    [ "$first" -eq 0 ] && [ "$second" -eq 0 ]
    ;;
  built-programs)
    # shellcheck disable=SC2046
    cargo test --locked -p corvid-cli $(cli_tests yes) --no-fail-fast
    ;;
  native)
    cargo test --locked -p corvid-host-compliance-tests -p corvid-codegen-cl --lib --tests --no-fail-fast
    ;;
  rest)
    cargo test --locked --workspace \
      --exclude corvid-cli --exclude corvid-abi --exclude corvid-differential-verify \
      --exclude corvid-host-compliance-tests --exclude corvid-codegen-cl \
      --lib --tests --no-fail-fast
    ;;
  *)
    echo "::error title=workspace-test-shard.sh::unknown shard '$shard'; one of cli, built-programs, native, rest"
    exit 2
    ;;
esac
