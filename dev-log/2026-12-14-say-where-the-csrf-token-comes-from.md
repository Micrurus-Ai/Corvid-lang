### Say where the CSRF token comes from

**Why.** A signed-in request without its token was answered `403 {"error":"csrf validation failed"}` and nothing more. The second AI tester (2026-12-13) listed it among three messages that do not say what to do (market readiness item 129): nothing in the answer says there is a cookie, or a header.

**What this change does.**
- The refusal keeps its `error` and gains a `detail`: send the value of the `corvid_csrf` cookie in the `X-CSRF-Token` header, or in a form's `corvid_csrf` field, which `form_for` and `button_for` fill in. A browser that asked for a page sees the same sentence on the refusal page.
- `PolicyRefusal::public_json` is the one body for a policy refusal. `corvid serve` and a built server's route runner each wrote their own `{"error": ...}`; both now call it, so they cannot differ.
- The approvals endpoint's own token check says the same sentence, from the same constant.

**Decisions.**
- *`error` is unchanged.* A client that matches on it keeps working; the help is in a field beside it.
- *The detail gives nothing away.* It says what the documentation says. It does not say which part of the check failed, or anything about the session.

**Tested.** `a_form_to_a_signed_in_route_carries_its_token` now also holds: a program without the token gets `403` with the unchanged `error` and a `detail` naming the cookie, the header and `form_for`; a browser's refusal page says it too. The action, sign-in and failure-page suites and the runtime's policy test pass.

**Not tested.** The built server's route runner, which now prints the shared body: its suite takes ten minutes and runs in CI. The approvals endpoint's refusal was not called by a test.

**Still open in item 129.** The approvals page showing an approved page's HTML as escaped markup, and `corvid migrate up` printing internal state after its one useful line.
