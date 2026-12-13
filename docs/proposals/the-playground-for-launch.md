# The playground for launch

Status: option A accepted by the owner 2026-12-11, and corrected the same day (see "A correction"). [Launch plan](../launch/launch-plan.md), spotlight 8; market readiness item 48.

## What the launch wants

"Try it without installing." A visitor opens a page, reads a real Corvid program, changes it, and sees what Corvid says. The list words item 48 as "a browser playground that runs the curated examples with nothing installed".

## What exists

- **A type-checker that runs in a browser.** `crates/corvid-browser` compiles to WebAssembly in CI and exposes `check`, `checkProject`, `listExamples` and `checkExample`. The examples are the `corvid tour` topics, 53 of them, from one catalog.
- **No page.** Nothing in this repository loads that checker: no HTML, no script, no built JavaScript bindings, nowhere it is served.
- **No way to run a program in a browser.** The interpreter depends on a threaded async runtime, the file system, SQLite, HTTP clients and C code, none of which build for a browser. The [design written for this](../meta/runtime-split-design.md) concludes the interpreter must be split, not ported, and the roadmap puts that at about three months.
- **A narrow compile-to-WebAssembly path** (`corvid build --target wasm`) that handles agents over numbers, booleans and text, with no loops, records, tables or model calls. Few of the examples fit it.
- **A launch-check gate that tests nothing**: "the playground loads its examples" is a hard-coded waiver.

Nine of the 53 examples import another module (the standard library, mostly), which the browser checker refuses, so they would show as errors. The first example in the catalog is the approval one, which the launch is not to lead with. `docs/guides/wasm.md` describes a playground that was never built.

## The decision

Running the examples in the browser is three months away. The launch can have one of these:

| | What a visitor gets | Cost | Honest name |
|---|---|---|---|
| **A. Check, and show a real run** (recommended) | Pick an example or type a program; Corvid's checker answers as they type, with the same errors as `corvid check`. Beside each example, the output it printed when the test suite ran it, labelled as recorded. Change the example and the checker answers; the output panel says it shows the unchanged example. | About a week, by my estimate | "Check it in your browser" |
| **B. Wait for real execution** | The program runs in the browser, model calls answered from recorded answers. | About three months, by the roadmap's estimate | "Run it in your browser" |
| **C. No playground at launch** | The 60-second install, which works with no key. | Nothing | n/a |

**Recommendation: A, named for what it is.** The checker is the part of Corvid a visitor cannot get anywhere else: change a field's name and watch every use be pointed at; ask for a `Priority` and misspell an option. That is worth seeing in a browser, and it is true today. The output panel shows a real run, recorded by a test, never a mock-up, and says so. B stays the plan after launch.

What A must never do: present recorded output as if the visitor's edited program produced it.

### A correction

Option A was described above as showing, beside each example, the output it printed when the test suite ran it. That was wrong for most examples, and I found it only when I went to build it: the examples are the tour's topics, which are loaded into a prompt for a reader to try. Most declare things and print nothing, and no test "runs" them.

What option A is, as built:

- **The checker answers as the visitor types.** Unchanged.
- **"Try this" buttons.** An example may carry suggested edits. One press makes the edit and the checker answers: add a card to a column that does not exist, return text where a number is promised, rename a field other code reads. A test holds that each edit is refused with the words it promises. This shows the checker without the visitor knowing what to type.
- **A recorded run only where there is one.** For an example that does something when run, starting with the opening task board, the catalog holds a short session (each request and the reply to it), a test serves the example and fails if any reply differs, and the page shows it labelled as recorded. Built 2026-12-12 for the opening example. The page shows it only beside the example as written; once the text is edited it is hidden, because it is not a run of the edit.

The owner was told of the correction on 2026-12-11.

This changes what item 48 and spotlight 8 promise ("runs" becomes "checks, and shows a recorded run"), so it is the owner's to accept. Until then, only work that A, and B after it, both need is built.

## What is built first, under either choice

1. **Every example checks clean in the browser checker**, with a test. Today no test holds this, and nine examples fail on imports. The browser checker resolves `std:` imports from the same embedded sources the compiler uses. *Done 2026-12-11.*
2. **The browser checker says what `corvid check` says,** held by a test that gives both the same broken programs and every example. One difference cannot be closed yet and is held by name: the compiler also evaluates constant expressions that call calcs, which needs the interpreter, so its two diagnostics (`E0269`, `W0213`) do not appear in the browser. *Done 2026-12-11.*
3. **The catalog opens on a whole small application,** not on approval (list item 106). *Done 2026-12-11.*
4. **The bindings are built in CI** and kept as an artifact, so a page has something to load. *Done 2026-12-11.*

## Then, if A is accepted

5. **The page**: static files in this repository (`web/playground/`), with no framework and no server of its own. An example list, a text box, the checker's answer under it, the recorded output beside it. *Built 2026-12-11 without the recorded output, because options A, B and D all need the rest: `scripts/build_playground.sh` puts it together and CI keeps it as an artifact. It has to be served, not opened from disk: a browser does not load modules from a `file:` address.*
6. **Suggested edits, and a recorded session where an example runs.** *Suggested edits built 2026-12-11 for the opening example: `SuggestedEdit` in the tour catalog, a button for each on the page, and a link form (`?example=NAME&edit=N`) that opens the page with one made. The recorded session was built 2026-12-12: `RecordedSession` in the tour catalog, held to the running program by `the_opening_example_runs_as_recorded`.*
7. **A real launch-check gate**: load the page headless, pick every example, and require a clean check for each, and each suggested edit refused. The waiver is removed. *Built 2026-12-12: the gate builds the playground, checks every example and edit through the bindings, and uses the page in a headless browser.*
8. **Hosting**, which is one more owner decision: the page is static files, so it can sit beside the installer on the existing Cloudflare Worker, or on any static host. The README links to it once it is live. *Decided 2026-12-13: `demo.corvid-lang.org`, on GitHub Pages. The domain's DNS is at the owner's registrar, not on Cloudflare, and moving it would have put the main site at risk; Pages needs one CNAME record and no credential. Published by hand with `publish-playground.yml`.*

## Across the tiers

- **Backend and AI:** the examples a visitor reads are the ones `corvid tour` plays and the tests run.
- **Frontend:** the page is the first thing built for the browser that uses Corvid's own checker rather than describing it.
- **Assistant:** not involved. A playground that calls a live model with a visitor's key is a later step and needs the outside security review first.

## Non-scope

A package registry (the other half of item 48). Sharing a program by link. Running programs in the browser. Calling a live model from the page.
