### The list after the reference's examples and the nightly's failures

**What changed in the list.**
- Item 78 is done: every page of the reference and the migration guide is in the docs example test (#485, #487, #488), and the launch check's pages gate passes.
- Item 42 says where the launch check stands: four gates pass, three are not built, and the release workflow holds a stable or beta release to it (#486), as the owner decided on 2026-12-10.
- Four items are filed, found while doing the above:
  - 81: an example marked as failing passes whatever makes it fail.
  - 82: the local-models examples need model files, so nothing checks them.
  - 83: no pull-request check builds for Windows on Arm.
  - 84: a failed nightly is noticed only when someone reads the runs.

**The nightly.** The scheduled release failed on 2026-12-09 and 2026-12-10. Two causes: the reading list's generated agent no longer matched its generator on Windows x64 (#489), and the runtime did not compile on Windows Arm (#490). Neither fix has run on its real target yet; the next nightly is the proof.

**Not tested.** This is a change to the list only. It is to merge after #488, since item 78 is true on `main` only then.
