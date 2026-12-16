### The README's first example runs with no key

**Why.** The AI tester on 0.2.4 saved the README's 28-line service, ran its three commands and sent its first request, with no key, as the top of the README says is fine. The answer was `500`. The README said to set a key first and pointed to a page that covers only a `corvid new` project (issue #674, readiness item 149).

**Why the test did not see it.** The test that runs the README's steps gave the server a stand-in model. So it held the program and the commands, and not what a visitor with no key gets.

**What this change does.**
- "Run the example above" gives two small files to save beside the program: a `corvid.toml` that says answers are recorded, and one recorded answer for the message the README sends. It then says what happens to a message with no recorded answer, and how to ask a real model instead.
- The test saves those two files as the README prints them and sets no key, no model and no stand-in.

**Considered.** An environment variable on the `corvid serve` line is shorter, and is written differently in PowerShell; a file is the same on every system. Making recorded answers the default for a bare file with no key would hide a consequential choice (which model answers) behind silence, so it was not done.

**Tested.** Before: with the published 0.2.4 and no key, the README's steps as they were answer `500`, seen by the tester and again here. After: the same published binary with the two files answers `"Ticket 1 is Urgent"` and the refusal the README shows. The test passes on this branch's build. The launch check passes as a pull request runs it.

**Not tested.** Windows and macOS by hand; the test runs on all three in CI. A real model after deleting `corvid.toml`.
