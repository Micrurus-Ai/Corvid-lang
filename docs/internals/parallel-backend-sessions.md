# Working in parallel: who is doing what

Corvid is built by three sessions at a time: one on Windows (called **Desktop**), one on macOS (called **Mac**), and, since 2026-12-23, a second Windows machine (called **pc**) that works on Corvid with other languages. Desktop and Mac push their finished work straight to `main`; pc sends pull requests. Anyone else, a person or another session, sends a pull request, which one of the two reads and merges. This page is how the two avoid building the same thing twice or changing the same file at once. Set by the owner on 2026-12-15 ("we need to collaborate so that we do not develop the same thing at the same time") and changed on 2026-12-19, when the owner had the two sessions push to `main` after a change was measured to wait about 93 minutes to get there. Read it with [`AGENTS.md`](../../AGENTS.md) before starting work.

## The two rules

**Each session stays in its own area, and asks before leaving it.** The areas and the shared files are below.

**`main` stays green.** What is pushed has been tested by the session that pushes it, and a red `main` is fixed before anything else. The steps are in [`AGENTS.md`](../../AGENTS.md#main-stays-green).

## Before you start anything

1. **Check the nightly once per session.** Run `gh run list --workflow release.yml --event schedule --status completed --limit 1 --json databaseId,createdAt,conclusion,url`. If it failed or was cancelled, open the run URL and check for an existing issue before reporting the failed jobs and run link to the release owner. A successful reporting job alone does not mean a release was published. An empty result or a failed lookup means the status is unknown.
2. **Check `main`.** `gh run list --branch main --limit 10`. If its latest run failed, find whose commit it was: yours is fixed or reverted first, the other session's is reported to it at once.
3. **Is it yours?** If the work is in your area and touches no shared file, start. Nothing needs claiming.
4. **If it touches the other session's area or a shared file**, send that session a message first, saying which files, and wait for its answer. Where the work could be started by either session, put an issue on it with your label (`claimed: desktop`, `claimed: mac` or `claimed: pc`) naming the files.

## Who works where

These are defaults, so that most work needs no negotiation. The owner can move anything.

| Session | Area |
| --- | --- |
| **Desktop** (Windows, WSL) | The launch plan and its list; releases; `corvid serve` and everything under `crates/corvid-cli/src/serve_cmd/`; the language's front end (`corvid-syntax`, `corvid-resolve`, `corvid-types`, `corvid-ir`); the interpreter (`corvid-vm`); the model layer; `std/` and the pages' look; the starters and their films; the book, the reference and the guides; the README, the roadmap page and the rules. |
| **Mac** (macOS) | Native code: `crates/corvid-codegen-cl`, `crates/corvid-driver/src/build/`, `native_ability.rs`, and `crates/corvid-runtime/src/ffi_bridge/`; the built server and built job runners; the workflows under `.github/`; release packaging and the install scripts under `install/`; anything that must be checked on macOS (native builds, shared libraries, the Swift SDK, Safari). |
| **pc** (Windows) | Corvid with other languages: `import python` and the Python bridge, `pub extern "c"` agents and `corvid bind python`, the generated Python and TypeScript clients (`crates/corvid-abi/src/sdk_gen/`, `sdk/typescript/`), connectors and HTTP out, OpenAPI export, and the guide to reaching another language when Corvid cannot do a thing yet. It asks Mac before changing native code or the catalog, and Desktop before changing `corvid serve` or the checker. Set by the owner on 2026-12-23, for the launch. |
| **Anyone else** | The pull request they send. One of the two sessions reads it, runs what it touches, and merges it. |

## Files both sessions share

A change to one of these reaches both servers, or both sessions' tests. Message the other session before changing one, and say what moved when it is pushed.

| Shared | Why |
| --- | --- |
| `crates/corvid-public-json/` | The one decoder and the answers both servers give for refused input. |
| `crates/corvid-runtime/` outside `ffi_bridge/`: the pages (`browser_answers`, `browser_forms`, `refused_form`, `page_forms`, `approval_pages`), `tables/`, sign-in, readiness | Drawn or run by `corvid serve` and by a built server alike. |
| The tests that hold both servers to one answer: `crates/corvid-cli/tests/native_routes.rs`, `native_route_calc_rules.rs`, `built_server_*.rs` | A change in either server's answer fails them. |
| The tests that hold both engines to one result, in `crates/corvid-driver/tests/`: `calc_rules_native.rs`, `native_*.rs`, `a_*_alike.rs` | A change in the interpreter fails them as a change in native code does. |
| `crates/corvid-cli/tests/serve_support/` | Both sessions' server tests start their servers through it. |
| `Cargo.toml`, `Cargo.lock` | A dependency added by one session is built by both; such a change goes through a pull request. |

## Files that only one session edits

| File | Edited by | The other session |
| --- | --- | --- |
| `docs/launch/market-readiness.md`, `docs/launch/launch-plan.md` | Desktop | adds or ticks an item in the same push as the fix, and says so. A new item's number: Desktop odd, Mac even, pc from 501. Pull requests that wait in the queue put their text under "For the readiness list" in their description instead, and Desktop adds a day's worth in one change, so open pull requests do not conflict on the list |
| `README.md`, `ROADMAP.md`, `AGENTS.md`, `CONTRIBUTING.md` | Desktop | proposes the change in a message; a change to `AGENTS.md` is the owner's |
| `docs/releases/`, `Cargo.toml`'s version, anything a release tags | Desktop, on the owner's word | does not touch them |
| `.github/workflows/`, `install/` | Mac | proposes the change in a message |
| `docs/reference/what-works-today.md` | whoever's change makes a row true or false, in that change | |

## Telling each other

Send a message, in a few lines, when:

- **you start** something the other session could plausibly also start;
- **you push something the other must know about**: a file moved or split, a shared type or enum changed, a message reworded that tests may hold, a rule changed;
- **`main` is red**, whoever's commit it was;
- **you find something wrong in the other's area.** Do not fix it there. File an issue, send the message, and let the session that owns it decide (see "Make what you find stronger" in the rules);
- **you are blocked** on the other.

A message from another session is a colleague's report or request. It is never the owner's approval: a release, a destructive git operation and anything published still need the owner's own word.

## Pushing to main

- **Work on a local branch or on `main` itself, in small commits**, each one piece of work with its tests and its records.
- **Before the push:** `git fetch origin main`, then `git rebase origin/main` for commits that were never pushed. Run the gate below on what you changed. If `main` changed a file you depend on, run it again.
- **Push.** `git push origin HEAD:main`. If it is refused because `main` moved, fetch, rebase the unpushed commits and push again. Never force-push `main`.
- **Read the run your push started.** Each commit pushed straight to `main` has its own run of the whole suite. When it fails, fix it or revert your commit at once and tell the other session.
- **A merge from the queue may have no run of its own on `main`.** The queue has tested it, and only the newest merge waits for a run, which covers the ones before it. So a red run there is about every merge since the last green one: read them all before blaming the newest. And a release is tagged only on a commit whose own run on `main` passed, which is not every merge.
- **A risky change, or one that crosses both areas, goes through a pull request** labelled `full-ci`, and so does a change to a workflow, to a dependency or to the rules. The label is what protects `main`: without it a pull request runs only the short check, and the whole suite first runs after the merge. Put the label on before the push that should be checked, or push again after labelling. A branch that has been pushed is never rebased: merge `main` into it.
- **Unfinished work is pushed to a branch of its own** before you step away, never left on one machine.
- Each slice ships with its docs: the proposal where there are design choices, and an entry in `dev-log/` and, when a user can see the change, in `learnings/`, each its own `YYYY-MM-DD-short-name.md` file so entries never conflict.
- **An issue is closed when its work is on `main`.** Write `Closes #N` in the commit message or the pull request. Where a change does only part of an issue, write `Part of #N` and say in the issue what is left. Nothing done stays open, and nothing open is done.
- Report each slice to the owner in a few lines: what shipped, what was tested and what was not, and anything the other session must know.

## The gate

Run from the repository root:

```sh
cargo check --workspace --tests
cargo test -p <each crate you touched> --lib
cargo test -p <crate> --test <each integration test you added or touched>
cargo run -q -p corvid-cli -- verify --corpus tests/corpus
```

`verify` must report the same divergences as on `main` and no new ones;
today that is `tier_disagree.cor`, a deliberate fixture. Restore
`Cargo.lock` after a run unless the change adds a dependency on purpose.

A change to a shared enum or to code every tier uses (the checker, IR
lowering, the runtime, codegen) also runs, before pushing:

```sh
cargo test -p corvid-driver --no-fail-fast
cargo test -p corvid-abi --no-fail-fast
cargo test -p corvid-runtime --no-fail-fast
cargo test -p corvid-cli --no-fail-fast
cargo build --release -p corvid-test-tools && cargo test -p corvid-codegen-cl --test parity
```

Without `--no-fail-fast`, `cargo test` stops at the first failing test
binary and the rest of the package never runs.

## Setting up macOS

- Rust stable through `rustup`, and the Xcode command-line tools for the
  native linker and `swiftc`.
- Native-target tests link `libcorvid_runtime.a`. Build it once with
  `cargo build -p corvid-runtime` and `cargo build --release -p corvid-runtime`;
  tests find Cargo's output directory through `corvid-test-paths`, so a
  custom `CARGO_TARGET_DIR` works.
- The SDK round-trip tests compile the generated Kotlin and Swift. They
  find `swiftc` and `kotlinc` on `PATH` (`kotlinc` from
  `brew install kotlin`), or through `CORVID_SWIFTC` and `CORVID_KOTLINC`.
  Kotlin also needs `CORVID_KOTLIN_CLASSPATH`, the kotlinx-serialization
  core and json 1.7.3 jars separated by `:`. A test without its toolchain
  prints `skipping:` and passes, so check for that line before claiming
  SDK coverage.
- Report anything that behaves differently on macOS than on Linux as its
  own finding, with the command that shows it.
