### Release 0.2.3 is published

**What happened.** The owner said to publish. The tag `v0.2.3` was pushed at the commit that set the version (`ec5cbd55d`), and the release workflow (run 49112566044) built all six platforms, passed the launch check with every gate held and none waived, and published the release with 14 files at 14:29 UTC on 2026-12-13. It is the latest stable release.

**The launch check on the release runner.** Its new setup steps (the WebAssembly target, the bindings tool at the pinned version, Node 20, a headless browser) ran there for the first time and worked. The playground gate, waived for 0.2.2, was held and passed.

**Checked after publishing.** In a fresh home directory with no API key: the public installer installed `corvid 0.2.3`; `corvid new hello` and `corvid run` ran on recorded answers; `corvid new board`, `corvid migrate up` and the seeding run worked as printed; and the served sign-in page linked Corvid's stylesheet, which was served as CSS.

**What changed here.**
- *`tests/compatibility/releases/v0.2.3`*: what the published 0.2.3 writes (a database, its migration state, two traces and what each run printed), captured with the published binary. Every later build must open that database and replay those traces.
- *The test that names the releases the collection must hold* now names 0.2.3.
- *The launch plan* says which release the AI tester and the five developers use.

**Tested.** The compatibility tests pass with 0.2.3 in the collection: the current build finds, migrates and reads the database 0.2.3 wrote, and replays its traces to the lines it printed.

**Not tested.** Installing on Windows and macOS from the published files; the release workflow's own install checks ran on those platforms, but nobody has installed 0.2.3 by hand there. The editor extension at 0.2.3 has not been installed.

**Next.** The AI tester's second run, on 0.2.3. Then the five developers, whom the owner finds.
