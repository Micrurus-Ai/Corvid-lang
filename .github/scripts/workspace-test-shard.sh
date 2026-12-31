#!/usr/bin/env bash
# What each shard of the workspace tests runs (ci.yml,
# workspace-test-shards). This is the one place that says it, so a shard
# is changed here and nowhere else.
#
#   cli-1, cli-2,   corvid-cli's test files, dealt evenly by
#   cli-3           scripts/test_shard.py, which reads them from cargo, so a
#                   new file is in one of the three with no list to edit;
#                   and in cli-1 its unit tests, corvid-abi and
#                   corvid-differential-verify
#   native          corvid-host-compliance-tests and corvid-codegen-cl
#   rest            every other package, so a new crate is tested without
#                   touching this list
#   short           a pull request's short check: the library and binary
#                   tests of the packages in TOUCHED_PACKAGES (their crate
#                   directories), and the documentation drift gate. The
#                   merge queue runs the shards above in full.
#
# Usage: workspace-test-shard.sh <shard>
set -u
shard=${1:?a shard: cli-1, cli-2, cli-3, native, rest or short}

# How many parts corvid-cli's tests are in. ci.yml's matrix names each, and
# scripts/test_merge_queue_checks.py holds the two together. Measured on
# 2026-12-31: one part ran 93 minutes of tests; three run 30 to 33 each.
cli_parts=3

case "$shard" in
  cli-[1-9])
    part=$((${shard#cli-} - 1))
    # The arguments are worked out first, so a failure there is one here
    # and never a part that tests nothing.
    arguments=$(python3 scripts/test_shard.py corvid-cli "$part" "$cli_parts") || exit 2
    first=0
    if [ "$part" -eq 0 ]; then
      cargo test --locked -p corvid-abi -p corvid-differential-verify --tests --no-fail-fast
      first=$?
    fi
    # shellcheck disable=SC2086 # one word per argument
    cargo test --locked -p corvid-cli $arguments --no-fail-fast
    second=$?
    [ "$first" -eq 0 ] && [ "$second" -eq 0 ]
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
  short)
    # Each touched crate directory's package, by its manifest's name, with
    # its library's and binaries' tests: whichever of the two it has, since
    # asking for a library a package does not have is an error.
    status=0
    tested=0
    for dir in ${TOUCHED_PACKAGES:-}; do
      manifest="crates/$dir/Cargo.toml"
      [ -f "$manifest" ] || continue
      name=$(sed -nE 's/^name[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$manifest" | head -1)
      [ -n "$name" ] || continue
      targets=()
      [ -f "crates/$dir/src/lib.rs" ] && targets+=(--lib)
      { [ -f "crates/$dir/src/main.rs" ] || [ -d "crates/$dir/src/bin" ]; } && targets+=(--bins)
      [ "${#targets[@]}" -gt 0 ] || continue
      echo "the short check tests $name (${targets[*]})"
      cargo test --locked -p "$name" "${targets[@]}" --no-fail-fast || status=$?
      tested=$((tested + 1))
    done
    [ "$tested" -gt 0 ] || echo "no crate with a library or binary is touched; the short check runs the documentation drift gate alone"
    cargo test --locked -p corvid-cli --test docs_drift_gate --no-fail-fast || status=$?
    [ "$status" -eq 0 ]
    ;;
  *)
    echo "::error title=workspace-test-shard.sh::unknown shard '$shard'; one of cli-1, cli-2, cli-3, native, rest, short"
    exit 2
    ;;
esac
