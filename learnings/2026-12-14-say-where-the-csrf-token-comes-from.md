# 2026-12-14: a refused request says how to send the CSRF token

A signed-in request that changes something and does not carry the session's token is still refused with `403`, and the answer now says what to do:

```json
{"error": "csrf validation failed",
 "detail": "a signed-in request that changes something must carry the session's CSRF token: send the value of the `corvid_csrf` cookie in the `X-CSRF-Token` header, or in a form's `corvid_csrf` field, which a form made by `form_for` or `button_for` fills in when the page's script runs"}
```

`error` is unchanged, so a client that matches on it keeps working. A browser sees the same sentence on the refusal page.
