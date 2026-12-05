### Security update: wasmtime 36.0.24

The dependency advisory checks (`cargo audit` and `osv-scanner`) began failing on 2026-12-04 at 23:57 UTC, on a pull request that changed only documents. Nine advisories had been published against `wasmtime` 36.0.23, the WebAssembly runtime Corvid uses: two rated critical (9.8), two high (7.5), two medium and three low. All nine are fixed in 36.0.24.

- RUSTSEC-2026-0633, 0634, 0637, 0638, 0639, 0640, 0642, 0646 and 0648.

**The fix:** `wasmtime` is updated to 36.0.24 in `Cargo.lock`, with its eleven sibling crates and the Cranelift crates it pins (0.123.23 to 0.123.24). The declared minimum in `crates/corvid-codegen-wasm/Cargo.toml` is raised from 36.0.19 to 36.0.24, so no lock file can resolve back to a vulnerable version.

**Why the minimum too:** the lock alone protects this repository's own builds. A minimum of 36.0.19 would still let a fresh resolution, or a downstream build without the lock, pick 36.0.23.

**The native code generator moved with it.** Corvid's native code generator uses the same Cranelift crates, so the update is a patch bump there too. The WebAssembly tests and the native code generator's unit, prompt and parity tests were run locally on the new versions before the pull request.

**No advisory was accepted or ignored.** `.cargo/audit.toml` and `osv-scanner.toml` are unchanged.

Nothing in Corvid's own code changes.
