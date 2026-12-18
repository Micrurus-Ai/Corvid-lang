# A person sees where their request stands

**Date:** 2026-12-17. Readiness item 151 (#904), after #838 and #800.

## What was missing

#838 and #800 had done most of item 151. Checked in Chromium against `corvid serve --dev-sign-in`, with a page holding a `button_for` an action that needs a permission and a manager's approval:

- Signed out: "Sign in to continue", with **Sign in**. Already right.
- Signed in without the permission: "You cannot do this", naming the permission, with **Sign in as someone else**. Right, but the permission was shown in code marks: `` `tickets.use` ``.
- Waiting for approval: "Sent for approval" and **See where it stands**, which opened the approval's raw JSON.
- A page made of a fragment (no `</body>`) gets no page script, so its form carries no CSRF token, and a signed-in person who pressed the button read "send the value of the `corvid_csrf` cookie in the `X-CSRF-Token` header". The same page meets anyone whose page is older than their session.

## What was built

- **The approval reads as a page in a browser.** `browser_answers::approval_page` (corvid-runtime) says where the request stands from what its reader is given as JSON: waiting, approved (and what it returned), not approved, or expired, with Back, and **Open approvals** for a reviewer. `GET /__approvals/<id>` answers it when the request asks for a page; a program keeps the JSON. A route's answer that is a page is not put on it.
- **A form without its token says what to do.** "This was not sent. The page was out of date, so nothing was changed. Go back, reload the page, and try again." For an action's form and a route's alike. It is recognized by `PolicyRefusal::CSRF_FAILED` (now public), not by its words.
- **One copy of "insufficient authority".** `browser_answers` kept its own; it reads `PolicyRefusal::INSUFFICIENT_AUTHORITY` now.
- **A permission is named without code marks.**
- **An `approve`'s label reads as words.** `readable_label` turns a name written as a type is (`CloseAsRefunded`) into "Close as refunded". A field's or an action's name starts with a small letter and is unchanged, so no form label changes.
- The approvals chapter says what the person sees, and that a built server does not serve approvals yet.

Both servers answer an action's form and a route's failure from `browser_answers`, so the token page and the permission wording are the same on a built server (`native_routes.rs` holds the permission sentence on both). The approval page is served by `corvid serve` only: a built server does not serve approvals yet ("Sign-in, approvals and actions in a native server" in what works today); the page is in the runtime so it uses the same function when it does.

## Tested

On Ubuntu 24.04 (WSL2), Rust 1.100.1:

- In Chromium 160 against `corvid serve --dev-sign-in`, pressing the button as nobody, as a person without `tickets.use`, and as a helper; following **See where it stands** now opens "Waiting for approval. Close as refunded is waiting for someone to approve it." With the page's script off, a signed-in press answers "This was not sent ... reload the page, and try again." Before the change the link opened the JSON, and the press without a token named the cookie and the header.
- `the_requester_can_read_their_own_approval.rs::a_person_reads_where_their_request_stands_as_a_page` (new, a real server): the requester's page while waiting and after approval with what it returned, a reviewer's link to the approvals page, and the JSON a program still reads. 2 of 2.
- `corvid-runtime` `browser_answers` 17, including `a_form_without_its_token_tells_a_person_to_reload` and `an_approval_reads_as_where_the_request_stands`; `readable_label` 2.
- `native_routes.rs::a_browser_is_answered_alike_by_both_servers`: `corvid serve` and a built server give the same permission sentence, now without code marks.

## Not tested

- A built server's approval page: it has no approvals yet.
- The fragment page itself still gets no page script. That is a separate weakness (a `button_for` in an HTML fragment can never post for a signed-in person); filed on the frontend roadmap.
