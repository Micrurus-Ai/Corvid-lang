### The built playground says it is a module, so the release gate runs on an older Node

**Why.** The launch check's playground gate had only ever been run as four separate steps, never as the gate itself, because the machine that builds had no Node. It was reported as untested. Run for real, it failed at its second step.

**What was wrong.** The bindings are an ES module in a file named `corvid_browser.js`. Node 22 and later look inside a `.js` file and guess that it is a module. An older Node does not: it reads the file as CommonJS and fails on the first `export`, unless a `package.json` in some directory above says the files are modules. Pull-request CI passed because its runner's default Node is new enough. The release job, on a runner whose Node is older or a gate that builds into a temporary directory, would have failed the release at the launch check, on the day of the release.

**What changed.**
- *The build writes `package.json` with `"type": "module"` beside the bindings.* The built playground now says what it is, and loads under any Node, from any directory.
- *The pull-request job that builds the playground runs Node 20 on purpose*, so a playground that does not say what it is fails there, on every pull request, and not at a release.

**Decisions.**
- *Fix the artifact, not the gate.* The gate could have been made to build under the repository, or the release job pinned to a newer Node. Either would leave a built playground that only loads in the right place with the right Node. The artifact is what a host is given; it should not depend on where it sits.
- *One more static file is served with the playground.* It holds nothing but the module marker.
- *Three tiers.* A build fix; nothing to offer an assistant.

**Tested.** With Node 18 installed beside the Rust toolchain, the gate itself was run end to end: it failed before the fix at "check every example through the bindings", and passes after it, all four steps, ending in a headless browser. That is the first time the gate has run as one piece.

**Not tested.** The release workflow's own install steps (the bindings tool at the pinned version, a headless browser) still run only when a release is prepared: a manual run builds as a nightly, and the launch check is skipped for nightlies. The first tagged release is their first run.
