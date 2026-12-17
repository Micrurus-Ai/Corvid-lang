# Every app has an icon

2026-12-17. [Proposal](../docs/proposals/every-app-has-an-icon.md); market readiness item 165, the first of its small things. The owner chose the design: every app shows the Corvid mark until its author sets their own.

## What was done

- `corvid_runtime::page_icon` holds the Corvid mark (the drawing corvid-lang.org uses), its address `/target/wasm/corvid-icon.svg`, and the rule that links it from a page that names no icon of its own.
- `page_look::with_look` and `with_the_look_it_declares`, which every page either server finishes passes through, now link the icon, whatever the page's styling.
- `corvid serve` sends the mark beside Corvid's stylesheet, and at `/favicon.ico`.
- A built server embeds the mark as it embeds the stylesheet, and sends it at the same two addresses.
- A page with its own `rel="icon"` link keeps it. A program that declares `GET /favicon.ico` answers it itself, on both servers.

## Decisions

- **A default is right here.** An icon has no security, privacy, tenancy, cost or access consequence, so the rule against hidden defaults does not apply.
- **The page's own link is how an author chooses**, today. An `icon` line in the `server` block would be cleaner for a whole app, but it is new grammar shared with the interface side, so it waits for its own proposal and for authors to ask.

## Tested

- `native_routes::every_app_has_an_icon_from_both_servers` (new): two programs, each served by `corvid serve` and by a built server. It checks pages with no icon, with their own styling and with their own icon, the two addresses, and a program that answers `/favicon.ico` itself. Each answer is compared between the servers.
- `page_icon`'s unit tests; all 791 of `corvid-runtime`'s unit tests passed.
- The look tests on both servers (`a_built_server_gives_a_page_the_look_corvid_serve_gives_it`, `a_browser_is_answered_alike_by_both_servers`) passed.
- `pages_look_good_by_default` held the plain page's head exactly and was updated for the one new link. With `serve_smoke`, `serve_actions`, `browser_views`, `keep_the_look_change_a_colour`, `a_form_to_a_signed_in_route_carries_its_token` and `corvid-cli`'s unit tests: 513 passed.
- Not tested: the icon in a real browser tab. The tests read the HTML and the answers. The demo video still shows the blank icon until it is recorded again.
