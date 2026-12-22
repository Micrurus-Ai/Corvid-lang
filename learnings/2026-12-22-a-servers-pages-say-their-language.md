# A server's pages say their language

A server says once what language its pages are written in:

```corvid
server library:
    page language: "en"

    route GET "/" -> html:
        return ui.page("Library", [ui.text("Welcome")])
```

`corvid serve` and a built server then send each page whose `<html>` says no language with `lang="en"`, so a screen reader reads it in the right voice. A page that says its own language keeps it (`ui.page_in_language("fr", ...)`, or HTML with its own `<html lang="...">`), and a page with no `<html>` is sent as it is.

The tag is checked as a `Locale` is: `page language: "en_US!"` is the error `E0743`, which names it. A server whose routes answer `html` and that declares no language gets the warning `W0702` at `corvid check`, once per server, with the line to add. Corvid never guesses the language.
