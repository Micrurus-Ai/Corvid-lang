# 2026-12-05: methods and branches on untrusted values

Untrusted text can now be handled like text. A built-in method on a value from an untrusted source runs on the value and its result stays untrusted, and an untrusted `Bool` can decide a branch:

```corvid
page = fetch_page(url)                 # untrusted
title = page.trim().to_upper()         # still untrusted
if title.length() > 2000:
    return "long"
```

Before, each of these needed `trusted(...)` first.

One new compile error protects what matters. Untrusted content may not decide **whether** a dangerous call runs (`E0119`):

```corvid
if page.contains("urgent"):
    approve Pay("boss", 5000.0)
    pay("boss", 5000.0)                # error: the page decides whether this runs
```

- It also applies after a branch that leaves early. `if page.contains("wait"): return "held"` guards every dangerous call below it in the agent. A `break` or `continue` guards only the rest of its loop.
- It applies to calling an agent that can reach a dangerous call.
- The way through is `trusted(...)` on the condition: `if trusted(page.contains("urgent")):`.

A `for` over an untrusted list works the same way: each item is untrusted, and the loop body may not hold a dangerous call.

Fixed at the same time: an item read out of an untrusted list by a `for` used to lose its untrusted mark, so it could be passed to a dangerous call. It no longer can. If a program relied on that, the compiler now points at the call; vouch for the item with `trusted(...)`.

In a native binary (`corvid build`), operators and built-in methods on untrusted values now work as they do with `corvid run`. Two native bugs are fixed with that: comparing untrusted text with `==` gave the wrong answer, and joining it with `+` was refused. A `for` over an untrusted list, and reading a field of an untrusted record, still run on the interpreter only.

A `match` on an untrusted value works too: `Some(page)` binds an untrusted `page`, and no arm may hold a dangerous call.

Still refused: `append`, `sort` and `reverse` on an untrusted list.
