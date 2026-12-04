# 2026-12-03: the runtime archive is built with the compiler's model engines

`libcorvid_native_runtime.a` is now built with the same model engines as the compiler: `local-models` and `onnxruntime` in releases, plus `metal` on macOS. A compiler refuses an installed archive built with different engines, naming it, and rebuilds one in a development checkout. To build the archive by hand for a compiler with engines, pass the matching features, as in `cargo build -p corvid-native-runtime --features corvid-native-runtime/local-models`.
