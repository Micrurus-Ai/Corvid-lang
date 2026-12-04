# 2026-12-03: native builds link `libcorvid_native_runtime.a`

The runtime archive that every compiled Corvid program links is now `libcorvid_native_runtime.a` (`corvid_native_runtime.lib` on Windows), built with `cargo build -p corvid-native-runtime`. It replaces `libcorvid_runtime.a`, and release archives ship it in `lib/`. A script or build setup that pointed at the old file name, or ran `cargo build -p corvid-runtime` to produce the archive, should use the new name. Compiled programs behave the same and are no larger.
