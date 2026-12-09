### The README says what a native build needs, and the owner decided to bundle a linker

**Why.** A developer learned that `corvid build` needs a system C compiler when it failed. The error already says what to install and `corvid doctor` checks for it, but the install section said nothing (market readiness, item 25).

**What changed.** The README's install section now says what works as installed (`run`, `check`, `test`, `serve`, on the interpreter) and what a native build needs on Windows, macOS and Linux, and that Rust is not needed.

**Decision recorded.** On 2026-12-09 the owner decided that Corvid will bundle a linker, so a native build needs nothing else installed. The system compiler is used only to link: Corvid generates the machine code, and the runtime's C sources are compiled when Corvid itself is built. A proposal comes first (sizes, licences, the startup and system-library files each platform needs), then Linux, Windows and macOS in that order, keeping the system compiler as a fallback.

**Found.** The README's package-manager section says no manifest exists and all of them are for after v1.0, while Homebrew and Scoop manifests have been published since v0.2.0. Not rewritten here, since what each manager installs today was not checked from this machine; filed on the list under item 36.
