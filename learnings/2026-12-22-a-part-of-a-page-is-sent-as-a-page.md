# A part of a page is sent as a page

A route that answers `html` can return only part of a page:

```corvid
server greetings:
    page language: "fr"

    route GET "/" -> html:
        return "<h1>Bonjour</h1>"
```

`corvid serve` and a built server send it as a whole page: `<html lang="fr">` when the server declares a language, a `<title>` from the part's first heading (or its own text, or the route's path), Corvid's look, and the part inside `<main>`. A refusal (`return status 422 "<h1>…</h1>"`) keeps its status. A document with an `<html>`, `<head>` or `<body>` tag, or one that begins with a doctype, is sent as written.

A page script that fetches the part to put into its page gets the part alone: a browser sends `Sec-Fetch-Dest: empty` with every `fetch`, and htmx sends `HX-Request: true`. Only a request a browser makes for a page a person reads (`Sec-Fetch-Dest` of `document`, `iframe`, `frame`, `embed` or `object`), or one that says nothing such as `curl`, gets the whole page. Every page a route sends says `Vary: Sec-Fetch-Dest, HX-Request`.
