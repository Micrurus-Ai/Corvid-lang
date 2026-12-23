# A part of a page is sent as a page

This page is the record the next release's notes copy under "What changed meaning". It is not a release's notes by itself.

## What changed

A route that answers `html` and returns only part of a page is now sent as a whole page, on `corvid serve` and on a built server alike.

```corvid
server greetings:
    page language: "fr"

    route GET "/" -> html:
        return "<h1>Bonjour</h1>"
```

Before, the body was exactly `<h1>Bonjour</h1>`. Now it is:

```html
<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Bonjour</title><link rel="icon" …><link rel="stylesheet" data-corvid-look …></head><body><main><h1>Bonjour</h1></main></body></html>
```

- The title is the part's first heading's text; with no heading, its own text, cut at a word to about 70 characters; with no text, the route's path. A part with its own `<title>` keeps it.
- `lang` is written only when the server declares `page language`.
- The part is put in `main`, unless it has a `main` of its own, and gets Corvid's look as every other page does.
- The status is unchanged: `return status 422 "<h1>…</h1>"` is still answered `422`.
- Every page an `html` route sends now carries `Vary: Sec-Fetch-Dest, HX-Request`.

## Why

A browser built a page around the part with no language and no title, so a screen reader read it in a guessed voice and announced it with an empty name, and it had none of Corvid's look. A first program often returns a heading or a sentence.

## Who is affected

- **A person using the page**: sees the same content, now with a title, the look, and the language the server declares.
- **A page script that fetches the part** and puts it into its page: nothing changes. A browser sends `Sec-Fetch-Dest: empty` with every `fetch` and `XMLHttpRequest`, and htmx sends `HX-Request: true`; either one gets the part as it was written. So does any request a browser makes for something other than a page a person reads (`Sec-Fetch-Dest` other than `document`, `iframe`, `frame`, `embed` or `object`).
- **A program or a test that reads the body** without either header (`curl`, a client library): gets the whole page. The part is inside its `<main>`. Twelve of Corvid's own test programs read an `html` route's answer as plain text this way and were changed to read it from `<main>`; an answer a program reads is better served by a `json` route.
- **A document with an `<html>`, `<head>` or `<body>` tag, or one that begins with a doctype**: unchanged, except that a whole page that leaves out its `<html>` or its head's tags, as HTML allows (`<!doctype html><title>Shop</title><p>Open</p>`), has them written where a browser reads them as being. A browser builds the same page from it, and it now says the server's `page language` and, when it brings no styling of its own, gets Corvid's look, as a page with every tag already did.

## What to do

Nothing, for a page a person opens. A client that wants the part alone sends `Sec-Fetch-Dest: empty` or `HX-Request: true`, or reads what is inside `<main>`. See [A part of a page](../book/19-browser-views.md#a-part-of-a-page).
