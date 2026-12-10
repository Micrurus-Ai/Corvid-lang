### The declared minimum Rust is the real one: 1.92 (market readiness 28)

**Why.** `rust-version` said 1.98. The outside review built the workspace on 1.97, so the number was stricter than needed, and nobody knew the real floor. A stricter floor than needed turns away people building from source with a distribution's Rust.

**How the floor was found.**

- The default feature set: `cargo +1.89 check --workspace --all-targets --locked` passes, and `rusqlite` needs 1.89, so 1.89 is its floor.
- The released feature set (local models and ONNX Runtime) needs more: `ort`, the ONNX Runtime binding, declares 1.92, and `tract` 1.91. The pull-request release archive check, which builds that feature set with the declared version, refused 1.89 and named them.

The declared version has to cover what is shipped, so it is 1.92.

**What changed.**

- `rust-version = "1.92"`, with a comment saying where the number comes from and that the default feature set alone builds on 1.89.
- **The release compiler is unchanged, and now named.** `install/build_linux_release.sh` builds the Linux binaries in the Docker image of the declared `rust-version`. Lowering the floor alone would have quietly built the next Linux release with an older compiler than it uses today. The script now takes `CORVID_RELEASE_RUST`, and the release workflow sets it to `1.98`: the floor says what builds, the release says what is shipped.
- **The floor stays tested** by a check that already existed: the pull-request release archive check calls the same script with no override, so every pull request builds the released feature set with exactly the declared minimum.

**Found.**

- The floor and the release compiler were one number. That was deliberate (a dependency that needs a newer Rust fails in the pull-request check), but it meant the floor could not be lowered without changing what ships. They are two decisions now.
- My first number, 1.89, was wrong for the released feature set. I read the highest `rust-version` from `cargo metadata` and it did not list the optional model engines' crates; I did not check why before relying on it. The existing check caught it on the pull request, which is what it is for.

**Tested.** The workspace check on 1.89, all targets, default features, run locally. The released feature set on 1.92 is built by this pull request's release archive check. Not tested: the release workflow's new variable, which runs only in a release; the tests themselves on an older Rust (checked, not run).
