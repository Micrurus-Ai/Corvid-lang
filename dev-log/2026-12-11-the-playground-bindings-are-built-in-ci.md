### The playground's bindings are built and used on every push

**Why.** The browser checker was compiled to WebAssembly in CI, and nothing produced the JavaScript half a page needs to load it, or showed that the pair works outside Rust. The only instructions were a paragraph in the crate's README.

**What changed.**
- `scripts/build_playground_bindings.sh OUT_DIR` builds the checker and writes `corvid_browser.js` and `corvid_browser_bg.wasm` as an ES module. It refuses to run with a bindings tool whose version is not the one `Cargo.lock` pins, and `--pinned-version` prints that version so whoever installs the tool reads it from the same place.
- `scripts/check_playground_bindings.mjs OUT_DIR` loads the module in Node as a page would: it lists the examples, checks every one through `checkExample` and as text through `check`, checks that a wrong program's error is on the right line, and that a standard-library import resolves.
- The CI job that builds the browser checker now installs the pinned tool, builds the bindings, runs the Node check and keeps the bindings as an artifact named `playground-bindings`.

**Found while building it.** The script's first version read the version out of `Cargo.lock` with a pattern that failed on a Windows checkout, where the file has CRLF line endings, and its early exit from the pipe failed silently under `pipefail`. Both are fixed and commented in the script.

**Tested.** Run here: the script built the bindings and the Node check reported 53 examples checked clean. The workflow change is first run by this pull request's own CI.

**Not tested.** A browser: Node loads the same module, but no page exists yet. The artifact upload was not seen until CI ran.
