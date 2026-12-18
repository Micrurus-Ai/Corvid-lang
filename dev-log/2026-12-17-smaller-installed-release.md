# A smaller Linux installation

The runtime archive shipped machine code alongside LLVM bitcode. Removing the latter from the packaged copy keeps native builds offline. The CLI and editor server also shed their private symbol tables. Other object formats need separate measurements.

Tested on the verified v0.2.4 Linux x86-64 payload in Debian. The new section check caught .llvmbc before packaging and passed after. The staged tree went from 740,927,703 to 346,093,119 bytes by du -sb. Editor diagnostics passed and a linked program printed 42. The first inspection command misquoted a shell pipeline. I repeated it through standard input. No full release build, ARM, macOS, Windows or workspace suite ran.
