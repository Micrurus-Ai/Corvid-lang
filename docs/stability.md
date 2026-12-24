# What may change, and how you will be told

**Decided by the owner, 2026-12-11.** The rule: do as the most established languages do. Each section names the practice it follows. One part is a promise only as far as it is checked: stored data and traces, as that section says.

Corvid is before 1.0. Things will change. This page says which things, how much warning you get, and what moves your code for you.

## The short version

- A program that compiles without warnings on one release compiles on the next.
- Anything that will stop compiling is first a warning for at least two releases and at least six months, and `corvid fmt` rewrites it for you.
- A change to what a correct program does is never silent. It is in the release notes under its own heading, with the reason.
- Stored data and recorded traces written by any release from 0.2.0 on are read by every later one.

## Language

**Renames and removals.** Old syntax keeps compiling for at least two releases and at least six months, with a warning that names the new spelling and says to run `corvid fmt`. After that it is an error that still names the new spelling. This is the rule Python and Django follow (two releases of warning before a removal), with a floor in months because Corvid's releases are not yet on a fixed calendar. `corvid fmt` rewrites every such change, so moving a codebase is one command.

This is how `fn` became `calc` and `fn (x) -> ...` became `x -> ...`: both compile with warnings `W0211` and `W0212`, and `corvid fmt` rewrites both. A type with options is moving from `type` with `|` to `choice` the same way (`W0216`).

**New refusals.** When the compiler starts refusing something that was a mistake all along (a value that could never satisfy its rule, an approval nobody could give), that is a fix, not a breaking change. It is listed in the release notes. A program that was correct is unaffected.

**Meaning.** A change to what a correct program computes or does is the rarest kind and gets the most notice: its own heading in the release notes, the old and new behaviour side by side, and a warning in the release before wherever the compiler can see the affected code.

**What a server answers.** The status a route or an action is answered with is part of what a program does, because its callers read it. A change to the status a correct program is answered with is a change of meaning, with its own heading. A route or an action that returns `Err(...)` is answered `422`, or `409` for a conflict, and the body is the value it returned.

## Tools

**Commands and flags.** A command or flag that is renamed keeps its old name for the same period as old syntax, and says so when used. Output meant for people may be reworded at any time. Output meant for programs (`name: value` fields, JSON) keeps its field names; fields may be added.

**Error codes.** A code (`E0108`) keeps its meaning. Its wording may improve. A code is never reused for something else.

## Your data

**Databases.** A release reads the databases every earlier release wrote, from 0.2.0 on, as PostgreSQL's upgrade tool accepts versions from years back. When a table Corvid itself keeps (approvals, sessions, migration history) changes shape, the new release brings it forward when it opens it. Your own tables change only through migrations you review.

**Traces and recorded answers.** A trace recorded by any release from 0.2.0 on replays on every later one. A recording of what happened is only worth keeping if it can be read later; SQLite and Protocol Buffers make the same promise for their formats. A release that cannot replay an older trace says so by name and does not replay it wrongly.

**The application contract and generated clients.** `corvid contract` compares two releases of your app and lists what changed for its callers.

**How this is held.** For each release, [`tests/compatibility/releases/`](../tests/compatibility/) keeps what that release's published binary wrote when it ran one fixed program: a database, its migration, and two traces. Every build since must find that database migrated, find the stored row, and replay each trace to the same line, timestamp included. A change that breaks this fails in CI. Releases 0.2.0 and 0.2.1 are in it.

**What is checked today, and what is not.** Checked: a table of your own with its migration and migration state, and traces of a model call and a clock read, on the interpreter. Not yet in the collection, and so not yet promised: the tables Corvid keeps for itself (approvals, sessions), traces of tool calls, approvals and random draws, and built binaries. Each joins the promise when it joins the collection.

**One thing to know about 0.2.0 and 0.2.1.** Their traces do not record which program they are a run of, so replaying one names the file: `corvid replay TRACE --source src/main.cor`. Without it the replay is refused and says so.

## What is not covered

- Anything the reference marks "not yet" or "planned".
- Native code, where a feature the interpreter runs may still be refused by name.
- The Rust crates inside this repository. They are not a library interface; use the `corvid` command and the generated clients.
- Behaviour that contradicts the reference. That is a bug and is fixed, even if a program came to rely on it. The release notes say so.

## How you are told

Every release has notes in [`docs/releases/`](releases/) with these headings, each present even when empty: what breaks next (the warnings to clear), what stopped compiling, what changed meaning, what was fixed. The same notes are published on the repository's releases page, which anyone can subscribe to. This is what Rust, Go, Python and TypeScript each do: one canonical page, and one channel that tells you.

**Who approves a change of meaning.** The owner, in writing, on the proposal for the change. Before it is approved the change is run against every example, recipe and reference application in this repository, and what it alters is listed in the proposal. Rust does this against its public packages before a breaking change; this repository's own programs are the nearest equivalent today.

## After 1.0

The intent is the promise Go and Rust make: a program that compiles on 1.0 compiles on every 1.x. A change that cannot keep that promise is made only as an edition a project opts into, and `corvid fmt` moves the code across. The exact wording is settled when 1.0 is near.

