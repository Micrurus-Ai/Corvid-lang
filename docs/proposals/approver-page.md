# A page for the person who approves

Market readiness, items 66 and 66a. Status: the pages are built on both servers; telling the approver and the component are open (see "The rest of the page").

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

## The rest of the page (readiness 66a, 2026-12-21)

Where each part the readiness list names stands:

| Part | State |
|---|---|
| The person who asked sees only a notice with the approval's id | Done for an action's form: **Sent for approval** and **See where it stands**, a page in words (#779, #915). A form posted to a *route* that waits is shown the same page, on both servers, since readiness 252. |
| A signed-out browser is refused | Done: sent to sign in and back (#852). Held on a built server too by `a_built_server_shows_the_approval_pages_as_corvid_serve_does`, from this slice. |
| Arguments shown as JSON | Done in this slice: see "Arguments in words". |
| The approver is not told something waits | Open. Decided below; it waits on the component. |
| The list as a component for the author's page | Open. Designed below. |
| "asked by dev:hana" | Done: the name the person signed in with (#832). |
| "0 seconds ago" | Done in this slice: under a minute reads "just now". |

### Arguments in words

One function, `corvid_runtime::approval_call::call_text`, writes what an approval asks wherever a person reads it: the approver's page, the page after a decision, and every sentence that names the call (a step's "now asks for", "did not run as shown"). Both servers call it.

- A plain value is written as the source writes it: `7`, `"charged twice"`, `true`, `none`.
- A record is written as its fields, each by the label its form shows: `Refund(7, (Amount: "12.50", Reason: "charged twice"))`. A list is its items in brackets.
- A value that holds a secret was kept as `<redacted>` and is written `hidden`. Its text was never kept, so it cannot be shown.

Alternatives considered. *A definition list under the heading, one row per argument*: reads well for a record, but an `approve`'s arguments have no names in what is kept, so plain values would be listed as "1", "2". *The record's type name, `CloseRequest { reason: … }`*: the source's own spelling, but the kept value does not carry its type, and braces read as code to an approver. *Rendering through the form's typed rendering*: what the design first said; the kept arguments carry no types, so this waits on the queue keeping each argument's type, which is not needed for what this slice fixes. Fields are listed in name order, since the kept record does not carry its declared order.

### Telling the approver (decided, not built)

"Told" could be a count on a page, a notice on the app's own pages, or a message sent outside the app.

- **First, in the app.** The component below shows how many requests wait for the person viewing it ("2 requests wait for your approval"), linking to `/__approvals`. Every page the author places it on tells the approver, with no service to choose and nothing sent outside the app. This is the part to build, with the component.
- **Then, a message.** Email or chat sends a request's details out of the app through a service someone pays for. That is a consequential choice (what leaves, to whom) and a business one (which service), so it is a declared policy in source, `notify:` on `@approval` naming a declared channel, never a default; and the channel itself needs the owner's word. It is not designed further here.
- **Not a push to the browser.** It would need a page left open; the count on the author's pages covers the same case without a connection per approver.

### The list as a component (designed, not built)

```corvid
route GET "/desk" -> html requires permission("approvals.decide"):
    return ui.page("Desk", [ui.approvals_waiting(), ticket_table()])
```

`ui.approvals_waiting()` draws, for the person viewing the page, the same rows `/__approvals` lists (`approval_pages::waiting_rows`), with the same Approve and Deny forms posting to the same endpoints, inside the author's page and look. With nothing waiting it draws one line. It needs:

1. A `std:ui` element that is filled at render time with the viewer's own approvals, so a page rendered for one person never carries another's. The checker refuses it on a route that signs nobody in.
2. The render step of both servers handing the element the viewer and the queue. On a built server that is the page render in generated code, which is the native session's area; it is built with that session.
3. The accessibility check in a browser, as for every new control.

It is a new piece of `std:ui` and touches both servers' page rendering, so it is a slice of its own, readiness 253.

## Not in this proposal

- Notifying the approver (email, chat). See above.
- A built server. Its routes with `@approval` were refused by name when this was written; it has since shown the same pages (#1037).
- Approving several requests at once, comments, and delegation in the page. The command line has them (`corvid approvals batch`, `comment`, `delegate`).
