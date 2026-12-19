# A built server shows the approval pages

Issue #662. From the backend roadmap item "A built server shows no approval pages".

A built server has answered `/__approvals` as JSON as `corvid serve` does since 2026-12-18. A person's browser asking for the reviewer's page, or deciding from it with a form, got `501 page_answers_not_built`, because the pages were drawn in `corvid serve`. Now the built server shows the same pages, and a reviewer decides from them.

## How it works

- **The pages moved into the runtime** (two pure moves, each in its own commit). `corvid_runtime::approval_pages` draws the list (`list_page`) and the page after a decision (`decision_page`), and builds the list's rows (`waiting_rows`: who asked, by the name they signed in with, and whether the reader asked). Serve keeps thin wrappers that turn the text into its responses. One approval's page was already shared (`browser_answers::approval_page`).
- **The runner draws them.** For a browser, it answers the list, one approval (with the buttons only for a reviewer) and the page after deciding, with the decision's own status. A refusal of the reviewer, such as a missing token, is shown as a page too, as serve shows it.
- **The form's token.** A plain form cannot set the CSRF header, so the page's forms carry the token in the reserved field. The built server now sends a form's text to the runner, which reads the token from it (`form_csrf_token`, the reading an action's form already used).

## Found and fixed

- **A cost limit lost how it was written.** The route table wrote `max_cost_usd: $0.0` as the JSON number `0.0`, which the runner read back as `0`. The built server queued and showed `$0` where serve shows `$0.0`. The JSON answers had hidden it, since both forms are the number zero; the page showed it. The table now carries the limit as text, in its own commit. The shared cause, `corvid_decimal::json_number` writing an amount as a number whenever the value survives, is filed on the backend roadmap, because changing it changes JSON other readers take.

## Tested

- `native_routes::a_built_server_shows_the_approval_pages_as_corvid_serve_does`, on both servers, page by page and whole: the list, one approval as the reviewer and as the requester read it, a form without its token (403), a denial from the page, the same denial again (409), an approval from the page that runs the held request, and the empty list. Only the approvals' ids and the times, which differ between runs, are written over. It failed on the cost limit until the fix.
- The other two approval tests in `native_routes` still pass; the `approval_pages` unit tests (6, moved with the pages, including `lang="en"` on both pages) and serve's wrapper test pass.
- `cargo check --workspace --all-targets`; `corvid-runtime` approval unit tests (66).

## Not tested

- The pages in a browser for keyboard, screen reader and contrast. They are byte for byte the pages `corvid serve` shows, which were checked when they were written. This change draws them in a second place and does not change them.
- A program that signs no one in asking for the page: refused as before (401), not driven by this test.
