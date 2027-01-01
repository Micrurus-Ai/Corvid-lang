# The contract lists what a page answers

## Fixed

- **A route that answers a page lists its refusals and its redirect** in the OpenAPI document and in the contract (`page_statuses`): each `return status 422 <page>` in its body, and the `303` of `ui.redirect_page` with its `Location`. The document said `200` and nothing else.

A redirect made in a function or a method of another file is not listed yet. What the servers answer has not changed. A route with neither has the contract it had.
