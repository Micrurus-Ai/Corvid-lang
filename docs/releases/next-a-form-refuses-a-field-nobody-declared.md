# A form refuses a field nobody declared

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What changed meaning

**A posted form with a field the program does not declare is answered `400`, where the field was dropped and the form accepted.** For a route's form and an action's, on `corvid serve` and on a built server.

| Sent to a `NewBook` with `title` and `pages` | Before | Now |
| --- | --- | --- |
| JSON, `{"title": "Dune", "pages": 500, "extra": 1}` | `400`, naming `extra` | the same |
| a form, `title=Dune&pages=500&extra=1` | `200`, and `extra` was dropped | `400`, naming `extra`: "This is not a field of what is expected here." |
| a link, `/books?title=Dune&pages=500&utm_source=mail` | `200` | the same |

**Why.** One input was checked two ways by how it arrived. A form with a misspelt field, or a page still sending a field you renamed, looked as if it had worked.

It is listed after any other refused field, so the first thing said is one the form shows. A person's browser gets the form back holding what was typed, without that field, so sending it again goes through. What was typed into the undeclared field is not in the answer, the log or a trace.

**What still goes through:** the three fields Corvid's own forms add (`corvid_csrf`, `corvid_form`, `corvid_back`); a query's undeclared parameters, which links gather; and a form posted to a `verified` route, whose provider adds fields without notice.

**What to do.** Forms made by `form_for` and `button_for` need nothing. For a form you wrote by hand, or a program that posts one: send only the fields the record or action declares. A button with a `name` (`<button name="save">`) sends a field: remove the name, or declare it (`save: Option<String>`). If another service posts forms to your route, declare the fields it sends, or give the route a `verified` line where the service signs its calls.

**A captcha's field must be declared.** A form that carries `cf-turnstile-response` or `g-recaptcha-response` is refused until its record has the field. Name it by its JSON key, which a form now reads ([release note](next-a-form-reads-a-field-by-its-json-key.md)):

```corvid-fragment
type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String
```

Declaring it does not check it. Your program sends the token to the captcha's service and decides on the answer.
