### `corvid --help`, in groups

**Why.** The sixth of the seven limits the owner asked to remove before private testing (market readiness item 130, from the second AI tester). `corvid --help` listed fifty-eight commands in one block, in the order they were added, with descriptions that ran off the line.

**What this change does.**
- The first help page lists the same commands under ten headings, in the order a person meets them: Start, Write and check, Run, Database and background work, AI calls, People and approvals, Packages and capabilities, Ship, Proof of what was built, Maintain.
- Each command shows the first sentence of what it does. Its full help is on its own page, unchanged.
- One table in `cli/help_groups.rs` says which group a command is in. A command in no group is still listed, under "Other", so a new command is never missing from the help; a test fails until it has a group.
- Nothing is hidden, renamed or removed.

**Decisions.** In the proposal: group, do not hide (a short first page that makes a person guess whether a command exists is worse); do not rename into families before launch (it breaks every script and document that names a command).

**Found while doing this.** The test that asks every command for its help found the commands by reading the first page's `Commands:` block. With that block gone it would have found none and passed, checking nothing. It now reads the groups, and still asks all fifty-eight.

**Using all three tiers.** Nothing tier-specific; the groups do follow the three.

**Tested.** A new test: the ten headings in order, no `Commands:` block and no "Other", each command once, `new` under Start and `serve` under Run, one sentence a command, `corvid help` the same page, a command's own help unchanged. Unit tests: every command in exactly one group and every grouped name a command; the first sentence; an ungrouped command still listed. The no-internal-names test and the CLI reference test pass.

**Not tested.** How the page wraps in a narrow terminal; a few first sentences are longer than a hundred characters.
