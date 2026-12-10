# A bundled linker: installing Corvid is the only step

Market readiness, item 25 (long term). Status: **for the owner to decide**. The owner decided on 2026-12-09 to bundle a linker and asked for this proposal, with components, sizes and licences, before anything ships. Nothing here is built.

Figures marked *measured* were taken on this repository on 2026-12-09. Figures marked *estimate* are from the upstream projects' published builds and must be measured in the first slice before a release depends on them.

## The problem

`corvid build`, and `corvid run` on its default tier, produce a native program. Corvid generates the machine code itself. The last step, joining that code to the runtime archive and the system's libraries, is handed to the system C compiler: `cl.exe` on Windows, `cc` on macOS and Linux (`crates/corvid-codegen-cl/src/link.rs`, and two library link steps in `cdylib.rs`).

So a newcomer who installs Corvid and types `corvid run` needs Visual Studio Build Tools (several gigabytes and an installer with choices) or Xcode's command line tools first. The README now says so; the first hour still starts with someone else's installer. No C is compiled at build time. Only the link is borrowed.

## What a link needs

Three things, and Corvid already has the first:

1. **The program's object file and the runtime archive.** Corvid's own.
2. **A linker.** A program that joins them.
3. **The platform's start-up code and the libraries the runtime calls**: the C library, threads, sockets, and on macOS three frameworks. The system compiler finds these in the developer tools. Without those tools they are not on the machine in a form a linker can use, even though every running system has the libraries themselves.

The third is the hard part, and it differs on each system.

## What would ship

| Part | What it is | Licence | Size |
|---|---|---|---|
| LLD | LLVM's linker. One program links for Windows, macOS and Linux. | Apache-2.0 with LLVM exception | about 30 MB compressed per platform (*estimate*) |
| Windows import libraries | Small files naming the functions in `kernel32.dll`, `ws2_32.dll`, `ucrtbase.dll` and the others the runtime calls. Generated from mingw-w64's definition files, not copied from Microsoft's SDK. | mingw-w64 runtime: ZPL-2.1, public domain and BSD-style parts | a few MB (*estimate*) |
| Windows start-up code | mingw-w64's start-up objects. | as above | under 1 MB (*estimate*) |
| macOS library stubs | Text files (`.tbd`) naming the symbols of `libSystem` and of the `Security`, `CoreFoundation` and `SystemConfiguration` frameworks. | see "macOS" below: this is the open legal question | under 1 MB (*estimate*) |
| Linux C library | musl, linked into the program, so the result runs on any Linux. | MIT | about 1 MB (*estimate*) |

For comparison, *measured*: the installed Rust toolchain on this machine is 1.3 GB, and the debug runtime archive Corvid links against is 467 MB before stripping.

Zig ships exactly this set (LLD, musl, mingw-w64 and macOS stubs) in one download, and has for years. That is the evidence it can be done, and its licence notices are the model for ours.

## Per platform

### Linux

The simplest. LLD plus musl gives a program with no dependence on the machine's C library.

**One cost.** A program linked this way cannot load a library while running. Corvid uses that for a program's own tools built as a library (`--with-tools-cdylib`) and for embedded Python. So the bundled link covers programs that need neither, and a program that needs one says so by name and uses the system compiler, as today. This is a narrowing to state in the reference and to widen later.

The runtime archive must be built for the musl target as well as the current one. Release builds grow by one archive per Linux architecture.

Not yet known: whether the local-model engines (`llama.cpp`, ONNX Runtime), which are C++ and need a C++ library at link time, build for musl. Slice 1 tests it. If one does not, the bundled link is offered without it and says so.

### Windows

LLD links against import libraries, which only name functions; the code is in the DLLs every Windows has.

**The choice.** Today's Windows release is built for Microsoft's toolchain (`x86_64-pc-windows-msvc`), whose start-up code and C library files come with Visual Studio and may not be redistributed outside it. The bundled link would use the other Windows toolchain (`windows-gnu`), whose equivalents are free to ship. The runtime archive must then be built for that target too.

Not yet known, and the first thing to test: whether every part of the runtime builds for that target, in particular the local-model engines (`llama.cpp`, ONNX Runtime), which are C++ and are usually built with Microsoft's compiler on Windows. If one does not, the bundled link is offered without it and says so.

### macOS

LLD links Mach-O programs and signs them ad hoc on Apple silicon, which the system requires.

**The open legal question.** The link needs stub files describing Apple's system libraries. Apple's SDK is licensed with Xcode and is not ours to redistribute. Zig ships stubs it generates. Before Corvid does the same, the owner should decide whether to rely on that precedent, take advice, or leave macOS on the system tools for now. macOS is also the system where the tools are least painful to get (`xcode-select --install`, one dialog), so leaving it for last costs least.

The Metal build of the runtime needs more frameworks (`Metal`, `Foundation`, `Accelerate`); the same question applies to each.

## What changes for the person

- `corvid run` and `corvid build` work on a machine with nothing else installed.
- The system compiler is still used when present and asked for, or when a program needs something the bundled link does not cover. One environment variable or `corvid.toml` line chooses; the default is the bundled linker.
- `corvid doctor` says which linker a build will use and why.
- A program that cannot use the bundled link is refused with the reason and the one thing to install. It is never linked in a weaker way without saying so.

## Cost

- **Download size.** Each platform's archive grows by roughly 30 to 40 MB (*estimate*), almost all of it LLD.
- **Release build time and size.** One or two more runtime archives per release (musl on Linux, `windows-gnu` on Windows).
- **Maintenance.** LLD is updated with LLVM releases; the import libraries and stubs change when the runtime starts calling a new system library, which the link step's own tests catch.
- **Licence notices.** A `THIRD-PARTY-NOTICES` file in each archive, with LLVM's, musl's and mingw-w64's texts.

## Decisions for the owner

1. **Order of platforms.** Recommended: Linux first (no legal question, least new code), then Windows (the biggest gain: Build Tools is the worst first hour), then macOS.
2. **macOS stubs.** Rely on Zig's precedent, take advice first, or leave macOS on Xcode's tools. Recommended: leave macOS last and decide then.
3. **Where LLD comes from.** Built from LLVM's source in our release pipeline (about an hour of build time per platform, full control), or taken from LLVM's own release archives (minutes, and we ship a binary someone else built, with its checksum pinned). Recommended: LLVM's release archives, pinned by checksum, with the source build as a later hardening step.
4. **Windows without Microsoft's toolchain.** Accept that the bundled link on Windows uses the `windows-gnu` runtime, which may at first lack a local-model engine. Recommended: yes, with the refusal by name.
5. **Download size.** Accept roughly 30 to 40 MB more per platform, or ship the linker as a separate download fetched on first native build. Recommended: in the archive. A first run that downloads is the problem this removes.

## Slices, once decided

1. Measure: build LLD and the runtime for the musl target, link the starter program, record real sizes. Replace the estimates above.
2. Linux: the bundled link, the refusal for programs that load libraries, `corvid doctor`, the release archive, and a CI job that builds and runs the starter in a container with no compiler installed.
3. Windows: the `windows-gnu` runtime and import libraries, the same CI job on a clean Windows runner.
4. macOS, after decision 2.
5. The README's install section loses its "what a native build needs" paragraph for each platform as it lands.

Each slice ships the test that proves the claim: a machine with no compiler builds and runs the README's program.

## Not in this proposal

- Prebuilt binaries of Corvid itself (item 26) and a prebuilt WebAssembly runtime (item 27). They are separate, and 26 comes first: a bundled linker is no use to someone who has to build Corvid from source.
- Cross-compiling (building a Windows program on Linux). The same parts make it possible later; nothing here promises it.
