# A page for the person who approves

Market readiness, item 66. Status: decided, to build.

## The problem

A route that reaches an `approve` answers `202` and waits for a person. That person has no page. `corvid serve` offers:

```text
GET    /__approvals                -> list pending approvals
POST   /__approvals/<id>/approve   -> approve + re-execute the original request
POST   /__approvals/<id>/deny      -> deny + drop the pending invocation
```

All three speak JSON. In the outsider dry run, approving one refund took `curl`, the session cookie, and a CSRF token copied out of a second cookie. The manager in the brief is someone with a browser.

The person who asked is no better off. A browser that posts a form to an approval-gated route is shown the `202` JSON receipt.

The standard library's `approvals.cor` already says `corvid serve` has a "browser approver". It does not.

## The design

No new syntax. The author writes what they write today:

```corvid
@approval(role: "manager", risk: "refund", data: "ticket", expires_ms: 900000, max_cost_usd: $0.0, irreversible: true)
route POST "/refund" body CloseRequest -> json String requires authenticated:
    return close_as_refunded(body.id)
```

and the served app gains two pages, each at an address that already exists.

### The approver's page

`GET /__approvals`, asked for by a browser (`Accept: text/html`), is a page. Asked for by a program, it is the JSON it is today. This is the rule the failure pages already follow.

The page lists the requests this person may decide, oldest first. Each shows:

| Shown | From |
|---|---|
| What is asked | the `approve` name and its arguments: `CloseAsRefunded(1)` |
| Who asked, and when | the verified requester and the request's age |
| When it expires | the policy's `expires_ms` |
| The policy's labels | `risk`, `data`, the cost limit, and "cannot be undone" when `irreversible: true` |
| Approve and Deny | two forms that post to the existing endpoints |

After a decision the browser is sent back to the page, with one line saying what happened: "Approved: Ticket 1 refunded", or the reason it failed.

Who sees what is the existing rule, unchanged:

- Not signed in: sent to sign-in, then back.
- Signed in without a role that may decide: the page says so and lists nothing.
- A request the person made themselves is listed with "you asked for this; someone else must decide", and no buttons.
- Only the person's own tenant is listed.

The forms carry the CSRF token in the `corvid_csrf` field, which the endpoints already accept from a form.

### The requester's page

A browser whose form post is answered `202` is shown a page in place of the JSON: "This needs approval. A manager has been asked." with the request's name and a link back. The page checks the request's state when reloaded: still waiting, approved with the result, denied, or expired.

A program still gets the `202` JSON receipt.

### Where the pages are announced

The start-up list names the page:

```text
  GET    /__approvals                -> pending approvals: a page for approvers, JSON for programs
```

## What each tier gets

- **Backend.** Nothing new to write. The policy on the route is the one definition; the page reads it.
- **Browser.** An approver's page and a requester's page with no code in the app. The arguments are rendered by the same typed rendering a form uses, so a `Money` or a record argument reads as the app shows it elsewhere.
- **Assistant.** An assistant's call that reaches an `approve` waits in the same queue and appears on the same page, marked as asked by the assistant on behalf of its person. An assistant is never offered the approve or deny endpoints: deciding stays with a signed-in person.

## Alternatives considered

- **A component the author places (`ui.approvals()`).** It lets the page match the app, but every app must then remember to build one, and the first approval a newcomer writes still has no page. A built-in page first; a component that renders the same list inside the author's own page can follow.
- **A separate address (`/approvals`).** It could collide with a route the app declares. `/__approvals` is already reserved.
- **Approve by link in an email or chat message.** Useful, and a delivery choice the app owner must make (which service, whose address). Not in this slice; the page is what such a link would open.
- **Showing the arguments as JSON.** Simpler, but the approver is the person least likely to read JSON, and the types are known.

## Slices

1. The approver's page: the list, Approve and Deny forms, the line after a decision, the three "who sees what" cases, the start-up line. Tests with a real `corvid serve`: a manager approves in two requests with no token copied by hand; a helper sees no buttons; a signed-out browser is sent to sign in.
2. The requester's page for a `202`, and its state on reload.
3. The same list as a component for the author's own page.
4. The standard library comment corrected when slice 1 lands, since it then becomes true.

## Not in this proposal

- Notifying the approver (email, chat). See above.
- A built server. Its routes with `@approval` are refused by name today; the page comes with them.
- Approving several requests at once, comments, and delegation in the page. The command line has them (`corvid approvals batch`, `comment`, `delegate`).
