# 2026-12-03: Rotate a database's data key

A database that seals `Secret` columns can move to a new data key without downtime:

```corvid
database billing:
    engine: postgres
    location: env("BILLING_DATABASE_URL")
    tls: required
    connections: 10
    encryption: key(secret("BILLING_DATA_KEY_2027"), previous: secret("BILLING_DATA_KEY"))
```

Rows sealed under either key read, and every write seals under the new one. `corvid keys new` prints a fresh key to store in the new secret. A row under a key the program does not hold is refused with that key's id, never read as missing. Only one `previous:` key is allowed at a time.

Not yet: reading a row does not seal it again under the new key. `corvid migrate rekey` (K4b), which moves every remaining row so `previous:` can go, is next on the roadmap.
