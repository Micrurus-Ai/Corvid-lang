# The contract lists what a page answers

The OpenAPI document of a program with pages said `200` for every page route, while the servers answer `return status 422 <page>` and the `303` of `ui.redirect_page` (the open half of readiness 1153, found by two testers).

**Decided.** One list, `page_statuses` in the contract, made in `corvid-abi/src/page_answers.rs`; the document reads it from there. The refusals are exact, because only the route's own body may write one. The redirect is looked for in that body and in the functions and methods of the same file it calls. A status the document already had, such as the `400` of a form that cannot be read, keeps its body and gains the page.

Whether a call is `std:ui`'s `redirect_page` is asked in one place now, `ImportedCallTarget::is_redirect_page`, which the refusal check uses too.

**Still to come** (readiness 1225): a redirect made in a function of another file.

**Tested.** On Linux: each kind of page route in the contract and in the document, a function of the program's own called `redirect_page`, which is not one, a redirect through a function of the same file, and a route with neither, whose contract has no new key; the contract's and the checker's own tests; the document on both servers. **Not tested:** the full suite, which CI runs.
