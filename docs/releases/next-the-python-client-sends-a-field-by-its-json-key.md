# The Python client sends a field by its JSON key

This page is the record the next release's notes copy under "What changed meaning", because the generated Python client sends a different field name. It is not a release's notes by itself.

## What changed

The client that `corvid generate sdk --language python` writes sends the fields of a form and of a query by their JSON keys. It sent the Corvid names. It already sent the keys in a JSON body, and the TypeScript client sends them everywhere.

```corvid-fragment
type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank
```

`client.post_comments(NewComment(name="Ana", captcha="tok"))` now sends `cf-turnstile-response=tok`. Your Python code does not change: the field is still `captcha`.

## Who is affected

Only a client that sends a form or a query from a record with `@json(key: ...)` or `@json(case: ...)`.

## What to do

**Update the app before its clients.** An app on this release reads both names, so a client you already have keeps working. An app on an earlier release does not read the key:

| The earlier app runs on | A required field | An optional field |
| --- | --- | --- |
| `corvid serve` | refused with 400, "Fill this in." | **ignored: the app reads `None`, and nothing says so** |
| a built server | refused with 400 | refused with 400 |

A built server on an earlier release refused such a field under its Corvid name too.

If two fields have keys that are each other's names, write the client again: an earlier client's two values arrive swapped.
