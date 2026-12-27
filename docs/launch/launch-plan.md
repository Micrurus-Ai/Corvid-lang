# The launch plan

Agreed with the owner on 2026-12-11. This page is what every session works from until launch. The [market-readiness list](market-readiness.md) stays the record of every item; this page says which of them the launch needs, in what order, and what "done" means.

## The rule

**A developer who arrives and cannot build what they came to build does not come back.** So the launch is not a date. It is a gate: outside developers build applications of their own choosing with Corvid and succeed. Everything below serves that.

## Two things the launch needs

**The floor: everything a visitor can reach works.** Any feature in the README, the book or the reference works as written or is plainly marked as not built. Anything unfinished refuses by name. A new language cannot do everything; it can be honest about what it does, and everything it claims must hold.

**The spotlight: eight features, built end to end.** These are what the launch shows.

## What Corvid is launched as

"One language for building AI applications end to end: pages, API, database and model calls", growing toward general-purpose. It is not launched as a general-purpose language: generics a program defines, comfortable multi-file modules, and tables in compiled builds are not finished, and the launch does not wait for them.

It is not shown through safety. No demo, claim or pitch turns on `approve`, `dangerous` or untrusted text (owner, 2026-12-11).

## How work proceeds

1. **One main task at a time,** finished before the next starts.
2. **Finished** means: written down first where there are design choices; built; automated tests; a documentation page whose example a test compiles; used in the demo application where it belongs there; merged.
3. **While waiting on CI,** more of the same task, or nothing. No new threads.
4. **A new idea goes on the list,** placed after the current task, unless the owner moves it.
5. **The scope below is frozen.** Something joins only by replacing something, with the owner's word.

## The order

### 1. Release 0.2.2

So the installed tool matches the documentation. Tagged with the owner's word, after the whole launch check passes on the commit.

### 2. A key the table numbers (spotlight 2)

`key id: Int numbered` and `Card.add(...)`. [Proposal](../proposals/a-key-the-table-numbers.md).

### 3. The breadth test: the floor, checked

Build six small applications from the public documentation alone, each using different parts of the language:

| Application | What it exercises |
|---|---|
| Task board with an assistant | Tables, pages, shared actions, a typed model answer |
| Reading list with summaries | Tables, model calls, search |
| Expense tracker | Money, dates, totals, forms, rules on fields |
| Booking page | Time zones, conflicts between two writers, sign-in |
| Notes with questions answered from them | Retrieval, answers with sources, streaming |
| A small API with background work | Routes, jobs, schedules, a Python library through interop |

For each: what stopped me, what was missing, what the documentation got wrong. Each finding is fixed, or the documentation says plainly that the thing is not built. The six then live in `examples/`, run by a test on every change, and are the examples gallery.

This is done before any outside person tries Corvid, so the holes a session can find are not left for a visitor.

Done 2026-12-11: the six are in `examples/` and run on every change; [what building them found](breadth-test.md) lists 27 findings. Fifteen are fixed (1, 2, 3, 6, 10, 13, 14, 15, 16, 19, 20, 21, 22, 25 and 27), among them every one that stopped an application from being built; the rest are on the list.

### 4. The spotlight, on the task board

| # | Feature | State on 2026-12-11, after the spotlight work |
|---|---|---|
| 1 | A whole application in one file: page, API, database, model call | Works |
| 2 | A key the table numbers | Done; the board uses it |
| 3 | A model's answer as typed data that becomes rows on the page: "plan a goal into cards" | Done: the board plans a goal into cards, with a recorded plan for the first run |
| 4 | One action used by a button, the API and an assistant | Done: the board has a box to ask the assistant, which moves the selected card through the button's action |
| 5 | An assistant is given the screen as typed state, not screenshots | Done for what the server knows: the cards and the selected card. State that lives only in one tab is not built (item 53) |
| 6 | Rename a field and every layer is pointed at | Works, tested |
| 7 | The first run: a way to sign in where there was an error, form labels a person can read | Done: the printed steps work, a signed-out browser is sent to sign in, and labels read as words. A label the author declares is left (item 96) |
| 8 | Try it without installing: the playground | Live at [demo.corvid-lang.org](https://demo.corvid-lang.org/) since 2026-12-13, linked from the README. Corvid's checker answers in the page as the visitor types, with suggested edits it refuses and a recorded run beside the opening example. It checks a program and does not run it. Published by hand with `publish-playground.yml`, which publishes only what it checked |

### 5. The demo and the measure

- The task board as one program and a short recording, using a model in both directions: the application calls the model (a goal becomes cards), and the model calls the application (an assistant moves a card through the same action as the button). Then a field is renamed.
- A measured comparison of an assistant using declared actions against one using screenshots, on the same task (item 108). It calls a billed model; the owner says which and with what limit.

### 5a. The limits a developer meets first

Added by the owner on 2026-12-15, before private testing: seven limits a developer would run into in their first week, each small enough to remove before anyone outside tries Corvid. One at a time, in this order. Each is an item on the [readiness list](market-readiness.md).

| Order | The limit | Item |
|---|---|---|
| 1 | Changing one colour means giving up Corvid's whole look | 140 |
| 2 | `address_for` refuses a path with a part to fill in (`/notes/{id}`) | 133 |
| 3 | Text of only spaces passes a length rule, and a field takes one rule | 131 |
| 4 | Four steps between `corvid new board` and seeing the board. The command itself stays as it is. | 141 |
| 5 | A saved form is answered with a redirect page, not an HTTP redirect | 133 |
| 6 | `corvid --help` lists sixty commands in one block | 130 |
| 7 | Raw wording in the board's activity and announcements | 142 |

Forms in a native build, a full styling language and taking browser-side Corvid out of preview are not in this: [what works today](../reference/what-works-today.md) says so.

### 6. Private testing: the gate

**The release the five developers test is 0.2.6** (owner, 2026-12-17 and 2026-12-18). It holds what main has once every tester finding (items 151 to 196 of the readiness list) is fixed or moved later on the owner's word, and nothing else is added for it. There is no 0.2.5: the next release after 0.2.4 is 0.2.6. A change to the language itself, new syntax or a new meaning for existing source, is for 0.2.7 and lands on main only after 0.2.6 is tagged, so the testers meet the language they were told about. Fixes, wording, tools and native code catching up with the interpreter may land before.

- The AI tester again, on the release that has all of the above. *That release is 0.2.3, published 2026-12-13 with every launch-check gate held and none waived. It installs from the public installer and a new project runs with no key.* *Run again on 0.2.4 on 2026-12-16 ([summary](outsider-test/ai-tester-2026-12-16.md)): all six parts work, with triage reduced to recorded messages when there is no key. What it found is items 149 to 156 of the readiness list; 149, the README's first example with no key, is fixed before the five developers start.*
- **Five AI testers before every release, and before any person** (owner's decision, 2026-12-16). Each is an AI coding agent that has never seen Corvid, given the same instructions the five developers will get: install from the README, build a small application of its own choosing with the six parts (a page with a list and a form, checked input, storage that survives a restart, one step by a model, one action not everyone may do, one test), with no source code and no help, and report. Each starts from a different idea, and at least one has a browser. The release goes out when: all six parts work for at least four of the five; none finds a new wrong result; and what they found is filed. It costs minutes, so it is run on the release candidate each time, and two numbers are kept from run to run: how many attempts before the checker first accepts the program, and how many things got in the way. *First run: 2026-12-16 on 0.2.4. Five of five built all six parts and every first attempt was accepted; they found 45 things, two of them wrong results (a test wrote to the application's database; an approval policy nobody could satisfy compiled), both fixed the same day. Summaries are in [outsider-test/](outsider-test/).*
- *0.2.6 was released on 2026-12-19, on the third round. Three test releases were made, and five testers ran on each: on [the first](outsider-test/ai-testers-2026-12-18-on-the-first-test-release.md) all five built all six parts and one found a refusal that left a value out; on [the second](outsider-test/ai-testers-2026-12-19-on-the-second-test-release.md) all five again, and two found that a refusal's own keys described a later value than its list's first; on [the third](outsider-test/ai-testers-2026-12-19-on-the-third-test-release.md) all five, and none found a wrong result. Attempts before the checker first accepted the program, in the third round: two, two, two, one, two. None had a browser, which the rule above asks of at least one: that is still owed. What they found and was not fixed for 0.2.6 is items 215, 220, 224 to 228, 230 and 232 to 234 of the readiness list, for the release after. The owner asked that the next release take one round: test, fix what is found, release, and carry the rest forward.*
- *A round ran on 2026-12-27 on the nightly build `nightly-2026-12-27-6ab945b` ([summary](outsider-test/ai-testers-2026-12-27-on-the-nightly.md)), with a seventh part added: call a function in a Python file beside the program, and show that the built program answers as `corvid run` and `corvid serve` do. Five of five built all seven parts. One tester had a real browser, the first round with one, so what was owed above is paid. The bar's second half was not met: no bad data was stored and every refusal named the right field, but the same program answered differently on `corvid serve` and on a built server, and on the interpreter and in native code, and pages say what does not happen. No release is made on this result. Attempts before the checker first accepted the program: two, two, three, one, one. What they found is items 659 to 713 of the readiness list, the wrong results first.*
- Five developers who have never seen Corvid. **Each builds a small application of their own choosing** within what Corvid is launched as, from the public documentation, with no help. The owner finds them.
- **The gate: at least four of five finish.** If not, what stopped them is fixed and the round is run again with new people. The launch waits.

### 7. A quiet public preview

The repository and documentation say "early preview". No announcement. About twenty invited developers. The gate here is that people finish their own projects and come back.

### 8. The announcement

The launch post, the recording, the gallery, the comparison. Only after the preview holds.

## Not in the launch

Tables in compiled builds; generics and modules; full clients for Python, Swift and Kotlin; speed benchmarks; further approval features; the report of what a new model changed; the code-health items. Each stays on the list for after.

## What the owner decides

The word to publish each release. Finding the testers. The model and spending limit for the measure. Hosting for the playground. Moving anything in or out of the scope above.
