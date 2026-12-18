# A page you may not open says why, and where to go

2026-12-17

A person signed in without the permission a page needs is now told so in words, and is given somewhere to go:

```corvid
server books:
    route GET "/ledger" -> html requires permission("board.edit"):
        return "<h1>Ledger</h1>"
```

Opening `/ledger` without `board.edit` shows **You cannot open this page**, "Your account does not have the permission this needs.", a link to sign in as someone else, and **Back**.

- Before, the page said "Forbidden", and its Back link went to the page the person came from. Straight after signing in, or after a reload, that was the refused page itself, so Back answered "Forbidden" again.
- Back now never leads to the page that was just refused, or to a sign-in page. It leads to `/`, and is left out when `/` is the refused page.
- A form posted from a page still goes back to that page.
- `corvid serve` and a built server answer alike; one test runs both.
