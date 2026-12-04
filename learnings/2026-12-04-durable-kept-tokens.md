# 2026-12-04: Kept sign-in tokens survive a restart

An identity block that keeps a provider's token now declares the key the token is stored under, in the same form a database uses:

```corvid
identity users:
    encryption: key(secret("IDENTITY_DATA_KEY"))
    provider github:
        keep_token: scopes("repo")
```

`corvid keys new` prints a key. With `CORVID_SERVE_DATA_DIR` set, `corvid serve` keeps each token sealed to its provider and person, so `by.token("github")` still reads it after a restart or on another instance sharing the directory. Signing out of your last session deletes your kept tokens. Leaving out the key is `E0732`.
