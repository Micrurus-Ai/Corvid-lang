# A form reads a field by its JSON key

A field that somebody else names can be read from a form or a query string: give it the outside name with `@json(key: "...")`, as for JSON.

```corvid
type NewComment:
    name: String where not_blank
    @json(key: "cf-turnstile-response")
    captcha: String where not_blank

action add_comment(new: NewComment) -> String requires anyone:
    return new.name
```

The program reads `new.captcha`, and the page's form sends `cf-turnstile-response`, which is what the captcha adds to it. A form that Corvid draws sends the key too, and a refusal names the field by it. A page or a link that sends the Corvid name still works; one that sends both is refused.
