### `serde_json` updated past two advisories

**Found.** The dependency advisory checks failed on a pull request that changed no dependency. Two advisories were published on 2026-12-06 against `serde_json` 1.0.149, the version the workspace pinned:

- RUSTSEC-2026-0650: parsing a `Value` from untrusted input can overflow the stack.
- RUSTSEC-2026-0649: deserializing a `RawValue` from a `Map` skips JSON validation.

The first matters here: Corvid parses JSON it did not write on every model reply, tool answer and request body.

**Fix.** `serde_json` 1.0.157, the patched version, in the workspace lockfile and in the `serve_tools_fixture` test fixture's own lockfile, which pinned 1.0.150. No source change.

**Proof.** The workspace compiles, and the public JSON and prompt format tests pass (27). The advisory checks on this change's own pull request are the test that the advisories are cleared.
