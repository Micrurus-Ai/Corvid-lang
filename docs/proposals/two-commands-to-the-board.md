# Two commands to the board

**Status:** decided 2026-12-15, built with this proposal. Market readiness item 141; the fourth of the seven limits the owner asked to remove before private testing (launch plan, step 5a).

## The problem

After `corvid new board` a person is told to run four more commands and then fill in a page:

```console
cd board
corvid check
corvid migrate up
corvid run src/main.cor --target interp
corvid serve --dev-sign-in
```

Then open `/auth/dev`, type a name and tick `editor`. Each step is short and each is a place to stop. The film ends on `corvid new board`; the first thing a viewer does is count how far that is from what they just watched.

## The design

`corvid new board` leaves a project that is ready to serve. After writing the files it runs, in the new project, the two commands it used to print: `corvid migrate up`, which makes the project's local database from the project's own migration files, and the seed, which adds the two cards the board starts with. It says what it did:

```console
$ corvid new board
created new Corvid project at `board`, with its local database and two cards to start with

Next steps:
  cd board
  corvid serve --dev-sign-in

Then open http://127.0.0.1:8080 and, on the sign-in page, tick `editor`.
```

Two commands from nothing to the board. The command itself is unchanged, as the owner decided on 2026-12-14.

- **It runs the commands a person would,** as the same `corvid` that is running, in the new directory. There is one copy of what "migrate" and "seed" mean.
- **If either fails,** the project is still made, and the command says which step failed, why, and the commands to run by hand. It does not stop short without a word.
- **The seed can be run again.** `agent main` now adds its two cards only to an empty board. Run twice, it used to add them twice; a person following the old steps after this change would otherwise get four cards.
- **The address is the application's own.** A browser that is not signed in is already sent from `/` to the sign-in page, so the person is told one address, not a special one.

## What is deliberately not changed

- **`corvid serve` does not apply migrations.** Starting a server would then change a database's tables, on whatever database it is pointed at. Making a new project's own local file from its own migrations, once, at the moment the project is made, is a different act: nothing existed to change.
- **The role is still ticked by the person.** Pre-ticking `editor` would hand out authority without anyone choosing it. One tick on a page they are taken to is the cost of that being a choice.
- **`--dev-sign-in` stays a flag the person types.** It is the line that says "sign-in with no provider, on this computer only".

## Alternatives considered

- **`corvid serve --dev`,** one flag that migrates, seeds and turns on local sign-in. It hides three decisions behind one word, and would apply migrations on a start.
- **A `corvid dev` command.** A sixty-first command, for what a ready project and one flag already do.
- **Keep the steps and shorten the page.** The commands are where people stop, not the page.

## Using all three tiers

Nothing tier-specific: this is the path to the first screen. It is the path for all three, since the board is where a visitor first sees the page, the action behind it and the assistant using the same action.

## Non-scope

- `corvid new` for a project that is not the board: it has no tables to make.
- Opening the browser for the person.
