# A host's tool is not replaced when a library starts

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A tool a host registers with `corvid_register_tool` before its first call into a Corvid library is now the one that runs.** Before, the library's first call registered the tools built into it under the same names, replacing the host's, so the host's tool was never called. A host's registration now wins whether it is made before the first call or after.

**What to do:** nothing; build the library again on this release.
