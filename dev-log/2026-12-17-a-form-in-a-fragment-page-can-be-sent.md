# A form in a page that is a fragment can be sent

**Date:** 2026-12-17. #916, found while checking readiness item 151 (#904, #915).

## What was wrong

A route answering `-> html` with a fragment, with no `</body>`, such as:

```corvid
server desk:
    route GET "/" -> html:
        return "<main><h1>Ticket 1</h1>" + button_for(close_ticket, 1, "Close") + "</main>"
```

got no page script. `PageScripts::attach` (`serve_cmd/browser_asset.rs`) put it before `</body>` and did nothing when there was none. The script is what fills a form's `corvid_csrf` field, so the field stayed empty, and every signed-in person who pressed the button was refused. The program compiled and the page looked right; the button could never work.

## What was built

The script goes at the end of a page that has no `</body>`. A browser runs a module script there just as it does inside a body. A page with `</body>` is unchanged.

Only `corvid serve` attaches this script. A built server does not sign people in or serve actions yet ("Sign-in, approvals and actions in a native server" in what works today), so it has no such form to send.

## Tested

On Ubuntu 24.04 (WSL2), Rust 1.100.1:

- In Chromium 160 against `corvid serve --dev-sign-in`, a fragment page with a `button_for` an approval-gated action, pressed by a signed-in helper: "Sent for approval". From a server built from `main` the same press answered the token refusal.
- `a_form_to_a_signed_in_route_carries_its_token.rs::a_form_in_a_page_that_is_a_fragment_gets_the_script_that_sends_its_token` (new, a real server): the fragment ends with the script. Before the change the page was the fragment alone. That file 2 of 2; `serve_actions.rs` 22 of 22.

## Not tested

- A page whose `</body>` is written in capitals: `attach` looks for `</body>` as it did before, so such a page gets the script at its end, which works the same.
