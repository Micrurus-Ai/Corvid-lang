# 2026-12-04: keep a person connected to their provider

Add `, refreshed` to a kept token, and Corvid renews it when it expires:

```corvid
identity app:
    encryption: key(secret("IDENTITY_DATA_KEY"))
    provider google:
        keep_token: scopes("https://www.googleapis.com/auth/calendar.readonly"), refreshed
```

Sign-in asks the person for offline access and keeps the refresh token, sealed like the access token. When `by.token("google")` finds the token expired, it is renewed once at the provider, for every request waiting on it. If the person revoked access, both tokens are deleted and the read is `None`, so your program offers sign-in again; if the provider can't be reached, the tokens are kept for the next read. Without `refreshed`, the token is kept until it expires, then reads `None`.
