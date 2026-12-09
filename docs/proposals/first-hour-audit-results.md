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

## Run 3: macOS, simulated clean environment, against `nightly-2026-11-29-9d7d4ec`

The Mac session, 2026-11-29, on the same Apple Silicon Mac (macOS 26.5.2), simulated the same way as run 2:
- `env -i`, an empty `HOME`, `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, `SHELL=/bin/zsh`;
- no keys, and no Rust, Node or Corvid on the path;
- VS Code installed as an app, its `code` command not on the path, as on most Macs.

The install command was the README's, pinned with `CORVID_VERSION=nightly-2026-11-29-9d7d4ec`. This nightly has Python on demand, so stumble 6 is gone: the binary starts.

| Step | Time | Result |
| --- | --- | --- |
| 1. Install | 7 s | Installs; `corvid doctor` ends "Nothing to fix." |
| 2. First project | under 1 s | Greeting and the AI step's summary, with no account or key, once the shell finds `corvid` (stumble 9). |
| 3. Change it | | The refusal names `corvid run --live --record`. The live half was not run, because it needs a provider key and is billed. |
| 4. Editor | | The extension installs once the installer finds VS Code (stumble 10). The language server reports a type error on the right line, and go to definition lands on the declaration. Highlighting was not watched in the editor window. |
| 5. A served app | | `corvid serve` serves the page; an edit does not show on reload (stumble 13). |
| 6. The tour | | Three topics play to the end (stumble 14). |
| 7. Wrong on purpose | | Type error and missing `traces:` are clear; the budget error was not (stumble 12). |
| 8. Ship | | `corvid ship --plan` is readable, but refuses the web starter (stumble 15). |

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 9 | 2 | **A new terminal does not find `corvid`.** The installer said "Adding … to PATH in shell rc files", but it only edits startup files that already exist, and a new macOS account has no `~/.zshrc`, so it changed nothing and said nothing. | Fixed: when none exists, the installer creates the one the login shell reads (`~/.zshrc` for zsh, `~/.bash_profile` for bash on macOS, `~/.bashrc` on Linux, `~/.profile` otherwise), and warns if it still changed none. One list drives both adding and removing the lines. `test_upgrade.py` installs into an empty home for each shell, sources the file and runs `corvid`, and uninstalls; the old installer fails it. |
| 10 | 4 | **The editor extension is not installed on a Mac with VS Code.** The installer looks for `code` on the path, and VS Code's command lives inside its app until the person runs "Install 'code' command in PATH". It said "No supported editor CLI found". | Fixed: on macOS the installer also looks inside the app (`/Applications` and `~/Applications`) for VS Code, Cursor, VSCodium and Windsurf. When it finds none, it says how to install from inside the editor. `test_upgrade.py` covers it on macOS. |
| 11 | 4 | The extension starts `corvid-lsp` from the path, so an editor that was open while Corvid was installed cannot start the language server until it is restarted. | Fixed: the extension takes `corvid-lsp` from the path first, then from `$CORVID_HOME/bin` and `~/.corvid/bin`. |
| 12 | 7 | **The budget error did not say the cost or the budget.** It read "effect constraint violated in agent `main`" and "relax the `@cost` constraint", though the program wrote `@budget`. The checker's message held "cost: $0.150 > $0.100 budget (path: …)", but the renderer cut every headline at its first colon and dropped the rest. | Fixed: what a headline leaves out is shown as a note, for every diagnostic, and the hint names the dimension ("raise the declared `cost` limit"). Also "produce a `Int`" now reads "an `Int`" in every such message. |
| 13 | 5 | An edit does not show on reload: `corvid serve` reads the program once, and nothing says to restart it. | Fixed 2026-11-29: `corvid serve`'s banner says "restart `corvid serve` to pick up edits to the source". Reload on edit stays part of `corvid dev` (roadmap 52n). |
| 14 | 6 | Each topic ends at a `>>>` prompt with nothing to try next, and the header shows internal labels ("Roadmap: Phase 20d", "Test: crates/… tests"). The budget topic loads a program within its budget, so nothing visible happens. | Fixed 2026-11-29: a topic's card shows its title, pitch, "Learn more:" and "Not yet:", without the roadmap and test paths, and loading ends with a "Try" line named from the topic's own declarations (`:inspect <a declaration>`, `:cost <an agent>`, or an expression). A suggestion written for each topic, such as the edit that makes the budget refuse, is filed. |
| 15 | 8 | `corvid ship --plan` refuses the web starter because it "answers model calls from recorded answers", but the starter has no model calls: `corvid new --web` writes `answers = "recorded"` and an answers file it does not need. | Fixed 2026-11-29: `corvid ship` refuses recorded answers only for a program that calls a prompt (`ProgramRequirements::calls_models`), and the plan says "the app calls no model" otherwise. The `--web` and `board` starters, which call no model, no longer get `answers/` or the `[models]` table. `ship_plan.rs` covers both. |
| 16 | 3 | A runtime error prints byte offsets (`error: [384..425] prompt ...`) instead of a file and line. The interpreter's spans do not say which file they are in, so mapping them to the program's own file would point at the wrong line for an error in an imported module. | Fixed 2026-11-29: an interpreter error records the agent it arose in, the program's IR maps each imported module's agents to their file (`IrFile::agent_sources`), and `corvid run` shows `file:line:column`, the line and a marker under the span (`corvid_driver::run_error`), in the module's own file for an error there. One `corvid_ast::line_column` replaces the MCP server's copy, which also could slice inside a character. The other copies (`corvid-driver` twice, `corvid-browser` twice) are filed. |

Repeated after these fixes reach a nightly, as FH-4.

## Run 4: Linux (Ubuntu 24.04), a fresh container, against `nightly-2026-11-29-9d7d4ec`

Run by the Windows session on 2026-11-29 in a fresh `ubuntu:24.04` container with only `curl` (podman), following the plan's steps 1, 2, 3, 6, 7 and 8. Steps 4 and 5 (editor, browser) need a desktop and were covered by the macOS run.

What worked:
- **Install:** after the install, `corvid` runs in a new shell.
- **Doctor:** `corvid doctor` says the first run is ready and names every optional piece with how to get it, including the Python shared library (`libpython3.12t64`) on a machine without one.
- **First project:** `corvid new notes && corvid run` prints the greeting and the AI step's summary with no account or key, in 0.02 seconds.
- **Changing it:** after an edit, the refusal names `corvid run --live --record`.
- **The tour:** topics play to the end.
- **Mistakes:** the type error names the line and the fix.
- **Ship:** `corvid ship --plan` is readable.

| # | Step | What happened | Fix |
| --- | --- | --- | --- |
| 17 | 1 | **`CORVID_VERSION=nightly` installed the day's oldest nightly.** The installer took the first `nightly-*` tag in GitHub's release list, which GitHub orders by tag name, so with three nightlies on one date it took `eda7782` (11:11), not `9d7d4ec` (19:15). The tour then lacked a topic the README names. | Fixed: `install.sh` and `install.ps1` pick the nightly with the latest `published_at`. `install/test_newest_nightly.py` runs `install.sh`'s own selection on a list ordered as GitHub orders it, in the installer workflow. |
| 18 | 1 | **The README's install command installs an old build.** As written, it installs `latest`, the newest stable release, which is the old `corvid 0.0.1`. Its `corvid doctor` fails on a fresh machine ("cargo not found"). | Fixed by the launch: publishing `v0.2.0` makes it `latest`. Until then the README's command is right for the launch and wrong for today, and nothing should change it. |
| 19 | 7 | The missing-`traces:` error said recording each request "is on the roadmap (lineage L3b)", but the `traces:` block that records them is built. | Fixed: the message offers both (`a traces: block to record them, or traces: none`), and the hint shows a block that compiles (`location: env("TRACE_DIR")`, `keep: 720 hours`). |
| 20 | 1 | Found with run 4's installer work: an unknown `CORVID_VERSION` fell through to the source build and died inside `git clone` ("Remote branch … not found"), and the installer workflow's smoke jobs relied on a made-up tag to force a source build. | Fixed: both installers refuse a version that is neither a release nor a tag by name, before cloning (`… has no release or tag named …; check CORVID_VERSION, or use latest or nightly`). The smoke jobs build from source with `--from-source` / `-FromSource` and the newest nightly, and the Linux job checks the refusal. |

## Run 5: Linux, a CLI built from `main` at `9b1be216`, 2026-12-07

Run by the Windows session in an empty `HOME` with no provider key and no `CORVID_MODEL`. It was made against a source build because no current nightly existed: the scheduled release build had failed since 2026-12-01 (stumbles 21 to 24). So step 1, install, is not covered, and timings that depend on the build kind are not recorded. Steps 2, 3, 5, 6, 7 and 8 were run; step 4, the editor, needs a desktop.

What worked:
- **Doctor** says the first run is ready and lists every optional piece with how to get it.
- **First project:** `corvid new notes && cd notes && corvid run` prints the greeting and the summary with no key; the second run takes 0.1 s. `corvid test` passes, `corvid trace list` lists both runs, and `corvid replay` prints the first run's timestamp.
- **A changed question** is refused, naming the prompt, the command that records an answer, and the file it is kept in.
- **A served app:** `corvid new site --web`, `corvid check`, `corvid test` and `corvid serve` work, and `GET /` answers the page.
- **The tour:** `shared-actions`, `dynamic-fan-out` and `cost-budgets` each load and open their prompt.
- **Wrong on purpose:** a type error, a `server` with no `traces:` and a `@budget` exceeded each name the problem and the fix.
- **Ship:** `corvid ship --plan` refuses a project that answers from recorded answers and says what to set.

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 21 | 1 | **No current build to install.** The newest nightly was six days old: the release build had failed every day since 2026-12-01 on five of six platforms, and nothing showed it. | Fixed 2026-12-06 and 2026-12-07 (stumbles 22 to 24, and the reading-list check). Filed: the scheduled run opens an issue when it fails (backend roadmap, launch section). |
| 22 | 2 | **On stock Ubuntu the first `corvid run` failed:** "`cc` (linker) is not installed … Without one, `corvid run` runs the program with the interpreter". The message promised a fallback the tool did not make. Found by the release check's clean container. | Fixed: `corvid run` runs the program on the interpreter and says what to install. `corvid build` and `--target native` still need the compiler. |
| 23 | 2 | On macOS `corvid build` failed to link: `Undefined symbols: _MTLCreateSystemDefaultDevice`. | Fixed: the link names Metal when the runtime has the GPU model engine. Shown by an unpublished release run on both macOS targets. |
| 24 | 5 | The reading-list example did not compile: one served file imports another, and both declare `traces:`. | Fixed: an imported module that is itself a served program keeps its declaration; the importing program's is the one read. A test compiles the example on every pull request. |
| 25 | 3 | **The quickstart's "connect a model" step failed as written.** It said to set a provider's key and run `corvid run --live --record`. With a key and nothing else, the run stops: "no LLM model configured. Set CORVID_MODEL, …". A key alone does not choose a model, and neither the chapter nor the message said so; the message did not mention keys at all. | Fixed: the chapter sets the key and `CORVID_MODEL` together, with the PowerShell form. The message names both and says why a key does not choose a model. Corvid still never picks the model you pay for. |
| 26 | 3 | After changing the notes, the native run's refusal named the prompt twice: "prompt `summarize`: prompt `summarize` has no recorded answer". | Fixed: a reason that already opens with the prompt's name is not named again (one function, every native prompt failure). |

Still to do: this run again against a published nightly, install step included, on Linux and on Windows (FH-1, FH-2), once the release build publishes one.

## Run 6: the candidate archives of a passing release build, Linux and Windows, 2026-12-07

Run by the Windows session against the archives an unpublished release run kept (`e087834`, the build that first passed on all six platforms). Each archive was unpacked into a clean place and put on the path: Linux x64 in a fresh `ubuntu:24.04` container with no C compiler, and Windows x64 on a Windows Server machine with no Visual Studio Build Tools, no provider key and no `CORVID_MODEL`. **This is the first run on Windows.** It does not go through the installer scripts, which fetch only a published release, so step 1 is still open on both.

What worked, on both systems: `corvid doctor`; `corvid new notes && cd notes && corvid run` (the greeting and the summary, with no key, in under half a second); a second run; `corvid test`; `corvid trace list`; a changed question refused with the command that records an answer; `corvid new site --web`, `check`, `test` and `serve`, with the page answered over HTTP; `corvid tour --list` and a topic; a pure program run with no compiler; `corvid build` refused with what to install; `corvid ship --plan` refusing recorded answers.

The no-compiler fallback (stumble 22) is what made the first run work on both: neither machine has a C compiler, as most newcomers' machines do not. Before it, the first `corvid run` failed on both.

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 27 | 1 | `corvid --version` prints `corvid 0.0.1` in a build that is to be released as `0.2.0`, and the release workflow refuses a tag that disagrees with the package version. | The workspace version is set to `0.2.0` in its own change, which the tag needs first. |
| 28 | 1 | On Windows, `corvid doctor` said how to get Python's shared library with `sudo apt install libpython3.12t64`. | Fixed: the hint names this system's way (`winget` or python.org on Windows, Homebrew or python.org on macOS, `apt` on Linux). |
| 29 | 2 | With no C compiler, every `corvid run` printed a line as long as the install instructions for one. | Fixed: one short line that points at `corvid doctor`, which already says how. |

Still to do: the installer scripts against a published build on Linux and Windows, the editor step, and macOS.

## Run 7: the installers against `nightly-2026-12-07-dbed2d1`, Linux and Windows, 2026-12-07

The first nightly since 2026-11-30, and the first build that calls itself `0.2.0`. Run by the Windows session with the README's install commands and `CORVID_VERSION=nightly`: on Linux in a fresh `ubuntu:24.04` container holding only `curl`, and on Windows with `CORVID_HOME` pointed at an empty directory and the profile and editor steps turned off, so the machine it ran on was left alone. This covers step 1, which runs 5 and 6 could not.

What worked:
- **Linux install:** 31 seconds from the command to "Corvid installed". A new shell finds `corvid`, and `corvid --version` prints `corvid 0.2.0 (dbed2d1, 2026-12-07)`.
- **Windows install:** the installer resolves the newest nightly, downloads and unpacks it, runs `corvid doctor` and prints how to use the installation. `corvid --version` prints `0.2.0`.
- **After the install, on both:** doctor (with this system's own hints), the first project and its AI step with no key, `corvid test`, the web starter's `corvid check`, and `--live` with no model named answering with what to set.
- **With a compiler added on Linux** (`gcc`): `corvid run` builds and runs the starter natively, and `corvid build` writes `target/bin/main`.

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 30 | 1 | **The Windows download shows nothing while it runs.** The archive is 228 MB. On the slow link this ran on it took nine minutes, with "Downloading corvid-x86_64-pc-windows-msvc.zip" as the only line. On a fast link it is under a minute, but a newcomer cannot tell a slow download from a hung one. | Fixed 2026-12-07. It was not the link: Windows PowerShell's progress bar slows a large download many times over. The installer says the size and downloads with the bar off: 17 seconds where it had taken 510. |
| 31 | 2 | **With a C compiler, the first `corvid run` is silent for about ten seconds** while it links the starter against the runtime; without one it answers in 40 ms. Later runs are fast. | Fixed 2026-12-07: a build that takes more than a second and a half says so in one line. |

Neither stops a newcomer, so neither is fixed before this record is written. Still to do: the editor step, and macOS, where the release build's own install-and-run check on both macOS targets is the evidence while the Mac session is off.

## Run 8: the stable release `v0.2.0`, Linux and Windows, 2026-12-07

`v0.2.0` was tagged on `dbed2d1` and published at 15:13 UTC, after the release build passed on all six platforms. Run by the Windows session with the README's install commands exactly as written, with no version override: on Linux in a fresh `ubuntu:24.04` container, and on Windows into an empty `CORVID_HOME` with the profile and editor steps off.

What worked:
- **Linux:** installed in 28 seconds, `corvid 0.2.0 (dbed2d1, 2026-12-07)` in a new shell, then doctor, the first project and its AI step with no key, `corvid test`, `--live` with no model named answering what to set, the web starter, and with `gcc` added a native run and `corvid build`.
- **Windows:** installed `corvid 0.2.0`, then doctor, the first project and its AI step, `corvid test`, `corvid trace list`, `--live` with no model named, the web starter's `check` and `test` and its page served over HTTP, and the tour.
- **The release page:** six platform archives, a bill of materials for each, checksums and the notes. **Homebrew:** the formula was moved to 0.2.0 by the release.

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 32 | 1 | **`scoop install corvid` installs 0.1.0.** The release updates Homebrew but not the Scoop bucket; the workflow's comment said Scoop's bot would, which is true only of Scoop's own buckets. | The bucket's manifest is changed by hand for this release, on the owner's go-ahead (it is another repository). Filed: a job that does it at every release (backend roadmap, launch section). The workflow's comment now says what is true. |

Still not covered: the editor step, and macOS beyond the release build's own install-and-run check on both macOS targets.

## Run 9: the stable release `v0.2.0`, macOS, 2026-12-08

Run by the Mac session on an Apple Silicon Mac (macOS 26.5.2) with Xcode installed and its Command Line Tools at 16.3, against `v0.2.0` as published. A new account was simulated as in run 3: `env -i`, an empty `HOME`, `PATH=/usr/bin:/bin:/usr/sbin:/sbin` and `SHELL=/bin/zsh`, with no keys and no Rust, Node or Corvid on the path. Each step ran in a new login shell of that account. The install command was the README's, exactly as written, with no `CORVID_VERSION`.

| Step | Time | Result |
| --- | --- | --- |
| 1. Install | 38 s | Downloads the 209 MB archive, adds `~/.corvid/bin` to a new `~/.zshrc`, installs the editor extension, and `corvid doctor` ends "Nothing to fix." A new shell reports `corvid 0.2.0 (dbed2d1, 2026-12-07)`. |
| 2. First project | 1 s | `corvid new notes && cd notes && corvid run` prints the greeting and the AI step's summary with no account or key. The run is native: the binary is built and cached. Building it takes about a second, under the 1.5 s threshold, so the "building this program's native binary" line correctly does not show. |
| `corvid build` | under 1 s | Links `target/bin/main` against Security, CoreFoundation and Metal (#320 confirmed on a real Mac); the binary runs. Run on its own, it stops at the AI step (stumble 33). |
| 3. Change it | | An edited question is refused with `corvid run --live --record` and the answers file. `--live` with no model named says what to set. The live half was not run: it needs a provider key and is billed. |
| 4. Editor | | Checked through the extension's own parts rather than by watching the window: the extension (installed into the account's `~/.vscode`) claims `.cor` and ships the TextMate grammar, and `corvid-lsp` from `~/.corvid/bin`, driven over the language server protocol as the editor drives it, reports a type error on the right line (18) with its hint and answers go to definition on the declaration (line 12). The extension reported version 0.0.1 (stumble 38). |
| 5. A served app | | `corvid new site --web && corvid serve` serves "Hello, Corvid!" on port 8080, and the banner says to restart for edits. `CORVID_PORT` is not read by `corvid serve` (stumble 34). |
| 6. The tour | | `--list` shows the topics; `approve-gates`, `cost-budgets` and `model-routing` each load and end with a "Try this" line. `:quit` did not leave (stumble 36). |
| 7. Wrong on purpose | | A type error (E0207), a served program with no `traces:` (E0723) and a `@budget` exceeded (E0250, with the cost, the budget and the path) each name the problem and the fix. |
| 8. Ship | | `corvid ship --plan` for the web starter: "Ready: nothing would stop this deploy." For the notes starter it says recorded answers are refused for a deploy. |
| Homebrew | 24 s | The tap's formula reads 0.2.0 and its macOS checksums match the release's `SHA256SUMS.txt`, but `brew install micrurus-ai/corvid/corvid` stopped before installing (stumble 37). The tap was removed afterwards. |

| # | Step | What a newcomer saw | Fix |
| --- | --- | --- | --- |
| 33 | build | **The starter's built binary stops at once:** "no model is named, so there is none to ask". `corvid run` answers its AI step from `answers/`, but a binary run on its own asks a live model, and `corvid build` said nothing about the difference. | Fixed: `corvid build` notes, when the project answers from recordings and the program calls a model, that the binary asks a live model, and how to run it either way (`CORVID_RECORDED_ANSWERS_DIR=<answers>`, or `CORVID_MODEL` and a key). `building_a_project_with_recorded_answers_says_how_to_run_the_binary` builds the starter, reads the note and runs the binary from the recordings. |
| 34 | 5 | `corvid doctor` lists `CORVID_PORT` under "Settings", but `corvid serve` does not read it; only a server built with `corvid build --target=server` does (`corvid serve` takes `--port`). | Fixed: the heading reads "Settings for a server built with `corvid build --target=server`", and the debugging guide says `corvid serve` takes `--port`. |
| 35 | 1 | `corvid doctor` checked the shape of `CORVID_TOKEN_KEY`, which nothing reads. It was added for an encrypted token store planned in Phase 37; the store that shipped (C3) seals tokens under the key the identity block declares. Someone who set it could believe their connector tokens were encrypted by it. | Fixed: doctor no longer checks it; the guide no longer names it. `doctor_does_not_check_a_token_key_nothing_reads`. |
| 36 | 6 | **`:quit` does not leave the tour.** It printed "replay mode is not active", since `:quit` meant leaving a replay; only Ctrl-D left. | Fixed: `:quit`, `:q` and `:exit` leave the REPL outside a replay (inside one, `:quit` still leaves the replay), and the tour's last line says "`:quit` or Ctrl-D leaves". `quit_outside_a_replay_leaves_the_repl`. |
| 37 | Homebrew | **`brew install` refuses on a Mac whose Command Line Tools are not current**, with "Your Command Line Tools are too outdated", though the README installer and `corvid build` work on the same Mac. The formula installs the release archive by `url`, which Homebrew treats as a source build. | Filed (launch section): publish bottles or a cask so `brew install` needs no toolchain, and test the tap on a runner with older tools. |
| 38 | 4 | The installed editor extension reports version 0.0.1 in a 0.2.0 release; its `package.json` was never bumped. | Fixed: the extension is 0.2.0, and `install/package_release.sh` stops when the extension's version differs from the workspace's, so the two cannot drift again. |

**Run 10, 2026-12-08: the published v0.2.1.** The README's default install on Windows (25 s) and in a clean `ubuntu:24.04` container (19 s) gives `corvid 0.2.1 (3d91aff)`. Steps 1 to 3 pass on both; on Linux, with a compiler added, `corvid run` builds natively and `corvid build` produces the binary. No new stumble. macOS was not run on the published release.

Still not covered on any OS: the editor step watched in the VS Code window (highlighting as drawn, the error shown on save), and the live half of step 3.
