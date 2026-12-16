### Hold every build to what the published 0.2.4 wrote

**Why.** 0.2.4 was published on 2026-12-16 with the owner's word. The stability page promises that data and traces written by a release are read by every later one, and that promise is held by keeping what each published release wrote.

**What this change does.**
- `tests/compatibility/releases/v0.2.4/` holds what the published 0.2.4 wrote when it ran the fixed program: its database, migration and migration state, two traces and the lines it printed. It was captured with the binary the public installer fetched, not one built here.
- The test that the collection holds every release so far names 0.2.4.
- The 0.2.4 notes gain one known limit, also added to the published release page: run one server process on a data directory, because two can both run an approved request (#666, found the day of the tag).

**Checking the published release.** Installed with the public installer into a home of its own, with no key set: `corvid --version` says 0.2.4; `corvid new hello` and `corvid run` print the answer; `corvid new board` makes the board with its database and cards, and `corvid check` reports no errors; served with `--dev-sign-in`, a browser's request is sent to sign in, the development sign-in sets both cookies without `Secure`, and the server prints the line saying so.

**Tested.** The three compatibility tests pass with 0.2.4 in the collection: its database is found migrated and its row read, and its traces replay to the lines it printed.

**Not tested.** The published release on Windows and macOS by hand; the release workflow built and smoke-tested all six platforms. Safari, still, by a person.
