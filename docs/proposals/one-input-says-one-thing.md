# One input says one thing, however it is sent

**Status:** built 2026-12-29, on `corvid serve` and on a built server. Issue #1597, readiness item 695, found by AI testers 3, 4 and 5.

**Owner's approval:** asked for on the pull request, and not given yet. Both halves answer `400` to a request that is answered `200` today. [What may change](../stability.md) calls that a change of meaning and gives it to the owner, in writing. The two halves are separate commits, so either can be taken without the other.

It continues [A refusal has one shape beside its list](a-refusal-has-one-shape.md).

## What was wrong

One program, on `main` at `9f7da89d8`:

```corvid-fragment
type NewBook:
    title: String where not_blank

action add_book(new: NewBook) -> String requires anyone:
    return new.title

server books:
    route POST "/books" form NewBook -> html:
        return body.title

    route POST "/books.json" body NewBook -> json String:
        return body.title
```

| Sent | Answered, by both servers |
| --- | --- |
| JSON `{"title": "Dune", "extra": 1}` | `400`, `extra` named |
| a form, `title=Dune&extra=1` | `200`, and `extra` is dropped with no word to anyone |
| a form, `title=&title=Dune` | `400`, "Give one value here." |
| JSON `{"title": "", "title": "Dune"}` | `200`, and `Dune` is stored |

Each pair is one mistake, refused when it arrives one way and taken when it arrives the other.

- **(a) A dropped field is a mistake nobody hears about.** A form that sends `ttle`, or a page still sending a field that was renamed, looks as if it worked. JSON says so.
- **(b) A repeated key is a body that says two things.** Whatever stands in front of the program (a proxy, a log, a person reviewing the text) may read the first `title`; the program reads the last. RFC 8259 says the names in an object should be unique, and that what a reader does otherwise is unpredictable. So one body can show a checker one value and hand the program another.

## The decision

**A posted form refuses a field nobody declared, as JSON does. JSON refuses a key given two values, as a form does.** Each is refused by its name, in an entry of the `refused` list, in the sentence the other way of sending already had.

```json
{ "error": "invalid_form", "detail": "`extra`: This is not a field of what is expected here.",
  "path": "extra", "rule": "no field (`NewBook` declares no `extra`)", "message": "This is not a field of what is expected here.",
  "expected": "no field (`NewBook` declares no `extra`)", "found": "a value",
  "refused": [{ "path": "extra", "in": "body", "label": "Extra", "message": "This is not a field of what is expected here.",
                "found": "a value", "rule": "no field (`NewBook` declares no `extra`)", "missing": false }] }
```

```json
{ "error": "invalid_body", "detail": "`lines[1].quantity`: Give one value here.",
  "path": "lines[1].quantity", "rule": "one value", "message": "Give one value here.",
  "expected": "one value", "found": "2 values",
  "refused": [{ "path": "lines[1].quantity", "in": "body", "label": "Quantity", "message": "Give one value here.",
                "found": "2 values", "rule": "one value", "missing": false }] }
```

**Neither shows a value.** The value of a field nobody declared may be a password typed into the wrong form, and no type says what a repeated key holds. The answer names the field and has no `value`; `found` says "a value" or "2 values". The run's record keeps the status and the `error` code, as for any refusal. Tests send a secret both ways and look for it in the answer, the page, the log and the traces.

### Which fields a form may carry that the program did not declare

Three, and they are Corvid's own. The one list is `FORM_OWN_FIELDS` in `corvid_types::action_input`, which already decided what no input may be named; both servers now read this rule from it too.

| Field | Who sends it | What it carries |
| --- | --- | --- |
| `corvid_csrf` | `form_for`, `button_for`, the page's script | the form's CSRF token |
| `corvid_form` | `form_for` | the form's own number, for its button's words |
| `corvid_back` | a form drawn again after a refusal | the page it came from |

What else was looked for, and what happens to it:

| What | Now |
| --- | --- |
| The request key, a run asked for with `Prefer`, the page's state | sent as headers by the page's script, never as fields. Nothing to let through |
| A submit button Corvid draws | has no `name`, so it sends nothing |
| A hand-written form's button with a name (`<button name="save">`) | refused, named. Remove the `name`, or declare the field: `reading_list`'s checkpoint form does (`command: String`) |
| `_charset_`, a `dirname` field, an image button's `x` and `y` | a browser sends these only where the page's author wrote them. Refused, named, and the author removes them or declares them |
| A captcha's field (`cf-turnstile-response`) | refused. Its name is not a name a Corvid field can have, so it cannot be declared yet: see [what it costs](#what-it-costs) |
| A browser extension | the ones people use fill fields that are there; they add none. One that adds a field is refused by name |
| The query string on a form's address (`POST /books?utm_source=x`) | not read by a route that declares no `query`, and not part of the form. Unchanged |

No fourth name is let through "in case". A list with `submit` or `x` in it would drop a program's own misspelt field in silence, which is the fault being fixed.

### A query keeps ignoring what it does not know

`GET /books?title=Dune&utm_source=mail` is answered as before, and `utm_source` is ignored. A link is copied, mailed and shared, and what carries it adds to it: `utm_source`, `fbclid`, `gclid`. The person who follows it cannot take the parameter out, and a page that refused them would be a broken link. A form is written by the page that sends it, so its author can. The guide now says which is which.

### A verified delivery's form is read as its JSON is

A route with `verified` takes a provider's signed call, and a provider adds fields without notice. Its JSON body's undeclared keys have always been skipped, and so are its form's: a chat service signs a slash command and posts it as a form with a dozen fields.

### Where JSON from outside is read

One reader finds a repeated key: `corvid_public_json::repeated_keys::read_noting_repeats`. It is `serde_json`'s own walk of the text, building the same `Value` and noting each repeat as it goes, so there is no second parser, and a body that repeats nothing costs what it cost. `SentJson` reads through it.

| Read | Goes through it | Refused |
| --- | --- | --- |
| A route's JSON body, an action's JSON input | yes | yes, `400` |
| An assistant's `tools/call` | yes | yes. In `arguments`: a tool error with the same `refused` list, so the assistant can correct it. In the call itself (two `name`s, two `id`s): JSON-RPC `-32600`, before anything in it is believed |
| A person's grant to an assistant, `POST /__delegations` | yes | yes, `400`. `"mode": "confirm", "mode": "allow"` must not become `allow` |
| `corvid act --json` | yes | yes, before the action runs or the call is sent |
| `corvid jobs enqueue --payload`, `corvid jobs schedule add --payload` | yes | yes, before the job is stored |
| A verified webhook's body | yes | **no.** Its provider writes it and signs every byte, so nobody between can have shown another value. It is read as an unknown field there is: leniently. Refusing would only make the provider send it again |
| `T.from_json(text)`, `from_json_strict` | yes | **no.** The program chose to read this text and gets the last value, as before. A strict reading that refuses it is worth having, and is a change of its own |
| A model's reply | no | **no.** Refusing would ask the model again, at a cost, for an answer whose last value is what every other reader of it takes. Its declared type and rules are still checked |
| A tool's result, an MCP server's reply | no | **no.** The program called it and trusts it as far as its type |
| An action called over a live page's socket | yes, as a request's body: the frame's text for the input is handed on as it was written | yes. The frame's own few keys are declared, and its reader already refuses one given twice |
| `corvid.toml` | no | already refused: TOML does not allow it |
| A trace, a lock file, Corvid's stores | no | no: Corvid writes them |

### Order and the rest of the body

A form's undeclared fields are listed last, by name, after every refused field the form declares. The first entry is what `detail` says and what a page starts at, and it should be something the reader can act on: a person can fill in a field the form shows them, and can do nothing about one it does not show, which is gone when the form comes back. A JSON body keeps its order, the undeclared keys first: its reader is a program, whose misspelt key explains the missing field after it, and moving them would change `detail` for callers of today. A body with a repeated key is refused for its repeated keys and is not read further: which of the two values a rule would be asked about is the thing that is not known.

## Stability

Read against [what may change, and how you will be told](../stability.md).

**It is a change of meaning, and this proposal does not claim otherwise.** The case for "New refusals" (something that was a mistake all along) is real: a form's extra field and a repeated key are both mistakes, and `docs/reference/cli.md` says of an action's input that a field which is not part of it "is refused as undeclared", without saying "in JSON only". But that heading is about what the *compiler* refuses, where the author sees the refusal before anyone else does. Here a program that compiles as before answers `400` to a caller it answered `200`. "What a server answers" covers exactly that: "The status a route or an action is answered with is part of what a program does, because its callers read it." The caller may be a page in someone's cache or a client nobody can ask. So: its own heading in the release notes, old beside new, and the owner's yes first.

The page also asks for a warning in the release before "wherever the compiler can see the affected code". It cannot: the callers are outside the program.

### A warning in the server's log first?

The other path is one release that accepts as before and writes a line naming the field, then the refusal.

- For it: nobody's working form stops on the day of an upgrade.
- Against it: the person who could fix the form reads the page, not the server's log. Anyone on the internet can write lines to that log by posting forms. It is a second behaviour to build, test on both servers and remove. And Corvid is about to launch: until then the callers that could break are the examples in this repository and a handful of testers, all of whom can be asked.

**Recommendation: refuse, both halves, before the launch, with no warning release.** After the launch the same change should go through a release of warning. If the owner would rather take one half, take (b): nobody sends a key twice on purpose, and it is the half that lets a value past a checker. (a) can then follow a release that warns.

### Run against this repository

Every `route POST ... form` in `examples/` and the book was read against the fields its pages send: `booking`, `book_suggestions`, `expense_tracker`, `notes_with_answers`, `palette`, `reading_list` (with its hand-written forms and its named `command` button), `reading_summaries`, `rgb_picker`, `room_bookings`, `storefront`. None sends a field it does not declare, and no script posts a key twice. What ran is in the dev-log.

One test sent a field its form does not declare beside a required one left out (`serve_failure_pages`), and its page now counts two things to fix. `scripts/verify_reading_list.py` posts an old page's form to a release that renamed its field; it was refused before, naming the new field, and still is.

## What it costs

- **A page left open across a release that removed a field** still sends it. Before, that form was accepted; now the person gets it back once, without the field and holding what they typed, and sends it again. A renamed required field was already refused.
- **Another service that posts forms to a route with no `verified` line** sends fields the program did not declare, and may add more. Such a route must declare them, as a JSON `body` route already must, or take `body Bytes`. When the service signs its calls by a scheme `verified` knows, that line is the better answer.
- **A field whose name is not a Corvid name** (`cf-turnstile-response`, `g-recaptcha-response`) cannot be declared for a form: `@json(key:)` names a JSON key only. Until a form reads it, such a widget's page sends its form through its own script. This is worth building and is reported with this change.

## Three tiers

- **What the backend knows that the others can use.** It holds the declared fields, so it can say which field is not one. The page that sent it and the assistant that called it both get the name.
- **What the interface gives a person for free.** A refused form comes back holding what was typed, without the undeclared field, and the sentence is listed at the top. Sent again, it goes through.
- **What an assistant can do with it.** A call that says two things is a tool error naming the argument, which it corrects and sends again. What it was granted, and what it called, can no longer depend on which of two values is read.

## Native code

Both servers call the same three functions (`undeclared_fields`, `keys_given_twice`, `read_noting_repeats`), and a test sends each request to both and compares the answers whole.

## Alternatives considered

- *Ignore unknown fields in JSON too.* It makes the two ways alike by dropping the check that catches a renamed field.
- *Let the source say which* (`form NewBook, extra fields: ignored`). A policy nobody has asked for. A field that may be there can already be declared as an `Option`.
- *Refuse a repeated key as `invalid_json`.* It is JSON. The caller would be told nothing about where, and could not mark the field.
- *Refuse only when the two values differ.* A caller that sends a key twice is broken either way, and "sometimes" is harder to test against than "never".
