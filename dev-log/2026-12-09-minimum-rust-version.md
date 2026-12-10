### The declared minimum Rust is the real one: 1.94 (market readiness 28)

**Why.** `rust-version` said 1.98. The outside review built the workspace on 1.97, so the number was stricter than needed, and nobody knew the real floor. A stricter floor than needed turns away people building from source with a distribution's Rust.

**How the floor was found.**

- The default feature set: `cargo +1.89 check --workspace --all-targets --locked` passes, and `rusqlite` needs 1.89, so 1.89 is its floor.
- The released feature set (local models and ONNX Runtime) needs more. `ort`, the ONNX Runtime binding, declares 1.92 and `tract` 1.91. `candle-core` 0.11 declares nothing and needs 1.94: it calls `__cpuid_count` as a safe function, which a one-line program shows Rust refuses on 1.92 and 1.93 and accepts from 1.94.
- On 1.94 the released feature set checks clean (`cargo +1.94 check` of the runtime and of the CLI, language server and Python crates, with the release features).

The declared version has to cover what is shipped, so it is 1.94.

**What changed.**

- `rust-version = "1.94"`, with a comment saying where the number comes from and that the default feature set alone builds on 1.89.
- **The release compiler is unchanged, and now named.** `install/build_linux_release.sh` builds the Linux binaries in the Docker image of the declared `rust-version`. Lowering the floor alone would have quietly built the next Linux release with an older compiler than it uses today. The script now takes `CORVID_RELEASE_RUST`, and the release workflow sets it to `1.98`: the floor says what builds, the release says what is shipped.
- **The floor stays tested** by a check that already existed: the pull-request release archive check calls the same script with no override, so every pull request builds the released feature set with exactly the declared minimum.

**Found.**

- The floor and the release compiler were one number. That was deliberate (a dependency that needs a newer Rust fails in the pull-request check), but it meant the floor could not be lowered without changing what ships. They are two decisions now.
- My first two numbers were wrong for the released feature set, and the pull-request check refused both, which is what it is for. 1.89 came from reading the highest `rust-version` in `cargo metadata`, which did not list the optional model engines' crates; I relied on it without checking why. 1.92 came from the versions those crates declare, and one of them declares none. A declared `rust-version` is a claim, not a test: the number has to come from building the shipped feature set, which I did locally the third time, before pushing.

**Tested.** The workspace check on 1.89, all targets, default features, run locally. The released feature set checked on 1.94 locally (x86-64 Linux), and built by this pull request's release archive check. Not tested: the release workflow's new variable, which runs only in a release; the tests themselves on an older Rust (checked, not run).
