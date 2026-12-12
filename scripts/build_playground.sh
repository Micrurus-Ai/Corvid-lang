#!/usr/bin/env bash
# Put the playground together: its page and the checker it loads.
#
#   scripts/build_playground.sh OUT_DIR
#
# OUT_DIR then holds everything the playground needs, as static files that
# any web server can serve. Open `index.html` through a server, not from
# disk: a browser does not load modules from a `file:` address.
set -euo pipefail

out="${1:?the directory to write the playground to}"
root="$(cd "$(dirname "$0")/.." && pwd)"

bash "$root/scripts/build_playground_bindings.sh" "$out"
cp "$root/web/playground/index.html" "$root/web/playground/playground.mjs" "$root/web/playground/core.mjs" "$root/web/playground/paint.mjs" "$out/"
echo "the playground is in $out"
