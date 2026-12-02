# 2026-12-01: `corvid auth invite` lets an invited-only app admit someone

For an app whose identity block says `first_login: invited`:

```
corvid auth invite ada@example.com --role reviewer --expires-in 7d
```

- Their first sign-in with that email redeems the invitation and gives them the role.
- The lifetime is required: `7d`, `12h` or `never`.
- The role must be one the program declares.
- If the program takes the tenant from the invitation, name it with `--tenant`.
- For an open-signup app, use `corvid auth grant` after the person signs in.
