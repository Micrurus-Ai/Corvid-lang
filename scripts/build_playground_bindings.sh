#!/usr/bin/env bash
# Build the browser checker and its JavaScript bindings for the playground.
#
#   scripts/build_playground_bindings.sh OUT_DIR
#   scripts/build_playground_bindings.sh --pinned-version
#
# Writes `corvid_browser.js` and `corvid_browser_bg.wasm` to OUT_DIR, as an
# ES module a page loads with `import init, { check } from "./corvid_browser.js"`.
# The bindings tool must be the version `Cargo.lock` pins for `wasm-bindgen`:
# the two halves of the bindings are generated to match each other.
set -euo pipefail

out="${1:?the directory to write the bindings to, or --pinned-version}"
root="$(cd "$(dirname "$0")/.." && pwd)"

# A checkout on Windows may hold the lock file with CRLF line endings.
# The whole file is read: leaving early would break the pipe under `pipefail`.
want="$(tr -d '\r' < "$root/Cargo.lock" | awk 'pinned == "" && /^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); pinned = $0 } END { print pinned }')"
if [ -z "$want" ]; then
    echo "Cargo.lock does not name a wasm-bindgen version" >&2
    exit 1
fi
# `--pinned-version` prints the version to install and stops, so whoever
# installs the tool reads the version from the same place this script does.
if [ "$out" = "--pinned-version" ]; then
    echo "$want"
    exit 0
fi
if ! command -v wasm-bindgen >/dev/null; then
    echo "wasm-bindgen is not installed. Install the pinned version: cargo install wasm-bindgen-cli --version $want --locked" >&2
    exit 1
fi
have="$(wasm-bindgen --version | awk '{ print $2 }')"
if [ "$want" != "$have" ]; then
    echo "wasm-bindgen $have is installed, and Cargo.lock pins $want. Install it: cargo install wasm-bindgen-cli --version $want --locked" >&2
    exit 1
fi

cd "$root"
cargo build -p corvid-browser --target wasm32-unknown-unknown --release
target="${CARGO_TARGET_DIR:-$root/target}"
mkdir -p "$out"
wasm-bindgen --target web --out-dir "$out" "$target/wasm32-unknown-unknown/release/corvid_browser.wasm"
# The bindings are an ES module in a `.js` file. A browser is told so by
# the page; Node is told so here. Without this, a Node older than 22
# reads the file as CommonJS and fails on its first `export`, unless some
# directory above happens to say otherwise.
echo '{ "type": "module" }' > "$out/package.json"
echo "wrote the playground bindings to $out"
