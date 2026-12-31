# A refused form keeps its address

## What it is

A route can read a query and a form: `route POST "/books" query Place form Book`. When the form was refused, both servers drew it again posting to `/books`, without the query it was sent with. A person who corrected it was then refused for a query they never saw. Where the query was optional it was worse: the request was answered as though it had never been there. The automated review of #1001 found it.

It also found that a built server drew the form again when the query was what was refused. The page then named a field the form does not have, and correcting the form could not help. `corvid serve` answered with the page that says what was wrong.

`form_for` draws no form for a route that reads both, so this concerns forms written by hand.

## Decisions

- **The form is drawn at the whole address it was posted to.** The query comes from the request and is written as text, as the path is.
- **A refused query is never answered with a form.** The rule is in the one function both servers draw the page with.

## Tested

- `a_refused_form_keeps_its_address_on_both_servers`: a refused form's page posts to the address it was sent to, with spaces, quotes and `&` in the query; corrected and sent there it is answered as the request it was; a refused query draws no form. Under `corvid serve` and a built server. On the code before, it fails under `corvid serve`, where it stops, so the built server's old answer was read in the code and not run.
- A form's number still finds its button when the address has a query.
- The runtime's 42 tests of forms, and three more test files about refused forms and failure pages.

## Not tested

A browser. The test reads the address on the page and posts to it.
