# The Python client sends a field by its JSON key

A field with `@json(key: "cf-turnstile-response")` is sent under that key by the generated Python client, in a form and a query as in a JSON body. In Python it keeps its Corvid name, `captcha`.

Update the app before you write its client again. An app served by an earlier `corvid serve` ignores an optional field sent by its key, and does not say so. [What each earlier server does](../docs/releases/next-the-python-client-sends-a-field-by-its-json-key.md)
