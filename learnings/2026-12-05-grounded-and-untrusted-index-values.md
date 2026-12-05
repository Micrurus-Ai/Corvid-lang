# 2026-12-05: an untrusted or a grounded index

An index or a map key may now be untrusted or grounded, and it marks what it reads:

```corvid
choice = fetch_choice(url)             # untrusted Int
payee = payees[choice]                 # untrusted, though every payee is trusted text
approve Pay(payees[trusted(choice)], 100.0)   # vouch for the choice to use it
```

Before, the compiler refused the index and asked for an `Int`.

- The item is untrusted because the page chose it. It cannot reach a dangerous call until `trusted(...)` vouches for the choice.
- A grounded index grounds the read: `names[rank]` carries the rank's sources, after the list's when the list is grounded too.
- Not yet: a grounded index in a binary built with `corvid build`; it runs with `corvid run`.
