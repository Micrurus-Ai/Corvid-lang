# 2026-12-01: `corvid auth grant` gives a person a role

An app whose routes or approvals require a role can now have that role given to someone without touching the database:

```
corvid auth actors                          # who has signed in, with their ids and roles
corvid auth grant reviewer --to <actor-id>
corvid auth revoke reviewer --from <actor-id>
```

- They act on the store `corvid serve` uses: pass `--data-dir`, or set `CORVID_SERVE_DATA_DIR` as for serve.
- The role must be one the program's `identity` block declares, and the person must have signed in once.
- Each grant and revoke is recorded in the auth audit log. A revoke signs the person out, so the change applies at once.
