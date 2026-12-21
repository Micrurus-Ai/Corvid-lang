# A route's form sent for approval gets a page

Market readiness item 252. A browser's form posted to a route behind `@approval` was answered with the `202` receipt as raw JSON on both servers, because each turned only a failure, or an action's answer, into a page.

## What changed

- `browser_answers`: the `202` branch of `action_form` is now `sent_for_approval`, which both an action's form and a route's form use. `route_form` gives that page for a route's answer when it is `202` and the body is an approval receipt: its `poll` is `approval_answers::poll_address` of its `approval_id`, so a route's own `202` that is not an approval is sent as it is. `for_browser` reads a new `Answered::route_form` (what the form is called) for it.
- `refused_form::route_form_name`: what a page calls a route's form. The words the source gave its button, when the post says which `form_for` it is (`posted_form`, the rule a refused form uses for its button), the record's name as words otherwise ("Refund request"), and "Your request" when neither is known.
- `corvid serve`: the answer of a route that reads a form is marked with the posted form (`PostedRouteForm`, renamed from `RefusedRouteForm`, which marked only a refusal), and `failures_as_pages` answers a browser's form whose route answered `202` through `route_form`. The headers the answer carried (its `Location` to the approval) stay, as on a built server; the copy loop that did this three times is one function, `keeping_headers`.
- Built server: `browser_pages` asks the runner about a `202` from a route that reads a form, and the runner (`browser_answer_exports`) names the form from the route table's form plan and forms through the same `route_form_name`.

## Decisions

- **The name**: the form's button words over the record's name, because "Ask for a refund is waiting for someone to approve it" says what the person did; the record name is the fallback a refused route form's heading already uses.
- **Recognising a receipt** by its shape through `poll_address`, not by the status alone: a program may answer `202` for its own reasons, and that answer is the program's.

## Tested

- Seen failing first: `native_routes::a_routes_form_sent_for_approval_is_shown_a_page_by_both_servers`, with the source change reversed and the test kept, failed at "a page, not JSON" (`corvid serve` answered the receipt as `application/json`). With the change it passes.
- That test: a form posted with its `corvid_form` number ("Ask for a refund") and without one ("Refund request"), by `corvid serve` and a built server, compared whole (status, content type, `Location`, body, with the approval's address written over); the page's link opens the approval's page ("Waiting for approval"); a script (`Accept: */*`) gets the receipt equal to `approval_answers::queued` from both.
- `corvid-runtime` lib: 891 passed, 2 ignored (new: `a_routes_form_sent_for_approval_is_shown_the_same_page`, `a_route_form_is_named_by_its_own_buttons_words`).
- `corvid` binary's `browser_form` unit tests: 3 passed.
- `corvid-cli` approval test files (`a_built_server_answers_approvals_for_a_program_that_holds_none`, `a_route_and_an_approval_refuse_alike`, `an_approved_page_is_shown_as_a_page`, `approver_cmd`, `declared_approval_risk`, `serve_approval_arguments`, `serve_approval_as_shown`, `serve_approver_page`, `several_approvals_in_one_request`, `test_never_waits_for_approval`, `the_requester_can_read_their_own_approval`, `two_servers_run_an_approved_request_once`): 26 passed.
- Refused-form and failure-page files (`a_refusal_says_one_sentence_on_both_servers`, `a_refused_entry_names_its_field_alike_on_both_servers`, `a_refused_form_keeps_its_button_on_both_servers`, `a_ruled_parameter_is_refused_alike_on_both_servers`, `serve_failure_pages`, `serve_refusals_in_words`): 16 passed.
- `native_routes` approval and browser tests: 5 passed (the three approval tests, `a_browser_is_answered_alike_by_both_servers`, and the new one).

## Not tested

- The rest of `native_routes` and the full workspace suite: left to CI.
- The page in a real browser with a screen reader: it is the same page an action's form already gets, built by the same function, which has been checked before; this change adds no markup.
- `cargo clippy` and the corpus gate were not run locally.
