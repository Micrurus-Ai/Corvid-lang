# A server's pages say their language

Status: built (slices 1 and 2), 2026-12-22. Proposed 2026-12-21; the grammar waited one working day for an objection and had none. Slice 3 (the examples) is done with them: every example server with a page route declares `page language: "en"`. Slice 4 is open. As built, the language is written by `corvid_runtime::page_look::with_the_look_it_declares`, the step that finishes a page a program wrote, which calls `corvid_runtime::page_language`; `with_look` finishes the pages Corvid writes itself, which keep `lang="en"` until slice 4. The tag is written as the source writes it. The error is E0743 and the warning W0702.

Readiness item 240.

## The gap

A page a program draws with `ui.page(title, content)` starts `<html>` with no `lang`. A screen reader has to guess which voice to read it in, and reads a French page with an English voice. The accessibility walk of 2026-12-21 found `html-has-lang` on 14 of the examples.

The pages Corvid writes itself already carry `lang="en"` (#971): the sign-in page, a refused form, the approver's pages. A program's own page cannot be given a language Corvid guesses, because guessing English for a program written for Swahili speakers would be a hidden default that is wrong for them.

`ui.page_in_language(language, title, content)` exists, and so does `ui.navigation_page(language, ...)`. Both make the author repeat the language on every page, and nothing reminds an author who uses `ui.page`.

## The design

The server says once what language its pages are in:

```corvid
import "std:ui" as ui
import "std:ui" use View

type Book:
    title: String where len_between(1, 80)

server library:
    page language: "en"

    route GET "/" -> html:
        return ui.page("Library", [View(form_for("POST /books", "Add book"))])

    route POST "/books" form Book -> html:
        return ui.page("Added", [ui.text(body.title)])
```

- `page language: "<tag>"` is a line of the `server` block, like `runs kept:`. The text is a BCP 47 tag (`en`, `fr`, `pt-BR`, `sw`), checked at compile time as a `Locale` is. A tag that is not well formed is a compile error naming it.
- When the server sends a page that has no `lang` on its `<html>`, it writes the declared one there. It does this in the step that already adds Corvid's stylesheet to a page with no look of its own (`corvid_runtime::page_look::with_look`). That step is shared by `corvid serve` and a built server, so both write it alike. A page that already says its language (`ui.page_in_language`, or a program's own HTML) keeps what it says.
- The pages Corvid writes itself also take the declared language, instead of `en`, once their words are written in it. Until then they keep `lang="en"`, which is true of their words.

**Leaving it out.** A server whose routes answer `html` and that declares no `page language` gets a warning at `corvid check`: "the pages of server `library` do not say their language: add `page language: \"en\"` (or the language they are written in) to the server". The warning names the server once, not each route. It stays a warning in 0.2.x and becomes an error in the release the stability page's rule allows, with `corvid upgrade` offering the line. A page is not refused at run time for a missing language; a screen reader guessing is worse than right, but better than no page.

Why a warning and not an error now: the stability page promises that a program that compiles keeps compiling for a period. Every program with an `html` route compiles today without this line.

## Alternatives

1. **`page language:` on the server, chosen.** One line where the pages are served, read by the step that already finishes every page. No page repeats it, and the compiler can see whether it is there.
2. **Make `ui.page` take a language.** Every call repeats it, and changing `ui.page`'s signature breaks every program that calls it. The author already has `page_in_language` for a page in another language.
3. **A language in `corvid.toml`.** Out of sight of the source the reader reads, and a program run without its project would lose it.
4. **Default to `en`.** A hidden default that is wrong for every program not written in English. Refused by "No hidden defaults".
5. **Read the browser's `Accept-Language`.** That says what the person reads, not what the page is written in. A page in English sent to a French reader is still English.

## The three tiers

- **Interface.** Every page a server sends says its language, with no change to the pages themselves. A screen reader reads with the right voice. A browser offers translation correctly.
- **Backend.** The server knows its pages' language, so a refusal or a page Corvid writes can later be written in it.
- **AI.** An assistant that reads a page through the server's declared actions gets typed data, not the page, so nothing changes for it. An assistant reading the page itself (a browser assistant) is told the language by the page.

## Interpreter and native code

The declaration is read into the IR's server description. `with_look` takes the language as a parameter. Both servers call `with_look` today, so a built server writes the same `lang` from the same function, held by one test that serves the same program from both and compares the `<html>` tag.

## Stability

It adds a line and a warning. No program changes meaning: a page that said its language says the same; a page that said none says the declared one, or none if the server declares none. The warning is listed in the release notes under what to change.

## Slices

1. Grammar, parser, formatter, checker (the tag checked as a `Locale`; the warning), grammar.md with its drift test.
2. The server writes the declared language through `with_look`, on both servers, held by one test that compares them; the accessibility walk finds no `html-has-lang` on an example that declares it.
3. The examples declare their language; the browser chapter and the reference say how.
4. Later: the pages Corvid writes itself in the declared language, once there is a second language for their words.

## Out of scope

A page written in two languages (`lang` on a part of a page is the author's HTML); translating Corvid's own pages.
