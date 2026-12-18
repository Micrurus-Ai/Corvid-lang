# A smaller Linux installation

The Linux x86-64 v0.2.4 runtime archive holds both machine code and LLVM bitcode. Corvid links the machine code. A developer running `corvid build` should still be able to work offline.

Remove embedded bitcode and debug sections from the staged Linux archive with GNU objcopy. Keep the linker's symbols. Strip only the finished CLI and language server executables. Keep the original Cargo artifacts for debugging. Downloading the runtime on first build would require a network connection. Compressing the installer alone would leave the installed size unchanged.

This is specific to ELF. Measure the installed bytes, check the sections, run editor diagnostics and link a program. Pages, backend actions and model calls share the same installed runtime. No application source changes. Other object formats need separate measurements.

## macOS and Windows (2026-12-18)

macOS uses the same design. The runtime archive's `__LLVM,__bitcode` and debug sections are removed with the `llvm-objcopy` from the Rust toolchain's `llvm-tools` component, which reads Mach-O, and the two executables are stripped. The v0.2.4 arm64 installation goes from 669,060 KiB to 243,204 KiB. Building at the source without embedded bitcode was considered: rustc refuses `-C embed-bitcode=no` together with the release profile's `lto = "thin"`.

Windows needs a per-member rewrite of the `.lib`. It holds import members that `llvm-objcopy` refuses, and 3,108 members that share 838 names. That rewrite is market readiness item 206.

## The runtime built without bitcode (2026-12-18)

Removing bitcode after the build needs a tool that can rewrite the archive, and Windows has none that keeps every member. Not putting it there is simpler and works on every platform. The runtime archive gets its own Cargo profile:

```toml
[profile.native-runtime]
inherits = "release"
lto = "off"
```

With LTO off, Cargo passes `-C embed-bitcode=no` to every crate it compiles, which a verbose build shows, so no Corvid object carries bitcode. The earlier note that rustc refuses this applies only alongside `lto = "thin"`; this profile turns LTO off. `corvid` and `corvid-lsp` keep the release profile with thin LTO.

**Alternatives considered.**
- *LTO off for the whole release profile.* One profile fewer, but the compiler and language server would lose thin LTO with no measurement of what that costs them. Only the runtime archive was measured.
- *`CARGO_PROFILE_RELEASE_LTO=off` set in each build script.* The same result, but the decision would be copied into four scripts (`release.yml`, `build_linux_release.sh`, `install.sh`, `install.ps1`). The profile states it once, in `Cargo.toml`, where the scripts name it.
- *Rewriting the Windows `.lib` member by member.* Still needed for the standard library's share (below), but it is a format-level tool that only a Windows link can prove. Building without bitcode removes all of it except the standard library's share, with no new tool.

**What stays.** rustup ships the Rust standard library already compiled with bitcode, about 9 MB in a macOS build. Linux and macOS packaging still strips it. On Windows it stays, and the release check allows exactly those objects, by the names the toolchain's own `.rlib` files give them, so bitcode coming back in any other crate fails the check by name. Removing the standard library's share on Windows is market readiness item 207.

**Speed.** The LTO archive and this one were each linked to the same five programs, and the programs ran at the same speed (dev-log 2026-12-18, a runtime archive without bitcode).

**The three tiers.** This is packaging. Pages, backend actions, model calls and agents all link the same runtime archive, so each gets the smaller install without any change to a program.
