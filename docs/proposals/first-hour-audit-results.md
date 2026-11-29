# First-hour audit results (B23)

One section per run. Each stumble: the step, what a newcomer saw, what nothing told them, and the fix. The plan is [first-hour-audit.md](first-hour-audit.md).

## Run 1: Linux (Ubuntu), Windows session, 2026-11-28

### Step 1, find and install: from the README

| # | What a newcomer saw | Fix |
| --- | --- | --- |
| 1 | The README's first code example declared a `server` block with no `traces:`, so copying it into a project failed with E0723 since L3. The scripts that added `traces: none` covered `docs/` and `examples/`, not the README. | Fixed: the example is now the shared-actions program, which needs no server. |
| 2 | The README's lead section said actions declared once were "next", with the old string-named `ui.assistant_action` as today's way. Shared actions (B10) and assistant authority (B11) are built, so the defining feature was presented as future work. | Fixed: the section shows the tour's whole shared-actions program (`identity`, `action` declarations with `assistants: allow` and `confirm`, `form_for` and `button_for`). The README now joins the book-snippet guard, so each of its Corvid blocks must compile; nothing compiled it before. |
| 3 | The install ends in red: "doctor reported issues", `XX cargo not found in PATH`, `XX rustc not found in PATH`, and 13 more lines of settings "not set". Nothing in a first run needs Rust or those settings, so a working install reads as a broken one. | The red Rust lines came from the stale release (main fixed them in fcb6baee), but main's doctor still listed a dozen unset settings one by one and ended "configure CORVID_MODEL and the credentials", which B21 made untrue. Fixed: doctor opens with "First run: OK ready, needs no account or key", lists later-only needs as `..` notes, puts unset settings on one line, and ends "Nothing to fix." It fails only on an invalid setting or a model without its key. The dead older copy of the checks is removed. |
| 4 | **The release the README installs is `corvid 0.0.1`, far older than `main`.** Its `corvid new` says to `pip install corvid-runtime` and scaffolds a Python tool, and `corvid run` fails at once: `agent greet expects 1 argument(s); corvid run cannot supply them yet`. Nothing built since reaches a person who installs from the README, including B21's first run with no key. | Needs the owner: a new release has to be published. Then this run is repeated against it. |

### Step 2, first project

Blocked by stumble 4: the published release cannot run its own starter. Repeated once a current release is published.

### Why the release was stale

The release workflow had failed on every platform since 2026-11-25: Linux built on Rust 1.88, which rusqlite 0.43 no longer supports, and the archive test still expected the output of three changes ago. Both are fixed, so nightlies build again (`CORVID_VERSION=nightly` in the install command). The README's default install still picks the latest stable release, `0.0.1`, until the owner publishes a new one.

## Run 1, continued: Linux (Ubuntu 24.04) against `nightly-2026-11-28-efa8c4c`

### Step 1, install

| # | What a newcomer saw | Fix |
| --- | --- | --- |
| 5 | **The install fails on stock Ubuntu.** The installer stops with `error while loading shared libraries: libpython3.11.so.1.0` and "On Debian 12, run 'apt-get install libpython3.11'". The `corvid` binary links Python 3.11's shared library, so it cannot start without it. Ubuntu 24.04 ships Python 3.12 and 22.04 ships 3.10, so neither can install it, and the Debian advice does not work there. The release check missed this because its Bookworm container installs `libpython3.11` explicitly. | Fixed by [Python on demand](python-on-demand.md): `corvid` links no Python, so it starts on stock Ubuntu, and loads Python only for `tools.py`. `corvid` starts with no Python, and Python loads only for a program with Python tools. A release check on stock Ubuntu 22.04 and 24.04 with no Python installed keeps it fixed. |

Steps 2 to 8 are blocked by stumble 5 on Ubuntu. They are repeated once Python on demand lands.

## Run 2: macOS, simulated clean environment, 2026-11-29

The Mac session ran this on an Apple Silicon Mac (macOS 26.5.2). A fresh account was simulated with `env -i`:
- an empty `HOME`;
- `PATH=/usr/bin:/bin:/usr/sbin:/sbin`;
- no keys and no Rust, Node or Corvid on the path.

The Mac has python.org's Python 3.12 and 3.13 frameworks, as many developers' Macs do.

The install command was the README's, with `CORVID_VERSION=nightly`.

### Step 1, install, against `nightly-2026-11-29-9b36df3` (5 s)

| # | What a newcomer saw | Fix |
| --- | --- | --- |
| 6 | **The install fails on a Mac unless it has python.org's Python 3.15 exactly.** The installer stages the binary, then prints `dyld: Library not loaded: /Library/Frameworks/Python.framework/Versions/3.15/Python` and stops with `error: staged corvid failed its version check`. The macOS `corvid` linked the framework the build machine had, so it cannot start without that exact version; this Mac's 3.12 and 3.13 do not help. The installer's last line says nothing about what to do. | Fixed by [Python on demand](python-on-demand.md) (`4b52b2e5`): no macOS binary links Python, and the release check refuses one that does. The installer now names the framework an older release needs and points to the latest release. |

Steps 2 to 8 are repeated against the first nightly that carries Python on demand.

### Step 6, the tour (found 2026-11-28 while adding a topic)

| # | What a newcomer saw | Fix |
| --- | --- | --- |
| 6 | `corvid tour --topic shared-actions`, which the README sends people to, fails. The REPL that plays a tour first refused `identity` and `action` as declarations, because its keyword list was a second copy of the file parser's and had fallen behind. | Fixed: the REPL asks the parser's own `at_decl_start`, the same rule a file follows, so every declaration a program may hold is accepted. |
| 7 | With that fixed, the same tour still stops: the REPL types an action's `by: Caller` parameter as a `String` input, so `button_for(archive_card, card, "Archive")` is refused as taking 2 inputs. A file never counts `Caller` as an input. | Fixed: the form checker told an action's caller apart by a span lookup, and each REPL turn's spans start again at zero, so an earlier action's `by: Caller` read another declaration's type. It now tells the caller apart by the declared type's name. `tour_plays.rs` plays both topics to the end. |
| 8 | Playing every tour topic, 18 of them stop before their end. **Seven** stop with "expected `agent` after constraint annotations" (dimensional-effects, provenance-propagation, cost-budgets, confidence-gates, replay-receipts, replay-quarantine, adversarial-tests): played a line at a time, an `@` annotation reaches the REPL before the declaration it belongs to. **Eleven** use `import "std:..."` (file-io, replay-safe-secrets, secrets, provenance-cache, governed-retrieval, mcp, deterministic-time, json, tables, sqlite, application-surface), and the REPL answers "imports are not supported in `corvid repl` yet". | Annotations fixed 2026-11-28: a turn's leading `@` lines now belong to the declaration below them (`is_single_line_turn`), and the seven topics play to the end, guarded by `tour_plays.rs`. The eleven topics with `import` fixed 2026-11-29: the REPL compiles its session as a file ([proposal](repl-as-a-file.md)), and `tour_plays.rs` plays every topic. |
