# A page with only a doctype says its language

HTML lets a whole page leave out its `<html>`, `<head>` and `</head>` tags. A route may return one:

```corvid
server boutique:
    page language: "fr"

    route GET "/" -> html:
        return "<!doctype html><title>Boutique</title><p>Ouvert</p>"
```

`corvid serve` and a built server write the tags it left out where a browser reads them as being, so a browser builds the same page, and the page then says the server's language and gets Corvid's look like any other:

```html
<!doctype html><html lang="fr"><head><title>Boutique</title>(the icon and the look)</head><p>Ouvert</p>
```

- `<html>` goes after the doctype and any comments after it. A page with an `<html>` tag anywhere is never given a second one.
- The head ends at the first thing a head cannot hold: text, or an element that is not `base`, `link`, `meta`, `title`, `style`, `script`, `noscript`, `noframes` or `template`. A page that writes `</head>` keeps its own.
- A page that says its own language (`<html lang="de">`) keeps it, and a page with its own styling keeps it.
- A page that begins with a byte order mark is read after it, and a part whose ninth byte falls inside a letter (`"ééééé"`) is finished like any other; it used to make the step that finishes a page fail.
