### The macOS release drops its embedded bitcode: 669 MB installed becomes 243 MB

This follows a tester's finding (market readiness 175: "the install takes 707 MB on disk"). Codex's #850 cut the Linux release. This does the same for macOS, measures Windows, and files it.

**Measured on the published v0.2.4 archives:**

| Platform | Download | Installed | Runtime library | Of which LLVM bitcode |
| --- | --- | --- | --- | --- |
| macOS arm64, before | 228.6 MB | 669,060 KiB | 549.2 MB | 408.3 MB |
| macOS arm64, after | 87.5 MB | 243,204 KiB | 133.7 MB | 0 |
| Windows x86-64, unchanged | 248.8 MB | 770,088 KiB | 618.9 MB | 374.6 MB |

**Changed.** `install/package_release.sh` now strips the macOS runtime archive:
- the `__LLVM,__bitcode` and `__LLVM,__cmdline` sections and the debug sections are removed, with the `llvm-objcopy` from the Rust toolchain's `llvm-tools` component (GNU objcopy does not read Mach-O). `release.yml` installs that component;
- `strip` runs on `corvid` and `corvid-lsp`: 78.6 to 66.2 MB and 52.2 to 44.0 MB. `strip` keeps their ad-hoc signature valid.

`test_release_archive.py` now refuses a macOS runtime that still holds bitcode or debug sections, or that has no machine code left. The release workflow runs it on both macOS targets.

**Why the bitcode can go.** Rust embeds it so a later link-time optimization could read it. No Corvid link does that: `corvid build` links the machine code. Turning the embedding off at build time is refused by rustc alongside the release profile's `lto = "thin"`, so it is removed when the archive is packaged, as on Linux.

**Windows is filed, not done** (market readiness 206). `llvm-objcopy` refuses the `.lib` whole, because it holds Windows import members that are not objects. Extracting and re-archiving it would lose members, because its 3,108 members share 838 names. The fix is a per-member rewrite, and only a Windows link can prove that, so it is not shipped untested. The Windows executables already carry no debug sections, and no `.pdb` is shipped.

**Tested, on this Mac, against the published v0.2.4 macOS arm64 archive:**
- The script's own macOS block, cut from the file as written, was run on a copy of the tree. The sizes above are its result.
- The published v0.2.4 `corvid` built a program against the stripped runtime, and the program printed 42. With the runtime hidden, the build fails, so the stripped copy is the one it linked.
- The release test's editor check passed against the stripped `corvid-lsp`.
- `check_macos_sections` refuses the original archive and passes the stripped one.

**Not tested:**
- macOS x86-64. The same commands run on the Intel runner, with no measurement here.
- A full release build. This pull request's CI runs only the Linux archive check, so the macOS packaging path first runs in the next release or nightly. The archive test there is its check.
