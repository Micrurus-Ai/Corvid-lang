# What may change, and how you will be told

**Draft, 2026-12-10. This is not yet a promise.** It writes down how changes have been made so far and proposes that as the rule. It becomes a promise when the owner confirms it; the four points marked *to decide* are the owner's.

Corvid is before 1.0. Things will change. This page says which things, how much warning you get, and what moves your code for you.

## The short version

- A program that compiles without warnings on one release compiles on the next.
- Anything that will stop compiling is first a warning for one release, and `corvid fmt` rewrites it for you.
- A change to what a correct program does is never silent. It is in the release notes under its own heading, with the reason.
- Stored data and recorded traces written by one release are read by the next.

## Language

**Renames and removals.** Old syntax keeps compiling for one release, with a warning that names the new spelling and says to run `corvid fmt`. In the release after, it is an error that still names the new spelling. `corvid fmt` rewrites every such change, so moving a codebase is one command.

This is how `fn` became `calc` and `fn (x) -> ...` became `x -> ...`: both compile for one release with warnings `W0211` and `W0212`, and `corvid fmt` rewrites both.

**New refusals.** When the compiler starts refusing something that was a mistake all along (a value that could never satisfy its rule, an approval nobody could give), that is a fix, not a breaking change. It is listed in the release notes. A program that was correct is unaffected.

**Meaning.** A change to what a correct program computes or does is the rarest kind and gets the most notice: its own heading in the release notes, the old and new behaviour side by side, and a warning in the release before wherever the compiler can see the affected code.

*To decide: whether one release of warning is enough once people outside the project depend on Corvid, or whether it should be two releases or a fixed time such as three months.*

## Tools

**Commands and flags.** A command or flag that is renamed keeps its old name for one release and says so when used. Output meant for people may be reworded at any time. Output meant for programs (`name: value` fields, JSON) keeps its field names; fields may be added.

**Error codes.** A code (`E0108`) keeps its meaning. Its wording may improve. A code is never reused for something else.

## Your data

**Databases.** A release reads databases the one before it wrote. When a table Corvid itself keeps (approvals, sessions, migration history) changes shape, the new release brings it forward when it opens it. Your own tables change only through migrations you review.

**Traces and recorded answers.** A trace recorded by one release replays on the next. A release that cannot replay an older trace says so by name and does not replay it wrongly.

**The application contract and generated clients.** `corvid contract` compares two releases of your app and lists what changed for its callers.

*To decide: how many releases back a database, a trace or a built binary must stay readable. This page promises one; a longer window is a cost in testing.*

## What is not covered

- Anything the reference marks "not yet" or "planned".
- Native code, where a feature the interpreter runs may still be refused by name.
- The Rust crates inside this repository. They are not a library interface; use the `corvid` command and the generated clients.
- Behaviour that contradicts the reference. That is a bug and is fixed, even if a program came to rely on it. The release notes say so.

## How you are told

Every release has notes in [`docs/releases/`](releases/) with these headings, each present even when empty: what breaks next release (the warnings to clear), what stopped compiling, what changed meaning, what was fixed.

*To decide: where else changes are announced (a mailing list, the repository's releases page, the website), and who signs off a change of meaning.*

## After 1.0

*To decide: what 1.0 promises beyond this. The usual answer is that nothing stops compiling within a major version; whether Corvid says the same is a call for when 1.0 is near.*
