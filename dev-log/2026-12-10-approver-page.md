### The person who approves has a page

**Why.** Market readiness item 66, first slice of `docs/proposals/approver-page.md`. An approval-gated route waits for a person, and that person had three JSON endpoints. In the outsider dry run, approving one refund took `curl`, the session cookie, and a CSRF token copied out of a second cookie.

**What changed.**
- `GET /__approvals` answers a person's browser with a page and a program with JSON, by the rule the failure pages already use (`Accept` lists `text/html`).
- The page lists each request waiting in the reader's tenant: the call as the source wrote it (`CloseAsRefunded(7, "charged twice")`), who asked and how long ago, when it expires, the policy's risk, data and cost labels, "cannot be undone" when it is, and Approve and Deny.
- The two forms carry the CSRF token in the reserved `corvid_csrf` field. The approve and deny endpoints now read it from a form, through the one function a form posted to an action uses (`with_form_csrf`); the check itself is unchanged.
- After a decision a browser is shown what happened ("Approved", with what the held request returned, or why it was not decided) and a link back.
- A request the reader made themselves is listed with "You asked for this; someone else must decide." and no buttons.
- The start-up list names the page.

**Decisions.**
- *No redirect with a message after a decision.* A message carried in the address could be forged into a link ("Approved: ..."). The answer to the post is the page.
- *Who may see and decide is not decided here.* The page calls the same checks as the JSON endpoints. A reader with no right to decide gets the ordinary refusal page, and so does a browser that is not signed in.
- *Arguments are shown as their JSON.* The proposal's typed rendering needs the argument types at the queue, which keeps values only. JSON of an `Int` and a `String` reads as the source does; a record reads as JSON. Narrowed, and said so below.
- Three tiers: the route's `@approval` policy is the one definition; the browser gets the page with no code in the app; a program, or an assistant reporting what waits, reads the same list as JSON.

**The proposal was wrong in one place.** It said the endpoints already took the token from a form field. They read only the header. This slice adds it.

**Not in this slice** (all in the proposal): the requester's page for a `202` beyond today's short notice, a redirect to sign-in for a signed-out browser, the list as a component for the author's own page, and arguments rendered by their types.

**Proof.**
- `serve_approver_page` with a real `corvid serve`: a manager's page shows two requests with their arguments and forms that carry the token; approving one from its form runs it and denying the other removes it; a program still gets JSON. A form without the token is refused; the requester sees no buttons and is refused if they post anyway; a helper and a signed-out browser get no list; another manager can still decide.
- Unit tests of the page: the call's text, the time spans, escaping, the token in both forms, no buttons for one's own request or without a token, and the decision page.
- The earlier approval tests pass.

**Not tested here.** No test drives a real browser; the forms are posted as a browser posts them. The new tests were not run against the old code; they ask for a page that did not exist. The full workspace suite was not run locally.
