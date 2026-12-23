# A part of a page is sent as a page

Status: proposed and built 2026-12-22, on `corvid serve` and in a built server. Readiness item 285, issue #1200. It changes what a correct program's route sends, so under [What may change](../stability.md) it needed the owner's written approval: the owner approved it on 2026-12-23, to ship in 0.2.7 without a warning release, as 0.2.7's other pre-1.0 changes do (see [Stability](#stability)).

## The gap

A route that answers `html` and returns only part of a page is sent exactly as written:

```corvid
traces: none

type Booking:
    seats: Int

server tickets:
    page language: "fr"

    route POST "/book" form Booking -> html:
        if body.seats > 4:
            return status 422 "<h1>Choisissez quatre places au plus</h1>"
        return "<h1>Places disponibles</h1>"
```

The browser builds a page around it, but that page has no `lang`, no `<title>` and no `<head>` for Corvid's look. A screen reader reads it in a guessed voice and announces it with an empty name, and the page has none of the look every other page a server sends gets. `page language: "fr"` (#1168) cannot help: there is no `<html>` to write it on. A first program often returns a heading or a sentence, and the book's own refusal example does.

## The decision

**The server finishes a part of a page into a whole page**, on both servers, through the one step that already finishes every page a program returns (`corvid_runtime::page_look::with_the_look_it_declares`):

```html
<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Places disponibles</title>(the look)</head><body><main><h1>Places disponibles</h1></main></body></html>
```

- **The head is the one `ui.page` writes**: the character set, the viewport, then the title. The language and the look are then added by the steps that add them to every page, so a finished part is given exactly what a page from `ui.page` is given, and nothing is written twice.
- **The language only when the server declares one.** Without `page language`, the `<html>` says none, as a page from `ui.page` says none, and `corvid check` already warns about that server (W0702). Corvid does not guess a language.
- **The title** is the text of the part's first heading (`h1` to `h6`). With no heading, it is the part's own text, cut at a word to about 70 characters (`<p>Write a name.</p>` is titled "Write a name."). With no text at all, it is the route's path. Its text is the part's text as written, with its tags taken out; a `<` or `>` left in it is written `&lt;` or `&gt;`, so the title can never end early or open an element. A part that has its own `<title>` keeps it, and none is added.
- **`<main>`**: the part is put in a `main` element, so a screen reader's "skip to the main content" lands on it, unless it has a `main` of its own.
- **The status is unchanged**: `return status 422 "<h1>…</h1>"` is still answered `422`, now with a whole page.

### What counts as part of a page

A document is part of a page when it has no `<html`, `<head>` or `<body>` start tag (read in any case, and never `<header>` or `<html-card>`) and does not begin, after white space and comments, with a doctype. A document its author began as a whole page in any of those ways is left as written: the author chose its shape, and `page language` and the look still reach it as before.

### A part a script fetches is sent as it is

A page script that fetches a part of a page and puts it into the page it is on (the way htmx, or a hand-written `fetch`, swaps content in) must get the part alone: a whole document put into a `<div>` would nest a second `<html>` in the page. The server tells the two requests apart by what the browser says about the request:

- **`Sec-Fetch-Dest`** names what the browser is loading, and a script cannot change it (it is a forbidden header name). It is `empty` for every `fetch` and `XMLHttpRequest`. A page the person opens is `document`; one in a frame or an embedded object is `iframe`, `frame`, `embed` or `object`; those are finished. Any other value (`empty`, `image`, `script`, ...) is not a document a person reads, and gets the part as it is. (Found while building: a test program answers `/favicon.ico` from an `html` route, which a browser loads as `image`.)
- **`HX-Request: true`**: htmx sends this with each of its requests, which also covers a browser too old to send `Sec-Fetch-Dest`.

A request that says neither, such as `curl` or a program, gets the whole page. The default is the page a person can use; a script that wants the part says so as every browser already does.

Because one address can now answer either, every `html` route's answer says `Vary: Sec-Fetch-Dest, HX-Request`, so a cache never gives the part to a person or the page to a script.

`Accept` was considered and refused as the signal: a script's `fetch` and `curl` both send `*/*`, so it cannot tell a script from a program, and a script may send `Accept: text/html` itself.

## Alternatives

1. **Finish the part into a page, chosen.** Every page a server sends then says its language, has a name, and has Corvid's look, with no change to the program. It is the "Accessible by default" rule: Corvid sends the page, so Corvid can guarantee it.
2. **`corvid check` says the route returns part of a page.** The compiler sees only a part written as a literal; one built by a function (`ui.text(reason).html`, `form_for(...)`) is invisible to it, so the warning would miss most cases, and the author would still have to wrap every part by hand. A warning is a lesser version of the fix, not an alternative to it.
3. **Both: warn, then finish a release later.** The stability page asks for a warning in the release before a change of meaning where the compiler can see the code. Here the warning would tell the author that a page will gain a head they cannot see today, and ask them to do nothing; it delays the accessibility fix by a release for no action on the author's part. This is the owner's call; see [Stability](#stability).
4. **Finish a part only when the request names `text/html` in `Accept`.** `curl` and programs would keep the bare part, but a browser too old to send `Sec-Fetch-Dest` still names `text/html`, so this is no safer than the chosen rule, and it leaves `curl` showing a page different from the one a person sees.
5. **Title from the server's name.** A server is named for the program (`tickets`), not for the page, so a screen reader would announce every part of every page by the same word.

## The three tiers

- **Interface.** Every page a server sends says its language, has a title, sits in a `main` landmark and has Corvid's look, whatever the route returns. A script that swaps parts in gets parts.
- **Backend.** One function decides what a part of a page is, how it is finished, and which requests take it as it is; both servers call it.
- **AI.** An assistant using the server's declared actions gets typed data, not pages: nothing changes for it. An assistant reading a page in a browser is told its language and its name by the page.

## Interpreter and native code

`corvid_runtime::page_part` holds the rule. `corvid serve` reads the two request headers and passes what they say to `with_the_look_it_declares`. A built server hands the runner of an `html` route the two headers' values (`CORVID_PAGE_FETCH_HEADERS`, a JSON object), and the runner passes what they say to the same function. Both servers add the same `Vary`. One test serves the same program from both and compares whole bodies.

## Stability

This is a change of **Meaning** on [What may change](../stability.md) ("A change to what a correct program computes or does"): the body an `html` route sends for a part of a page changes. Its status does not (so "What a server answers" is not touched), and a browser already built a page around the part: the person sees the same content, now with a title, a language, the look and a `main` landmark. A script that fetches the part gets it unchanged. A program that reads the body without saying it is a script (`curl`, a test) gets the whole page; the part is inside its `<main>`.

What that heading asks:

- **Its own heading in the release notes, old beside new**: `docs/releases/next-a-part-of-a-page-is-sent-as-a-page.md`.
- **A warning in the release before, where the compiler can see the code**: not built (alternative 3). The owner decides whether this change ships without one.
- **The owner's written approval on this proposal, after running it against every example, recipe and reference application**: what it alters in this repository is listed below. Until the owner approves, the pull request is not queued.

What it alters in this repository, from a search of every `-> html` route's returns:

- `docs/book/19-browser-views.md`: the refusal example (`"<h1>Choose at most four seats</h1>"`, `"<h1>Seats available</h1>"`), and the form returned alone (`return form_for("POST /book", "Book seats")`). Each is now a whole page.
- `examples/reading_list`: `POST /suggest` returns `ui.text(reason).html` when no suggestion can be made; a person who posts the form now gets a whole page.
- No example returns a literal part of a page.
- Twelve of the repository's test programs read an `html` route's answer as text (`"Ada owes 12.50"`, `"milk & tea"`, `"<h1>Shop</h1>"`) without saying they are a script, and now get the whole page: `native_routes`, `serve_smoke`, `serve_failure_pages`, `serve_calc_rules`, `serve_refusals_in_words`, `serve_a_range_on_a_decimal`, `serve_at_most_places_on_a_decimal`, `serve_a_rule_on_an_optional_field`, `a_live_page_holds_an_optional_field`, `a_public_page_knows_who_is_signed_in`, `a_form_to_a_signed_in_route_carries_its_token` and `a_servers_pages_say_their_language_on_both_servers`. They read the part from inside `<main>` now (`serve_support::the_part`). This is the clearest measure of who the change reaches: a program that uses an `html` route as a text answer, which a `json` route serves better.

## Out of scope

- A document that begins with a doctype but has no `<html>` start tag (`<!doctype html><title>…</title><p>…`): the author began a whole page, and it is left as written, without a language. Writing `lang` on such a page would mean adding an `<html>` element the author left out. Filed as readiness item 307, and built on 2026-12-23: a whole page that leaves out its `<html>`, `<head>` or `</head>` tag has each written where a browser reads the element as beginning or ending (`page_part::with_the_tags_it_left_out`), so the page a browser builds is the same, and the steps that write the language and the look find them.
- Finishing the parts Corvid itself sends to page scripts (none today).
