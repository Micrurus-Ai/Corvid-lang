### The runtime archive holds the compiler's model engines (NL-2a)

The first step of native model calls ([proposal](../docs/proposals/native-local-models.md#building-with-model-engines)). A native binary runs a model with the engines its runtime archive holds. Until now the archive was always built without any (`cargo build -p corvid-native-runtime`, no features), even for a release compiler built with ONNX and Metal.

**Now:**
- `corvid-native-runtime` has the `local-models`, `onnxruntime`, `metal` and `llama-cpp` features. The driver's features turn on the code generator's, and those turn on the archive crate's.
- **The stamp covers the engines.** `corvid_source_stamp::closure_stamp_with_features` hashes the sources and the features the archive is compiled with. An archive with other engines is therefore stale: rebuilt in the development target directory, refused by name anywhere else.
- **One list.** The archive crate lists its compiled features (`ENGINE_FEATURES`), and the code generator rebuilds a stale archive with exactly that list. With Cargo's feature unification, the code generator's own flags could disagree with the archive crate's, and every rebuild would then come out stale.
- **Releases** build the archive with the CLI's engines (`release.yml`, `build_linux_release.sh`). A source install builds both without engines, so they agree too.

**Found while here:** the stale-archive messages in `runtime_staticlib.rs` still said `cargo build -p corvid-runtime`, a command that no longer builds the archive after OA-1a. They now name `corvid-native-runtime` and say to use the compiler's engines.

**Proof:** a native `hello` builds and runs with a compiler built without engines and with one built with `local-models`; each rebuilds the archive with its own engines and accepts it. The `runtime_stamp` test and the codegen library tests pass.
