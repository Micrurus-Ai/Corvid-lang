# Five AI testers on the second test release of 0.2.6, 2026-12-19

**What this is.** The same exercise as [the round on the first test release](ai-testers-2026-12-18-on-the-first-test-release.md), on the release made from its fixes: five AI coding agents that had never seen Corvid each built a small application of their own from the public README and documentation, with no key, no source code and no help. It is not a round of the five outside developers and does not count toward that gate. It is the check that decides whether 0.2.6 is released as it stands.

**What it tested.** Corvid 0.2.6-beta.2 (e05b5b9, 2026-12-19), installed by the README's command with `CORVID_VERSION=v0.2.6-beta.2` on Ubuntu under WSL, x86_64, each in an empty home directory with no API key. One run each. Everything was checked over HTTP with curl; none had a browser. The applications were new ones, and three were chosen to press on what the first round found: several wrong fields at once, a form posted to a route, and a built server beside `corvid serve`.

**This file is a summary.** Each tester's full report, with its program in full, was given to the owner.

## Result

| Tester | Application | Parts that work, of six | Runs of `corvid check` before it passed | Lost data, a bad value let through, or a check that passed wrongly |
|---|---|---|---|---|
| 1 | A plant-watering log, with two rules of its own | Six | One | None |
| 2 | An invoice tracker, with exact amounts | Six | Three | None |
| 3 | Workshop sign-ups, by an action's form and a route's form | Six | One | None |
| 4 | A bug tracker, also built as a server | Six | One | None |
| 5 | Library holds, with three roles and a test of a denial | Six, one with a workaround in its test | Two | None |

All five built all six parts. Three had their first `corvid check` pass. Every tester again started from the book's chapter "Your first application".

**The first round's wrong result is fixed.** A request with several wrong fields now lists every one, whichever kind of rule refuses it. Tester 1 tried five mixtures of built-in rules, rules of its own, a wrong kind of value and a missing field; tester 3 sent three wrong fields as JSON, as an action's form and as a route's form; tester 4 sent them to `corvid serve` and to a built server and got the same bytes from both. Nothing refused was stored.

**The release is still not made on this result.** Two testers, separately, reported one answer that disagrees with its documentation, and it is treated here as a wrong result (221): the keys outside the list of refusals describe a different field from the list's first entry. It is fixed, a third test release is published, and the five run again.

## The wrong result

**A refusal's summary describes a later field than the first it lists (221).** The answer to refused values has a list, `refused`, in the order the values were sent, and keys beside it (`detail`, `path`, `expected`, `found`) that the documentation says describe the first refusal. When a rule of the program's own refuses the first value and a built-in rule refuses a later one, the list starts with the first and the keys beside it describe the later one. Both fields are truly refused and nothing is left out, but a caller that shows only `detail` points a person at the wrong field first. It is the same on both servers, and it came in with the fix for the first round's wrong result: the program's own refusals were put into the list and not into the summary.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given.

**A built server sends a cross-origin policy nobody declared (222).** Every answer from a built server carries `access-control-allow-origin: *`, which `corvid serve` does not send and the program's source never asked for.

**A built server started from another directory (223).** With every setting present it says "this server cannot start until these settings are fixed: ... its handlers did not start: No such file or directory", when no setting is wrong.

**No date, and a wrong type name explained badly (224).** A second round in which a due date had to be text with a rule of the program's own. Writing `due: Date` gives "undefined name `Date`" with no pointer to what to use, and three errors that follow from it, one saying the column "is stored as JSON".

**One refusal, several shapes (225).** A caller meets three error codes for one action's refused input, depending on how the value arrived and which kind of rule refused it; the field is `NewPlant.place` in one key and `place` in another; `found` is quoted in some entries and not in others; and a built-in rule's sentence is worded differently for a JSON body and for a form. On a refused form, a rule of the program's own repeats the field's label under the field.

**A test and a question nobody recorded (226).** A passing test prints a notice that a fallback answered, where the notes say it is told nothing. A failing one shows the notice without the question that was asked, so the line to record cannot be written from it.

**A stored value that cannot be shown takes the page down (227).** An amount with three digits after the point was stored, and from then on the page answered `500` for everyone, because formatting money never rounds. It is documented, and nothing warns before it happens.

**Small things (228).** `corvid act --days-between` is refused with no word that the flag is `--days_between`. A refused form's button is named for the action where the developer gave it other words. Neither server says at start that no model is configured. The health check and the not-found answer differ slightly between the two servers. A `Decimal` goes into a prompt's question in quotes, which the documentation does not say.

**Pages behind the release (229).** The reference page on field rules says a built program refuses a rule of your own; the command-line reference says a built server's failures are always JSON; the backend guide gives build instructions the tool does not follow.

**Seen again, and fixed since the test release was made.** A form posted to a route, refused, is still a bare page naming one field (209). `assert ... stops at` is still refused for an approval with no dangerous tool behind it (214), while the testing chapter on the main branch already describes the fix. The server log's suggested line for a recorded answer still writes a choice as an object (215). All three fixes are on the main branch and are in the next test release.

## What they liked

- The first-application chapter mapped almost one-to-one onto each task; three first checks passed.
- Every wrong field named at once, with the author's own words, as JSON, on the page and on the command line.
- Exact money: `0.10 + 0.20` is `0.30`, and a 22-digit amount came back digit for digit.
- A built server refused to build without Rust in a fifth of a second and gave the line to install it, then named every missing setting in one message.
- The same page and the same refusals, byte for byte, from `corvid serve` and from a built server.

## Not tested

A real browser (the pages' look, their script, keyboard and screen reader); a live model, Ollama or a model from a file; real OAuth sign-in; anything signed in on a built server, including its approvals, since it has no development sign-in; Windows and macOS. Each tester ran once.
