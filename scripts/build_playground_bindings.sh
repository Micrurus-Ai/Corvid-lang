#!/usr/bin/env bash
# Build the browser checker and its JavaScript bindings for the playground.
#
#   scripts/build_playground_bindings.sh OUT_DIR
#
# Writes `corvid_browser.js` and `corvid_browser_bg.wasm` to OUT_DIR, as an
# ES module a page loads with `import init, { check } from "./corvid_browser.js"`.
# The bindings tool must be the version `Cargo.lock` pins for `wasm-bindgen`:
# the two halves of the bindings are generated to match each other.
set -euo pipefail

out="${1:?the directory to write the bindings to}"
root="$(cd "$(dirname "$0")/.." && pwd)"

want="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print; exit }' "$root/Cargo.lock")"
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
echo "wrote the playground bindings to $out"
