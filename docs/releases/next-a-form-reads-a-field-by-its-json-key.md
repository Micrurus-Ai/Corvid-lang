# A form reads a field by its JSON key

This page is the record the next release's notes copy under "what changed meaning", because a form drawn for a record with a JSON key sends a different field name. It is not a release's notes by itself.

## What changed

A form and a query string call a field what a JSON body calls it: its `@json(key: "...")`, its name in the type's `@json(case: ...)`, or else its name. Before, both ignored the key. So a field somebody else names, such as a captcha's `cf-turnstile-response`, can be declared and read:

```corvid-fragment
type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank
```

- **`form_for`, `button_for` and `address_for` send the key.** Given a value, they stopped the page with an error for such a record; they now draw it.
- **A refusal's `path` is the key,** as for a JSON body: `replyTo`, and `["cf-turnstile-response"]` for a key that is not a plain name. Its `message` is unchanged, and its `label` is still made from the field's name. A rule that is a `calc` made the label from the key, in JSON too (`ReplyTo` for the field `reply_to`); it now says the field's own (`Reply to`).
- **The Corvid name is still read** (`captcha` above). A form or a query that sends both names is refused with "Give one value here."
- **A built server reads these forms.** It refused every form whose required field had a key.
- **A key cannot be `corvid_csrf`, `corvid_form` or `corvid_back`** on a record a form sends. This is an error when you compile.

## Who is affected

Only a program that reads a form or a query into a record that uses `@json(key: ...)` or `@json(case: ...)`:

- a page script, style or browser test that finds a drawn control by the Corvid name;
- a caller that matches a refusal's `path` to the Corvid name;
- a form that sends both names;
- two fields whose keys are each other's names, which are now read by their keys.

## What to do

Use the key in those places. Pages, links and clients that send the Corvid name keep working.
