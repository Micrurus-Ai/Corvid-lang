# A built library exports every function its header declares

Issue #1551. Found in the Windows run for #1538 (52274309486): `a_library_calls_python` failed in a host that asked a built library for `corvid_last_failure` and was told by Windows that the procedure could not be found.

**The cause.** The header a library is built with declares `corvid_last_failure` and tells a host to call it after any status but OK (added 2026-12-08). On Windows a library exports the functions its link names with `/EXPORT:`, from the list in `cdylib.rs`; the name was never added to it. On Linux and macOS a library exports every function, so nothing there showed it. A host on Windows could read no failure at all.

**What changed.** The name is in the list. A test builds the header for a small library, reads every `corvid_` function it declares, and asserts each is in the list the link exports, so the next function added to the header and not to the list fails on every platform, not only in a nightly Windows run. `corvid_last_failure` was the only one missing.

**Decision.** The list and the header are two texts about one thing. Making the list from the header would be the single source; the header's text is built for a person to read, with comments and types, and the list also holds names the header does not (the descriptor's data symbol, the approver's registration), so deriving one from the other is a larger change. The test holds them together instead, in the direction that breaks a host.

**Proof.** The test with the name taken out of the list fails naming it, and passes with it in (Linux, one run each). `a_library_calls_python` on Windows is the dispatched run's to show.
