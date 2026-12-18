# A smaller Linux installation

The Linux x86-64 v0.2.4 runtime archive holds both machine code and LLVM bitcode. Corvid links the machine code. A developer running `corvid build` should still be able to work offline.

Remove embedded bitcode and debug sections from the staged Linux archive with GNU objcopy. Keep the linker's symbols. Strip only the finished CLI and language server executables. Keep the original Cargo artifacts for debugging. Downloading the runtime on first build would require a network connection. Compressing the installer alone would leave the installed size unchanged.

This is specific to ELF. Measure the installed bytes, check the sections, run editor diagnostics and link a program. Pages, backend actions and model calls share the same installed runtime. No application source changes. Other object formats need separate measurements.

## macOS and Windows (2026-12-18)

macOS uses the same design. The runtime archive's `__LLVM,__bitcode` and debug sections are removed with the `llvm-objcopy` from the Rust toolchain's `llvm-tools` component, which reads Mach-O, and the two executables are stripped. The v0.2.4 arm64 installation goes from 669,060 KiB to 243,204 KiB. Building at the source without embedded bitcode was considered: rustc refuses `-C embed-bitcode=no` together with the release profile's `lto = "thin"`.

Windows needs a per-member rewrite of the `.lib`. It holds import members that `llvm-objcopy` refuses, and 3,108 members that share 838 names. That rewrite is market readiness item 206.
