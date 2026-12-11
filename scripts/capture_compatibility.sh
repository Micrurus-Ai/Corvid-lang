#!/usr/bin/env bash
# Capture what one release of Corvid writes, for the compatibility
# collection (docs/proposals/upgrades-without-pain.md, slice 2).
#
#     scripts/capture_compatibility.sh <path-to-corvid> <release-name>
#
# Runs the fixed program in tests/compatibility/program with the given
# `corvid` and keeps what it wrote in tests/compatibility/releases/<name>:
# the database, its migration and migration state, two traces, and the
# line each run printed. Every later build must open that database and
# replay those traces (crates/corvid-cli/tests/releases_read_what_earlier_ones_wrote.rs).
#
# The commands are spelled the way every release so far accepts them.
set -euo pipefail

corvid="$(realpath "$1")"
name="$2"
repo="$(cd "$(dirname "$0")/.." && pwd)"
out="$repo/tests/compatibility/releases/$name"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# No key and no model: the program answers from its recorded answers.
unset ANTHROPIC_API_KEY OPENAI_API_KEY OPENAI_COMPAT_API_KEY GEMINI_API_KEY CORVID_MODEL CORVID_ANSWERS

cp -r "$repo/tests/compatibility/program/." "$work/"
cd "$work"
"$corvid" --version > version.txt
"$corvid" migrate plan src/main.cor > /dev/null
"$corvid" migrate up --program src/main.cor > /dev/null

rm -rf "$out"
mkdir -p "$out/traces" "$out/expected"
for run in 1 2; do
    rm -rf target/trace
    "$corvid" run --target interp | tail -n 1 > "$out/expected/$run.txt"
    cp target/trace/*.jsonl "$out/traces/$run.jsonl"
done

cp version.txt ledger.sqlite "$out/"
cp -r migrations "$out/migrations"
cp target/corvid-migrations.json "$out/corvid-migrations.json"
echo "captured $(cat version.txt) into tests/compatibility/releases/$name"
ls -R "$out"
