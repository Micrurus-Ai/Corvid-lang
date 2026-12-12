### Every curated example checks clean in the browser checker

**Why.** The playground (launch spotlight 8) shows the `corvid tour` examples through the browser checker. No test held that the examples check clean there, and nine of the 53 did not: each imports the standard library, and the single-file browser checker refused every import. A visitor who opens an example and sees an error concludes the example is broken.

**What changed.**
- A new crate, `corvid-std`, embeds the standard library's source once. The compiler (`corvid-driver`) and the browser checker (`corvid-browser`) both read it, so they cannot resolve `import "std:io"` to different text. The embedding script moved from the driver with it.
- The browser's project loader resolves `std:` imports from that source.
- A single file that imports is checked as a project of one file, so a standard import resolves and an import of another file says that file is not there.

**Decisions.**
- *One copy of the standard library, lifted, not a second embedding in the browser crate* (single source of truth).
- *The single-file entry no longer refuses imports wholesale.* The old message told the visitor to install Corvid to use any import; a standard import is ordinary code and now just works.

**Three tiers.** Backend and AI: the examples are the ones the tour plays. Frontend: the browser checker reads the same standard library as the compiler. Assistant: not involved.

**Tested.** A new test checks every example in the browser checker; it failed on nine before and passes on all 53. A single file importing the standard library checks clean, a missing standard module and a missing file are each reported, and the diagnostic names no path. The compiler's unit tests (271), the starter, tour and gallery tests, and the new crate's own test pass. The browser checker builds for `wasm32-unknown-unknown`: 5.5 MB, 1.8 MB compressed, inside CI's 8 MB budget.

**Not tested.** The checker was not loaded in a browser: there is no page yet. The browser checker still skips the lowering stage, so two diagnostics `corvid check` gives are missing there; that is the next slice.
