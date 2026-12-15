# Corvid

### Build the whole app in one language. Interface, backend, database and AI.

![The starter task board: a goal typed in becomes cards, one sentence moves four of them, a person takes a card and drags it across, the code behind it is shown beside the same feature in TypeScript, and renaming a field is caught by the compiler](docs/assets/board-demo.gif)

*The board made by `corvid new board`, one Corvid file. A goal becomes cards. One sentence moves four of them, each through the same action as its button. Rename a field, and every place that breaks is pointed at.*

Most AI products today are four codebases held together with glue: a frontend, a backend, a database layer and an AI library, each with its own types, its own validation and its own bugs where they meet.

Corvid replaces all of it with one program and one compiler. You write the app once. Corvid gives you the web pages, the API, the database, the AI calls, the typed clients and the tests, and keeps every part in sync as your code changes.

Here is part of the board above, as it is written:

```corvid-fragment
table Card:
    key id: Int numbered
    title: String where len_between(1, 80) and not_blank
    label: Label
    points: Int where between(1, 13)
    owner: String
    column: Column
    position: Int where between(0, 500)

action move_card(move: MoveCard) -> Result<Card, Conflict<Card>> requires permission("board.edit"):
    assistants: confirm "Move a project card to the selected column and position."
    return match Card.get(move.card):
        Some(card) -> Card.save(Card {column: move.to, position: move.position, revision: move.revision, ..card})
        None -> Err(Deleted)

prompt plan(goal: String) -> List<NewCard>:
    """
    Break this goal into three to five tasks. Give each a short title of a few words,
    a label (Feature, Fix, Chore or Research) and an estimate in points from 1 to 13: {goal}
    """
```

- **`table Card`** is the database table, and its rules (a title of 1 to 80 characters, 1 to 13 points) are checked on the page's form, in the API and on what a model returns.
- **`action move_card`** is declared once. The button on the page, the JSON endpoint and the assistant all move a card through it, and only someone allowed to edit the board may.
- **`prompt plan`** is the AI call. It returns a list of cards, not text to parse.

[The whole file](examples/project_board/src/main.cor) is 250 lines. `corvid new board` gives it to you, ready to run.

A smaller program, whole, that you can paste and run:

```corvid
database desk:
    engine: sqlite
    location: "desk.sqlite"

table Ticket in desk:
    key id: Int
    customer: String
    message: String
    priority: String

type NewTicket:
    customer: String where len_between(1, 80)
    message: String where len_between(1, 2000)

prompt triage(message: String) -> String:
    "Label this support message Low, Normal or Urgent: {message}"

agent open_ticket(input: NewTicket) -> String:
    row = Ticket(Ticket.all().count() + 1, input.customer, input.message, triage(input.message))
    return match Ticket.insert(row):
        Ok(saved) -> "Ticket " + saved.id.to_string() + " is " + saved.priority
        Err(_) -> "Could not save the ticket"

traces: none

server helpdesk:
    route POST "/tickets" body NewTicket -> json String:
        return open_ticket(body)
```

**28 lines. That is a production-shaped service:** a database table with generated migrations, input validation that rejects bad requests with the exact field that failed, an AI model call, and a typed JSON API with an OpenAPI spec. No framework, no ORM, no schema files, no client to write by hand.

```console
$ curl -X POST localhost:8080/tickets -H 'content-type: application/json' -d '{"customer":"Anna","message":"My invoice is wrong and payroll runs tomorrow"}'
"Ticket 1 is Urgent"

$ curl -X POST localhost:8080/tickets -H 'content-type: application/json' -d '{"customer":"","message":"hi"}'
{"detail":"at `customer`: expected text of 1 to 80 characters, found \"\"","error":"invalid_body","expected":"text of 1 to 80 characters","found":"\"\"","path":"customer"}
```

[How to run it](#run-the-example-above) is three commands.

**Nothing to install:** the [playground](https://demo.corvid-lang.org/) checks a Corvid program in your browser as you type, and shows what the checker says when you change it. It checks a program; it does not run it.

## Try it in one minute

```console
# macOS and Linux
curl -fsSL https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.sh | sh

# Windows (PowerShell)
irm https://raw.githubusercontent.com/Micrurus-Ai/Corvid-lang/main/install/install.ps1 | iex

corvid new hello && cd hello && corvid run
```

No API key needed. New projects run on recorded AI answers until you plug in a real model.

## Why developers choose Corvid

**One source of truth.** Your types, tables and actions are declared once and used by the database, the API, the interface and the AI. Rename a field and the compiler shows you every place it touches, across every layer, before anything ships.

**One action, every caller.** Declare an action once, with its inputs and who may use it. Corvid serves it to your page's form and as a JSON endpoint, and an AI assistant you allow calls that same action. There is no separate agent API to build and keep in sync.

**An assistant gets the screen as data, not screenshots.** Declare what an assistant may read of a screen as a typed record. On the task board it receives the cards and the card you have selected as typed values. What the record does not name is not sent.

**AI is part of the language, not a library.** A prompt is a typed function. Ask for a `Priority` and you get a `Priority`, not a string to parse and hope. Add `with repair` to a prompt, and if the model answers in the wrong shape, Corvid tells it exactly what was wrong and asks again.

**Every AI run can be replayed exactly.** Corvid records model calls, tool calls, time and randomness. `corvid replay` runs a production bug again, step for step, without calling the model. "Cannot reproduce" stops being an answer.

**Know the cost before you run it.** The compiler works out the worst-case AI spend of a function from your models' prices and token limits. Set a budget, and code that would exceed it does not compile. Where no limit is declared, the budget is enforced as the program runs.

**Clients for free.** Corvid generates a typed TypeScript client, and typed models for Python, Swift and Kotlin, from your code, one command each. Change the server and Corvid lists every caller the change breaks.

**Testing built in.** Tests, mocks, fixtures and AI evaluations are language features. A recorded production run can become a test.

**Errors that teach.** When something is wrong, Corvid shows the line and explains why. Where it knows the fix, it gives you the line to paste.

## The same feature, two ways

| | Typical stack | Corvid |
| --- | --- | --- |
| Languages | TypeScript, Python, SQL | Corvid |
| Pieces to wire together | Frontend framework, API framework, ORM, migration tool, validation library, AI SDK, client generator | One compiler |
| Validation | Written two or three times, kept in sync by hand | Declared once on the type |
| AI output | A string you parse | A typed value |
| Reproducing an AI bug | Logs and guesswork | `corvid replay` |
| AI cost | Found on the bill | Checked at compile time |

## Status

Corvid is pre-1.0 and moving fast. This README shows only what runs today. Native compilation, the component-based UI layer and the package registry are under active development; see the [roadmap](ROADMAP.md) for what lands next.

[What works today](docs/reference/what-works-today.md) lists each area, whether it works, is in preview or is not built yet, and the test behind each line. Where your program needs something that is not built, Corvid refuses with a message that names it.

**Star the repo, try the one-minute install, and tell us what you build.**

## Run the example above

Save it as `main.cor`, create the table, and start the server:

```console
corvid migrate plan main.cor        # writes migrations/001_create_ticket.sql for you to review
corvid migrate up --program main.cor
corvid serve main.cor
```

The `triage` prompt calls a model, so set one first, for example `ANTHROPIC_API_KEY` and `CORVID_MODEL=claude-haiku-5-5`. The [quickstart](docs/book/02-quickstart.md) shows how to run with recorded answers instead.

## Install details

The installer downloads a prebuilt `corvid` for your system into `~/.corvid/`, adds `~/.corvid/bin` to your PATH, runs `corvid doctor`, and adds the Corvid extension to VS Code, Cursor, VSCodium and Windsurf when it finds them. Override defaults with `CORVID_REPO`, `CORVID_VERSION` or `CORVID_HOME`.

**What else you need.** Nothing, to run, check, test and serve programs: `corvid run`, `corvid check`, `corvid test` and `corvid serve` work as installed. Building a native binary (`corvid build`, and the fast path of `corvid run`) also uses your system's C compiler to link it:

| System | Install |
|---|---|
| Windows | Visual Studio Build Tools, with the "Desktop development with C++" workload |
| macOS | `xcode-select --install` |
| Linux | `sudo apt install build-essential` on Debian or Ubuntu, `sudo dnf install gcc` on Fedora |

Without one, `corvid run` uses the interpreter and says so, and `corvid doctor` tells you whether one was found. Rust is not needed. Corvid will bring its own linker so that this step goes away ([market readiness](docs/launch/market-readiness.md), item 25).

To build Corvid itself from a checkout: `cargo install --path crates/corvid-cli`, then `corvid doctor`.

## Documentation

- [Quickstart](docs/book/02-quickstart.md), then `corvid tour --list` for each feature as a runnable demo.
- [The book](docs/book/), chapter by chapter.
- [Reference](docs/reference/): grammar, functions, errors, the command line.
- [Feature catalog](docs/reference/invention-catalog.md): every Corvid-specific feature with its example, specification, tour and limits, and the [proof matrix](docs/reference/inventions.md) of tests behind each.
- [Roadmap](ROADMAP.md), the [backend and AI roadmap](docs/backend-ai-roadmap.md), the [frontend roadmap](docs/frontend-roadmap.md) and the [market-readiness list](docs/launch/market-readiness.md).
- [Architecture](ARCHITECTURE.md) and [how to contribute](CONTRIBUTING.md).
- [Security model](docs/security/model.md) for signed builds and what they do and do not promise.
- The build journal in [dev-log/](dev-log/README.md) and what changed for users in [learnings/](learnings/README.md).

## License

Corvid is released under the [MIT License](LICENSE). Contributions are licensed under the same MIT terms unless the contributor marks otherwise.
