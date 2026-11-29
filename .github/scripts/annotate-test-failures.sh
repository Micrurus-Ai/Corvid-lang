#!/usr/bin/env bash
# Runs a `cargo test` command, and when it fails, writes the failing
# lines (panics, FAILED tests, the summaries) as an error annotation.
# A job log needs a signed-in account to read, while an annotation is
# public, so whoever reads the run sees which test failed and why.
# Usage: annotate-test-failures.sh <title> <command...>
title=$1
shift
log=$(mktemp)
set -o pipefail
"$@" 2>&1 | tee "$log"
status=$?
if [ "$status" -ne 0 ]; then
  lines=$(grep -E "panicked at|^test .* \.\.\. FAILED|^---- .* stdout ----|^test result:|signal: [0-9]+|SIGSEGV|SIGABRT|error\[|^error:" "$log" \
    | grep -v "test result: ok" | cut -c1-220 | head -40)
  # A refusal that names paths is longer; keep one in full.
  detail=$(grep -m1 -E "looked at|PythonUnavailable" "$log" | cut -c1-1200)
  # The line after each `panicked at` holds the message.
  messages=$(grep -A2 "panicked at" "$log" | grep -v "panicked at\|^--$\|^note:" | cut -c1-220 | head -20)
  # An annotation holds 4096 characters, so the one full line goes first.
  body=$(printf '%s\n%s\n%s\n' "$detail" "$lines" "$messages" | sed 's/%/%25/g' | awk 'BEGIN{ORS="%0A"}{print}')
  printf '::error title=%s (exit %s)::%s\n' "$title" "$status" "$body"
fi
exit "$status"
