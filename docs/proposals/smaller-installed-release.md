# A smaller Linux installation

The Linux x86-64 v0.2.4 runtime archive holds both machine code and LLVM bitcode. Corvid links the machine code. A developer running `corvid build` should still be able to work offline.

Remove embedded bitcode and debug sections from the staged Linux archive with GNU objcopy. Keep the linker's symbols. Strip only the finished CLI and language server executables. Keep the original Cargo artifacts for debugging. Downloading the runtime on first build would require a network connection. Compressing the installer alone would leave the installed size unchanged.

This is specific to ELF. Measure the installed bytes, check the sections, run editor diagnostics and link a program. Pages, backend actions and model calls share the same installed runtime. No application source changes. Other object formats need separate measurements.
