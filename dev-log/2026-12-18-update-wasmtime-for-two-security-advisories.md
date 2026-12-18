# Update wasmtime for two security advisories

**What was weak.** The dependency check on main failed with two advisories for `wasmtime` 36.0.24, the engine that runs WebAssembly for Corvid (the browser-side checker's build and the platform-parity harness):
- RUSTSEC-2026-0691: a nested Wasm entry on an async fiber gets a fresh stack limit, so a guest can abort the host.
- RUSTSEC-2026-0693: garbage collection on another thread misses Wasm stack roots and corrupts the heap, which can panic the host.

**What changed.** `cargo update -p wasmtime --precise 36.0.25`, the patched release in the same series. Only the `wasmtime` family moves in `Cargo.lock` (78 lines, every one 36.0.24 to 36.0.25, with `cranelift` 0.123.24 to 0.123.25 inside it). Corvid's own native code generator uses `cranelift` 0.116, a separate copy, and is unchanged.

**Tested.**
- `cargo check --locked --workspace --all-targets`: clean.
- `cargo audit`: no vulnerabilities found.
- `corvid-codegen-cl`: 542 tests pass.
- `corvid-driver`'s `native_prompt_streams` and `native_forms`, which run programs on both tiers: 28 pass.

**Not tested here.** The WebAssembly harness and the browser checker's build, which run in CI's platform-parity and browser jobs.
