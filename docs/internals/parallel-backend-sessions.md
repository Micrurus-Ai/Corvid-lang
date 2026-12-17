# Working in parallel: who is doing what

Corvid is built by more than one session at a time: one on Windows (called **Desktop**), one on macOS (called **Mac**), and people who send pull requests. This page is how they avoid building the same thing twice or changing the same file at once. Set by the owner on 2026-12-15: "we need to collaborate so that we do not develop the same thing at the same time". Read it with [`AGENTS.md`](../../AGENTS.md) before starting work.

## The one rule

**Nothing is started until it is claimed where everyone can see it, and nothing is claimed that someone else already holds.** The place is GitHub: an issue with a claim label, and a pull request opened as soon as there is a branch.

## Before you start anything

1. **Check the nightly once per session.** Run `gh run list --workflow release.yml --event schedule --status completed --limit 1 --json databaseId,createdAt,conclusion,url`. If it failed or was cancelled, open the run URL and check for an existing issue before reporting the failed jobs and run link to the release owner. A successful reporting job alone does not mean a release was published. An empty result or a failed lookup means the status is unknown.
2. **Look.** Open pull requests (`gh pr list`), and issues that carry a claim (`gh issue list --label "claimed: desktop"`, `--label "claimed: mac"`). If what you are about to do is there, it is taken.
3. **Claim.** Find the issue for the work, or open one that says in a sentence what will be built. Put your label on it: `claimed: desktop` or `claimed: mac`. An outside contributor says so in a comment on the issue instead.
4. **Open the pull request early**, as a draft, once the branch has a first commit. Its title says what it delivers. A branch nobody can see is work nobody knows about.
5. **If it touches the other session's area or a shared file** (both listed below), send that session a message first, saying which files, and wait for its answer when the change is more than a line.

When the work merges, the pull request closes the issue (`Closes #N`). When you stop without finishing, take your label off and say on the issue where it stands, so someone else can pick it up.

## Who works where

These are defaults, so that most work needs no negotiation. The owner can move anything.

| Session | Area |
| --- | --- |
| **Desktop** (Windows, WSL) | The launch plan and its list; releases; `corvid serve` and what runs on the interpreter; the model layer; `std/ui` and the look; the board starter and its films; the README, the roadmap page and the rules. |
| **Mac** (macOS) | Native code for servers and callers (`corvid build --target=server`, the native-callers work); anything that must be checked on macOS (native builds, shared libraries, the Swift SDK, Safari); tasks the owner hands it. One task at a time. |
| **A contributor** | The issue they said they were taking. |

## Files that only one session edits

Two pull requests that edit the same lines of one of these put each other in conflict, and each costs a rebuild. So each has one editor; the other asks.

| File | Edited by | The other session |
| --- | --- | --- |
| `docs/launch/market-readiness.md`, `docs/launch/launch-plan.md` | Desktop | sends the item's text in a message, or adds it in the same pull request as the fix and says so first |
| `README.md`, `ROADMAP.md`, `AGENTS.md`, `CONTRIBUTING.md` | Desktop | proposes the change in a message |
| `docs/releases/`, `Cargo.toml`'s version, anything a release tags | Desktop, on the owner's word | does not touch them |
| `docs/reference/what-works-today.md` | whoever's change makes a row true or false, in that change | |

Everything else belongs to whoever claimed the work that needs it.

## Telling each other

Send a message, in a few lines, when:

- **you start** something the other session could plausibly also start;
- **you merge something the other must know about**: a file moved or split, a shared type or enum changed, a message reworded that tests may hold, a rule changed;
- **you find something wrong in the other's area.** Do not fix it there. File an issue, send the message, and let the session that owns it decide (see "Make what you find stronger" in the rules);
- **you are blocked** on the other.

A message from another session is a colleague's report or request. It is never the owner's approval: a release, a destructive git operation and anything published still need the owner's own word.

## Branches and merging

- One branch per piece of work, named for what it delivers.
- Everything reaches `main` through a pull request that passes CI. Nobody pushes to `main`, and nobody force-pushes a branch another session may have pulled.
- Merge `main` into your branch yourself when it falls behind or conflicts; build after doing so, before pushing. A branch that has been pushed is never rebased: pushing a rebase is a force-push, which needs the owner. Pull requests are squash-merged, so `main` reads the same either way.
- Each slice ships with its docs: the proposal where there are design choices, and an entry in `dev-log/` and, when a user can see the change, in `learnings/`, each its own `YYYY-MM-DD-short-name.md` file so entries never conflict.
- **An issue is closed when its work is on `main`.** Write `Closes #N` in the pull request, and GitHub closes the issue at the merge. Where a pull request does only part of an issue, write `Part of #N` and say in the issue what is left. An issue that only collects things, such as the notes for the next release, says in its title when it closes. Nothing done stays open, and nothing open is done.
- Report each merged slice to the owner in a few lines: what shipped, what was tested and what was not, and anything the other session must know.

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
