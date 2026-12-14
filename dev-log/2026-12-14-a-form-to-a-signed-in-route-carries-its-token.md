### A form to a signed-in route carries its token

**Why.** `form_for("POST /notes", "Save note")` on a route that `requires authenticated` compiled and drew a form that could never be submitted: the route checks the session's CSRF token, a plain form cannot send the header that carries it, and the form had no field for it. Every post was refused with `403 csrf validation failed`. The second AI tester (2026-12-13) said this is where a person would give up (market readiness item 124). The Approve chapter already said "a form made with `form_for` sends it for you", which was true only for a form to an action.

**What this change does.**
- A form `form_for` makes for a route carries the hidden `corvid_csrf` field and the mark `data-corvid-route-form`, for every method but `GET`. Both forms of the call (with values and blank) share one opening, `route_form_open`.
- The page script that fills the field for a form to an action fills it for a form to a route, and `corvid serve` adds the script to a page that has such a form.
- A route's policy check reads the token from the form when the header is absent, through `with_form_csrf`, the same helper an action's form uses. There is one double-submit check; only where the copy travels differs.
- A route's `form` record may not have a field named `corvid_csrf`, as an action's input may not.

**Decisions.**
- *The field, not a script that adds a header.* A form with the field still posts as a plain form, so the page comes back as a page. It is also the way a form to an action already works, so there is one way.
- *No field on a `GET` form.* Its fields go in the address, where a token would be kept in history, logs and the `Referer` of the next page. A `GET` route changes nothing and is not checked.
- *Every route form gets the field, whether or not its route requires sign-in.* The renderer would otherwise copy the policy rule. A route that requires nobody ignores the field.
- *It fails closed.* Without the page script the field stays empty and a signed-in route refuses the post.

**Using all three tiers.** The backend's policy on the route is what the form must satisfy; the form now does so with no code from the author. Nothing changes for an assistant: it calls declared actions with its own grant and never posts a form.

**Found while doing this.** The first fix missed the blank form (`form_for(target, label)`), which has its own renderer. The new test caught it, and the two renderers now share the opening.

**Tested.** `a_form_to_a_signed_in_route_carries_its_token` serves a program with sign-in and checks: the `POST` form has the field and the mark, the `GET` form has neither, the page gets the script, a post with the token is accepted, a post with an empty, missing or wrong token is refused with 403, a program sending the header still works, and a route that requires nobody ignores the field. It failed before the fix. A headless Chromium signed in on the dev page, filled the form and pressed the button: the route answered 200 with the saved text. The form, CSRF, board and action suites of `corvid-vm` and `corvid-cli` pass.

**Not tested.** Other browsers. A form written by hand in an author's own HTML is not covered: it must send the token itself, and the browser chapter says so.
