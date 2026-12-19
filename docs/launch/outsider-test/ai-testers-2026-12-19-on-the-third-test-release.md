# Five AI testers on the third test release of 0.2.6, 2026-12-19

**What this is.** The same exercise as the rounds on [the first](ai-testers-2026-12-18-on-the-first-test-release.md) and [the second](ai-testers-2026-12-19-on-the-second-test-release.md) test releases, on the release made from the second round's fixes: five AI coding agents that had never seen Corvid each built a small application of their own from the public README and documentation, with no key, no source code and no help. It is not a round of the five outside developers and does not count toward that gate. It is the check that decides whether 0.2.6 is released as it stands.

**What it tested.** Corvid 0.2.6-beta.3 (a57402a, 2026-12-19), installed by the README's command with `CORVID_VERSION=v0.2.6-beta.3` on Ubuntu under WSL, x86_64, each in an empty home directory with no API key. One run each. Everything was checked over HTTP with curl; none had a browser. The testers read the documentation at the release's own tag. The applications were new, and chosen to press on what the second round found: a rule of the program's own on an early field beside a built-in rule on a later one, a form posted to a route, and a built server beside `corvid serve`.

**This file is a summary.** Each tester's full report, with its program in full, was given to the owner.

## Result

| Tester | Application | Parts that work, of six | Runs of `corvid check` before it passed | Wrong results |
|---|---|---|---|---|
| 1 | Pet-sitting bookings, sent five ways | Six | Two | None |
| 2 | Recipe costing, with exact amounts | Six | Two | None, after checking one it reported (below) |
| 3 | Gym class sign-ups, by an action's form and a route's form | Six | Two | None |
| 4 | Parking permits, also built as a server | Six | One | None |
| 5 | Equipment loans, with three roles and tests of an approval | Six | Two | None |

All five built all six parts, and none found a wrong result. **0.2.6 is released on this result.** The bar was all six parts for at least four of five testers and no new wrong result.

**The second round's wrong result is fixed.** Tester 1 sent fifteen mixtures of wrong fields five ways, 72 requests: in every answer the keys beside the list of refusals described the list's first entry, every wrong value was listed, and nothing refused was stored. Tester 4 got the same bytes from `corvid serve` and from a built server for every body it compared.

**What else held.** A form posted to a route came back as the form, holding what was typed, with every refused field listed and marked, the same from both servers (testers 1, 3 and 4). A test held that a write-off does not happen when its approval is denied, for an approval with no dangerous tool behind it, with no workaround (tester 5). A field named `tool` was refused in the word's own terms with a name that worked (tester 5). Money was exact through about 120 checks: sums, division with each rounding mode, 38 digits, and every overflow refused with its reason and none rounded silently (tester 2). A built server sent no cross-origin header to a request from another origin, and named all four of its missing settings in one message (tester 4).

## One report checked and found to be the tester's own script

Tester 2 reported that a development sign-in did not survive a restart, though the server says it does: signed in before, `401` after, three times running. Run again here, the tester's script fails every time and the same steps written afresh pass every time, with any wait and either signal, and the sign-in store holds the user and the session after the stop. The script saves its cookie file in one directory and, restarting the server, changes to another, so its request after the restart sends no cookie. A request with no cookie is rightly answered `401`. Tester 5 saw sessions survive a restart in the same round.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given. None is a wrong result.

**A rule of your own on a table's column passes the check and fails when it runs (230).** `corvid check` accepts `batch_cost: Decimal where money_amount` on a table; then every row added fails, for a value the rule accepts, with a message that reads as if the data were wrong. The types chapter says such a value cannot be a row yet; the check does not refuse it.

**A built program and a record with a rule of your own (231).** A server build refused a program because an agent took such a record as a parameter. The message named the field and the calc but pointed at the file's first line, and spoke of a tool's or a model's answer, which the program did not have.

**A built server and where it is started (232).** It finds its handlers from any directory, and looks for a database with a relative location in the directory it is started from: started elsewhere it made an empty database file there and said to run the migrations. Its `405` carries no `allow` header, where `corvid serve`'s does. A data directory that does not exist gives the database's own words.

**The words on a refused form (233).** The form that comes back names its button for the action, or "Send" for a route, where the developer wrote other words, and the route's heading is made from the record's name. Under a field, a rule of the program's own repeats the field's label and a built-in rule does not. Typing `12,50` for an amount answers "is not Decimal".

**Small things (234).** A duplicate name is reported with a byte range, not a line, and without saying that an identity and a database share their names. In a route that reads a form the value is `body`, and `form.field` gives only "undefined name". No page says an action that takes one record is sent its fields flat. A no-break space in a failed assertion cannot be seen, and cannot be written as ` `. A whole number written `8.0` is called out of range. Corvid's own pages have no viewport line. One sentence in the approvals chapter quotes a refusal the server words differently.

**Known and already listed:** one refused input comes back in several shapes by how it arrived (225); a field cannot be a calendar date (224); a passing test whose assertion reads a value made from a fallback's answer is told a fallback answered (226); a reply writes a choice as an object (215).

**Pages behind the test release, corrected on the main branch since.** The first-application chapter still said a route's form does not come back; the backend guide still said to run a built server with `cargo run`; the field-rules page still said a built program refuses a rule of your own. The release has all three corrected.

## Not tested

A real browser (the pages' look, their script, keyboard and screen reader); a live model, Ollama or a model from a file; real OAuth sign-in; anything signed in on a built server, including its approvals, since it has no development sign-in; Windows and macOS. Each tester ran once.
