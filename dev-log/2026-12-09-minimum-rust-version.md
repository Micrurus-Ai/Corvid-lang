### The declared minimum Rust is the real one: 1.89 (market readiness 28)

**Why.** `rust-version` said 1.98. The outside review built the workspace on 1.97, so the number was stricter than needed, and nobody knew the real floor. A stricter floor than needed turns away people building from source with a distribution's Rust.

**How the floor was found.** Two bounds that meet:

- From below: the highest `rust-version` any locked dependency declares is 1.89 (`rusqlite` 0.43), read from `cargo metadata`. Nothing older can build.
- From above: `cargo +1.89 check --workspace --all-targets --locked` passes with no errors.

So the floor is 1.89, and it is a dependency's, not our code's.

**What changed.**

- `rust-version = "1.89"`, with a comment saying where the number comes from.
- **The release compiler is unchanged, and now named.** `install/build_linux_release.sh` builds the Linux binaries in the Docker image of the declared `rust-version`. Lowering the floor alone would have quietly built the next Linux release with a compiler more than a year older than the one it uses today. The script now takes `CORVID_RELEASE_RUST`, and the release workflow sets it to `1.98`: the floor says what builds, the release says what is shipped.
- **The floor stays tested** by a check that already existed: the pull-request release archive check calls the same script with no override, so every pull request builds the release feature set with exactly the declared minimum.

**Found.** The floor and the release compiler were one number. That was deliberate (a dependency that needs a newer Rust fails in the pull-request check), but it meant the floor could not be lowered without changing what ships. They are two decisions now.

**Tested.** The workspace check on 1.89, all targets, default features. Not tested here: the release feature set (local models, ONNX Runtime) on 1.89, which the pull-request release archive check builds; the release workflow's new variable, which runs only in a release; the tests themselves on 1.89 (checked, not run).
