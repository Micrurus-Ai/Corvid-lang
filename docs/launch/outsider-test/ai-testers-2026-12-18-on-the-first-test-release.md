# Five AI testers on the first test release of 0.2.6, 2026-12-18

**What this is.** Five AI coding agents that had never seen Corvid were each told to build a small application of their own from the public README and documentation, with no key, no source code and no help, and to report what happened. It is the same exercise as the [runs of 2026-12-16](ai-tester-2026-12-16-own-app.md), on the release made since. It is not a round of the five outside developers and does not count toward that gate. It is the check that decides whether 0.2.6 is released as it stands.

**What it tested.** Corvid 0.2.6-beta.1 (0572b05, 2026-12-18), installed by the README's command with `CORVID_VERSION=v0.2.6-beta.1` on Ubuntu under WSL, x86_64, each in an empty home directory with no API key. One run each, about 90 minutes at most. Everything was checked over HTTP with curl; none had a browser.

**This file is a summary.** Each tester's full report, with its program in full, was given to the owner.

## Result

Each application had to take input and refuse an empty value by name, store it across a restart, label each record with a model and no key, hold one action for a person's approval, have a page with the list and a form, and have one passing test.

| Tester | Application | Parts that work, of six | Runs of `corvid check` before it passed | Wrong results |
|---|---|---|---|---|
| 1 | A tool library | Six. The model part by recorded answers only | Several: a field named `tool` | None |
| 2 | Expense claims, with `Decimal` amounts | Six | Not recorded here | None |
| 3 | Events, with a form posted to a route | Six | Not recorded here | **One (208)** |
| 4 | A recipe box, also built as a server | Six | Two | None |
| 5 | Maintenance requests, with sign-in | Six | Not recorded here | None |

All five built all six parts. Every tester started from the book's chapter "Your first application" and said it was what made the work quick.

**The release is not made on this result.** The bar was all six parts for at least four of five testers and no new wrong result. The first half is met. The second is not: tester 3 found one. It is fixed, a second test release is published, and the five run again.

## The wrong result

**A refused request left out a field that a rule of the program's own refuses (208).** A record had a blank title, a date a `calc` rule refuses, and a count of places outside its range. The answer's list of refused fields named the title and the places and not the date. With the other two put right, the date was refused, so nothing wrong was stored: but a person, a page or an assistant reading that list was told there were two things to fix when there were three. The cause: a program's own rules ran only once every built-in rule had passed.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given.

**A form posted to a route, refused (209).** The answer is a bare page headed "Bad Request" with one sentence and a "Back" link. What was typed is lost, one refusal is shown when three fields are wrong, and the sentences come in three styles, two of them with the program's own names ("form param `title`", "`NewEvent.day`", "`looks_like_date`"). A form made by `form_for` does this well: tester 4 saw the form again holding what was typed, the same on both servers.

**Pages Corvid writes itself have no language (210).** The refused-form page, "Sent for approval" and the approvals page start `<html>` with no `lang`. The fix was written before the test release and had not merged.

**Development sign-in says nothing is stored when it is (211).** With a data directory set, the start-up warning, the `/auth/dev` page and `corvid serve --help` each say users and sessions are in memory only. They are kept in `dev-sign-in.sqlite` and survive a restart. `corvid auth actors` then tells someone who has signed in to sign in first.

**The first-application chapter (212).** Its "Not yet" list names a limit that has gone. It does not say that curl needs `Accept: text/html` to be sent to sign in, how a signed-in post carries its CSRF token, that waiting approvals need a data directory to outlast a restart, or that `approve` as a first line asks for approval for a record that does not exist. `corvid new` prints different next steps from the chapter's.

**A reserved word used as a name (213).** A field named `tool` gives a hint to "write a name such as `reviewer`", sixteen errors that follow from the one, and two warnings about unused parameters that are used. `propose` is reserved too.

**A test that an approval stops the work (214).** `assert ... stops at` for an `approve` that guards no dangerous tool is refused with a message (E0111) that is not true of the program, so the denied case cannot be tested.

**A choice in JSON (215).** An action that returns a record with a `choice` field writes it as `{"fields":[],"tag":"variant","type":"Course","variant":"Dessert"}`. The server log's suggested line for a recorded answer uses the same shape, where the documentation writes `"answer":"Dessert"`.

**A built server (216, 217, 218).** `corvid build --target server` fails without Rust, with a message that does not say so, where the README and `corvid doctor` say Rust is not needed. The built server then refuses to start three times, naming one missing setting each time in a raw error shape. With no key, a prompt answers `500`, and the log recommends recorded answers in two ways that a built server does not read. It has no development sign-in, so the tester could not sign in to it at all.

**Pages that disagree about a built server (219).** The README says it refuses `form_for`; it draws the form. The approvals chapter and the test release's notes say it does not serve approvals; it answers them as JSON.

**Smaller things (220).** No built-in rule for a `Decimal` in a range. No date type for a form's field. The reference page on field rules and the forms chapter differ. A passing test prints a notice about a fallback.

## What they liked

- The first-application chapter: every tester built from it.
- A rule written once on a field shows in the form, the JSON refusal and the compiler.
- The compiler's messages gave the words to write: `requires`, `length` for `len`.
- Tester 4's page was the same, byte for byte, from `corvid serve` and from the built server, and so was a refused form.

## Not tested

A real browser (the pages' look, their script, keyboard and screen reader); a live model, Ollama or a model from a file; real OAuth sign-in; signing in to a built server, and approvals on one; Windows and macOS. Each tester ran once.
