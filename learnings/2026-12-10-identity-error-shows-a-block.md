# 2026-12-10: the error asking for an `identity` block shows one

A route or action that requires a signed-in caller, in a program with no `identity` block, now gets help it can act on:

```text
Help: add an `identity` block, which says how people sign in; the sign-in routes and the typed `actor` come from it. The smallest one:

    identity people:
        provider google
        provisioning:
            first_login: open
            tenant: fixed("main")

`first_login: open` lets anyone who signs in become a user; to admit only people you invite, write `first_login: invited` with `tenant: from_invitation`. To try the app on this computer without registering with a provider, run `corvid serve --dev-sign-in`.
```

The block shown is checked by a test: pasted into the program, it compiles.
