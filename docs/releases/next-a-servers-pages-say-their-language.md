# A server's pages say their language

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

A `server` block takes one more line, `page language:`, the language its pages are written in:

```corvid
server library:
    page language: "en"

    route GET "/" -> html:
        return ui.page("Library", [ui.text("Welcome")])
```

- The text is a language tag, such as `"en"`, `"fr"`, `"pt-BR"` or `"sw"`. It is checked when the program is checked, as a `Locale` is. A tag that is not a language is the error `E0743`, which names it.
- `corvid serve` and a built server write `lang="en"` on each page whose `<html>` says no language of its own, such as a page from `ui.page`. A screen reader then reads it in the right voice, and a browser offers translation from the right language.
- A page that already says its language keeps it: a page from `ui.page_in_language`, `ui.navigation_page`, `ui.page_with_landmarks`, or HTML a program writes with its own `<html lang="...">`.
- A page with no `<html>` element (a route that returns only `"<h1>Hello</h1>"`) is sent as it is.
- A server that declares no language sends its pages exactly as before.

## What to change

A server whose routes answer `html` and that declares no `page language` gets a warning at `corvid check`, once per server, `W0702`:

> the pages of server `library` do not say their language: add `page language: "en"` (or the language they are written in) to the server

Add that line to the server, with the language its pages are written in. It is a warning: the program still compiles and runs, and its pages are sent as before. Corvid does not guess the language, because a guess of English would be wrong for every program not written in English.

## What did not change

No page changes unless its server declares a language. The pages Corvid writes itself (the sign-in page, a refused form's page, the approver's pages) still say `lang="en"`, which is true of their words.
