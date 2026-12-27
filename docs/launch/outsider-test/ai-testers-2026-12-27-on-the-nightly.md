# Five AI testers on the nightly of 2026-12-27

**What this is.** The same exercise as the rounds on the test releases of 0.2.6 ([the first](ai-testers-2026-12-18-on-the-first-test-release.md), [the second](ai-testers-2026-12-19-on-the-second-test-release.md), [the third](ai-testers-2026-12-19-on-the-third-test-release.md)), on a nightly build: five AI coding agents that had never seen Corvid each built a small application of their own from the public README and documentation, with no key, no source code and no help. It is not a round of the five outside developers and does not count toward that gate. It is the check that decides whether a release is made from this build.

**What it tested.** `nightly-2026-12-27-6ab945b`, which reports itself as `corvid 0.2.7-beta.2 (6ab945b, 2026-12-27)`, installed by the README's command with `CORVID_VERSION` set, on Ubuntu under WSL, x86-64, each in an empty home folder with no API key. One run each, on a machine shared with other builds. Two things are new in this round. There is a seventh part: call a function in a Python file beside the program, build the program, and show that the built result answers as `corvid run` and `corvid serve` do. And tester 5 had a real browser, headless Chromium driven by Playwright: the first round with one, which the [launch plan](../launch-plan.md) asked for. The other four checked everything over HTTP with curl.

**This file is a summary.** Each tester's full report, with its program in full, was given to the owner.

## Result

| Tester | Application | Parts that work, of seven | Runs of `corvid check` before it passed | Things that got in the way | Wrong results |
|---|---|---|---|---|---|
| 1 | Garden plot bookings | Seven | Two | Nine | Five (661, 671, 673, 675, 683) |
| 2 | Bakery orders, with exact money | Seven | Two | Nine | Six (663, 671, 675, 677, 679, 683) |
| 3 | A book club's reading list, in several files | Seven; the signed-in approval was not tried on the built server | Three | Five | Four (665, 667, 671, 675) |
| 4 | Volunteer shifts, a built server beside `corvid serve` | Seven | One | Seven | Seven (659, 661, 663, 669, 671, 675, 683), and 404, already listed |
| 5 | Home inventory, with a browser | Seven | One | Eighteen | Four (659, 661, 663, 675) |

The numbers in the last column are items on the [market-readiness list](../market-readiness.md). "Things that got in the way" counts what each tester listed under that heading, leaving out its own slips.

**The bar was all seven parts for at least four of five testers, and no new wrong result. The first half is met and the second is not. No release is made on this result.**

All five built all seven parts. Tester 3 read in the README that a built server has no development sign-in, so it tried the approval signed in under `corvid serve` only; the README is wrong about that (675), and the other four ran the approval on a built server.

A wrong result here is one of four things: data stored that should have been refused; a refusal that names the wrong field or value; an answer that differs between two ways of running the same program; a document that says something works when it does not. The first did not happen on any run. The other three did, twelve times, and nine of the twelve are about a built program or a built server.

**What held.** No bad data was stored on any run: after every refusal each tester read the table and found nothing new. Every refusal named the right field, and listed every wrong field when there were several. Exact money agreed on both engines and with Python: totals, six rounding modes, division with a remainder, the 38-digit overflow and 21 ways of writing an amount gave the same bytes from the interpreter and from native code, and Python's exact decimals gave the same cents (tester 2). Programs in several files behaved alike on both engines: an alias, the same name in three files, the same type name in two, private helpers, a clashing variant, a private function reached from outside and an import cycle (tester 3). The stored rows and the bodies of the answers matched between `corvid serve` and a built server for every request compared, apart from the one in 667; the differences are in headers, in what a browser is sent when nobody is signed in, and in what is logged. The approval worked both ways for all five, and a waiting approval survived a built server's restart (testers 2, 4 and 5). In the browser, the form and the approver's page were used with the keyboard alone, and a refused form came back with a heading that counts what to fix, the reason under each field and focus on the first one (tester 5).

## Wrong results

Each is filed with the number given.

**A signed-out browser on a built server reaches a dead end (659).** Under `corvid serve` a page that needs a signed-in person sends the browser to sign in. A built server, started the same way, answers `401` with a page that has only "Back". The tester with a browser had to type the sign-in address by hand. The CLI reference says the two answer alike. Testers 4 and 5.

**Native code does not say a fallback answered (661).** When a question nobody recorded is answered by `try ... else`, the interpreter and `corvid serve` print the question and the line to add. `corvid run` in native code, a built program and a built server's log print nothing, though the first-application chapter, the README and the recorded-answers page say the notice is printed. Testers 1, 4 and 5.

**A plain build and a server build overwrite each other's `target/bin/main` (663).** After a server build, the program built before prints a sentence about a route runner and exits. After a plain build, the server built before will not start, and its message blames the sign-in directory or Python. The seventh part asks for both builds, so three testers walked into it. Testers 2, 4 and 5.

**The line to paste for an unrecorded prompt is wrong when the prompt's type is imported (665).** With the choice declared in another file, the notice offers `"answer":{}`; pasted as told, it fails. With the choice in the same file the line is right. Tester 3, reduced to three files.

**One refused body differs between the servers (667).** A body of `[]` is refused by both; the built server's entry carries one more key, `"value":[]`. Tester 3.

**A built server marks its session cookie `Secure` over plain HTTP (669).** `corvid serve` does not, and logs why. Seen with curl; not tried in a browser. Tester 4.

**The two servers send different headers (671).** A built server sends `cache-control: private, no-store` on a signed-in approvals answer and `corvid serve` sends none. A built server adds `location` to the "Sent for approval" page, a request id, `connection: close` and `vary`, and compresses when asked. Testers 1, 2, 3 and 4. One difference is documented and not counted: `/metrics` is served by a built server only.

**A built server does not see a recorded answer added after the build (673).** It reads the copy the build made beside the binary. The first-application chapter says a recorded answer is read without a restart and names no second folder. Tester 1.

**Pages that contradict what happens (675).** The README says a built server signs people in through a provider only; it takes `--dev-sign-in` (testers 1, 2 and 5, and the cause of tester 3's untried approval). The CLI reference says the project's `answers` line does not reach a built server; it does (testers 4 and 5). The CLI reference and what-works-today disagree on whether a built server serves undo and records cost (testers 2 and 4; neither tried them). The Python guide names the built server `target/server/main`; the file is `main_server` (testers 3 and 5). The reading club's README says a native server build refuses `form_for`; it builds (tester 3). The building chapter describes a built server as if it did not run routes (tester 4).

**A wrong-typed action parameter has an empty `path` beside the list (677).** The first entry of `refused` names the field; the key beside the list, documented to describe that entry, is empty. Both servers alike. Tester 2.

**`format_currency("CHF", "fr-CH")` does not match CLDR (679).** Corvid prints `1'234'567,50 CHF`; Node with CLDR 44.1 prints narrow no-break spaces and a point. The apostrophe belongs to `de-CH`. Four other locales matched. Tester 2, against one version of CLDR; not run again since.

**A built program words a bad command-line argument differently, with another exit code (683).** Too few arguments exits 1 on the interpreter and 2 when built, and text for an `Int` is `argv[2]` when built where the interpreter names the parameter. Testers 1, 2 and 4.

**Already listed, and seen again:** a built server refuses `HEAD` on a `GET` route while its `allow` header lists `HEAD` (404; tester 4), and it sends no `etag` or `cache-control` for an asset, so it never answers `304` (408; tester 4). Both were found the same day by reading the code.

## What got in the way

None of these is counted as a wrong result. Three were hard to place, and the reasons are given.

**Reported as possibly wrong, and not counted.** A Python file changed beside a running built server is neither refused nor used, where the Python guide says each request imports its modules anew; the file changed was the build's copy, and the tester was unsure which is meant (681). `corvid run` reads a table whose column no longer matches its declaration, and says a column that is not there "holds Null"; the tables chapter promises a stop only for a missing table (689). `not_blank` passes a name made of zero-width spaces, and a NUL character is stored and written raw into the page; the rule promises white space, and a zero-width space is not white space in Unicode, so this is a question for the rule and not data that broke it (693; testers 3, 4 and 5).

**`traces: none` and the files that are still written (685).** `corvid test`, `corvid act` and `corvid run` wrote trace files holding what was typed. The observability guide says so for `corvid run` only, and the first-application chapter does not explain the line. Testers 1, 3 and 4.

**A recorded answer that is not one of the choices is dropped without a word (687).** Inside `try ... else` the item is stored unsorted and the log is silent, where a missing answer gets a notice. Tester 5.

**A build's refusal that names `Grounded` (691).** A column declared `Option<Genre>` and filled from a prompt was refused by `corvid build` as holding a `Grounded` value, a word the program does not contain. Tester 3.

**One input, checked two ways (695).** A form takes a field nobody declared, where JSON refuses it; a JSON body with a key twice is accepted and the last is stored. Testers 3, 4 and 5.

**A table's rule refusing a row inside an action is a bare `500` (697).** Nothing is stored, and the caller is told only that the handler failed. Testers 2, 4 and 5.

**The first-application chapter's shape is warned about (699).** `ui.page_in_language("en", ...)` with no `page language:` line gets W0702. Testers 1, 4 and 5.

**Building and starting a server (701, 703).** `corvid build` of a program with a server says no agent is named `main` and does not give the flag. The building chapter does not say which settings a built server needs, how to choose its port or how long a first build takes (five to seven minutes here); each tester found the settings from the server's own refusals, which were clear. All five.

**In the browser (705, 707).** At a phone's width a seven-column table scrolls sideways. Corvid's own pages have no viewport line. Approve and Deny look like plain text. Every row's button has the same name for a screen reader, nothing is announced after a form is sent, and a field corrected in the browser stays marked invalid. Tester 5.

**Small things (709, 711, 713).** An empty number box is told "Write a whole number."; an amount with a trailing space is refused; a body that is not JSON is answered in the parser's words; the reviewer sees `GiveAway(3)` and not the thing's name; "expected `Item`, got `Item`" across two files; a table cannot be shared between files and the modules chapter does not say so; the published schema for a choice leaves out the plain name the server accepts.

**Known and already listed:** a form carries `minlength` and no `maxlength` (15a; all five); a choice is written in JSON as a four-field object (120, 215); one refused input comes back under two error codes (225); the line to paste carries a placeholder answer (187, which made the line say so).

## The testers' own slips

These are not Corvid's, and they bear on how far the round can be trusted. The brief's command form let the outer shell expand `$HOME` early, so four testers' first command listed, or in one case wrote one file into, a folder that was not theirs; each noticed and none read what was there. Three wrote and removed small files outside their folders, and one wrote eleven probe files into the wrong folder and moved them. One comparison ran against a stale server of the tester's own and was done again. Tester 4 twice stopped built servers by name and not by process id, which would have stopped any other tester's built server running at those moments; no tester reported a server that stopped unexpectedly, but that was not checked.

## Not tested

A live model, Ollama or a model from a file; a real sign-in provider; Windows and macOS; and, for testers 1 to 4, a browser. Undo and the recorded cost on a built server, on which two pages disagree, were not tried. Each tester ran once, on a machine that was building other things, so the times given are not measurements.
