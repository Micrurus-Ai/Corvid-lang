# `corvid --help`, in groups

**Status:** decided 2026-12-15, built with this proposal. Market readiness item 130; the sixth of the seven limits the owner asked to remove before private testing (launch plan, step 5a).

## The problem

`corvid --help` listed fifty-eight commands in one block, in the order they were added, each with a description that ran off the line. The second AI tester's note was "sixty commands in one list". A person looking for how to run their program read past `effect-diff`, `add-dimension` and `import-summary` to find `serve`.

## The design

The same commands, each under the thing it is for, with the first sentence of what it does:

```console
$ corvid --help
The Corvid language compiler

Usage: corvid [COMMAND]

Start:
  new     Scaffold a new Corvid project
  doctor  Check the local environment for required tools
  tour    Open runnable demos for Corvid's shipped inventions
  repl    Start the interactive Corvid REPL

Write and check:
  check   Type-check a source file or the current project's src/main.cor
  fmt     Format Corvid source files
  ...

Run:
  run     Build and run a Corvid source file
  serve   Serve a Corvid app's `server` block over HTTP
  ...
```

Ten groups, in the order a person meets them: **Start**, **Write and check**, **Run**, **Database and background work**, **AI calls**, **People and approvals**, **Packages and capabilities**, **Ship**, **Proof of what was built**, **Maintain**.

- **Nothing is hidden and nothing is renamed.** Every command is on the page, runs as before, and has its full help at `corvid <command> --help`.
- **One sentence a command.** The first page shows the first sentence of a command's description; the rest is on the command's own page.
- **One place says which group.** A table in `cli/help_groups.rs`. A command in no group is still listed, under "Other", so a new command is never missing; a test fails until it is given a group, and fails if the table names a command that does not exist.

## Alternatives considered

- **Show a dozen everyday commands and put the rest behind `corvid help --all`.** It makes the first page short, and makes a person guess whether the command they want exists. Grouping keeps everything findable in one screen and a half.
- **Rename commands into families** (`corvid ai eval`, `corvid ai replay`). Clearer in the end, and it breaks every script and document that names a command today. Not before launch.
- **Leave the list and fix the long descriptions.** The descriptions were half of it; the order was the other half.

## Using all three tiers

Nothing tier-specific. The groups do follow the three: Run and Database are the backend, AI calls are the model side, and the page a person builds is served by the same `serve`.

## Non-scope

- Grouping the subcommands of one command (`corvid migrate ...`); each has few.
- Shell completion.
