# The rest of the approver's page

Market readiness item 66a. The proposal is `docs/proposals/approver-page.md`, section "The rest of the page".

## Step 0: which parts were already done

Checked against `origin/main` at `c20a2f7ad`, in the code and its tests.

| Part | State before this slice |
|---|---|
| (a) The person who asked sees only a notice with the id | Done for an action's form: **Sent for approval** and **See where it stands**, a page in words (#779, #915; held by `browser_answers` tests and `the_requester_can_read_their_own_approval`). A browser's form posted to a *route* that waits still gets the `202` JSON: found by reading the code, filed as 252. |
| (b) A signed-out browser is refused | Done on `corvid serve`: `303` to sign in with `next=%2F__approvals` (#852, `serve_approver_page::the_page_refuses_who_the_endpoints_refuse`). A built server answers through the same `browser_answers::for_browser`, but no test held it. |
| (c) Arguments shown as JSON | Open. |
| (d) The approver is not told something waits | Open. |
| (e) The list is not a component | Open. |
| (f) "asked by dev:hana" | Done (#832, `serve_approver_page::the_page_names_who_asked_by_their_name`). |
| (g) "0 seconds ago" | Open. |

## What changed

- **(c)** A new file, `corvid-runtime/src/approval_call.rs`, holds `call_text` and `argument_text`: what an approval asks, written for a person. A plain value as the source writes it; a record as its fields, each by `readable_label`, in parentheses; a list in brackets; `null` as `none`; the secret marker `<redacted>` as `hidden`. `approval_decisions::call_text` is now a re-export of it, so the list, the page after a decision and every sentence naming the call (a step's "now asks for", "did not run as shown") use the one function, on both servers. A program's JSON still carries `arguments` unchanged.
- **(g)** `approval_pages::ago`: under a minute reads "just now"; otherwise "N units ago" as before.
- **(b)** `native_routes::approval_pages_as_shown` now asks for `/__approvals` from a browser with nobody signed in, and the comparison holds the status and `Location` from both servers; the test asserts the `303` to `/auth/google/login?next=%2F__approvals`.

## Decisions

- **Arguments in words**: a record inside the call, by field label, over a definition list (an `approve`'s arguments have no names in what is kept, so plain values would be listed by position) and over the record's type name (the kept value does not carry it). Fields are in name order: the kept record does not carry its declared order. Written in the proposal.
- **Telling the approver (d)**: first in the app, as a count of what waits for the viewer drawn by the component of (e); a message by email or chat later, as a declared `notify:` policy and with the owner's word on the service, never a default; no push to an open page. So (d) waits on (e). Written in the proposal.
- **The component (e)**: `ui.approvals_waiting()`, designed in the proposal. It is new `std:ui` surface and needs both servers' page rendering, the built server's being the native session's generated code, so it is not small: filed as 253, not built.

## Found on the way

- 252: a browser's form posted to a route behind `@approval` is shown the `202` receipt as JSON on both servers, since only failures and action answers become pages.
- The proposal still said a built server refuses `@approval` routes; corrected (#1037 drew the pages there).

## Tested

- `corvid-runtime` lib: 878 passed, 2 ignored (new: `approval_call` 3, `approval_pages` 2).
- `corvid-cli`'s approval test files: `a_built_server_answers_approvals_for_a_program_that_holds_none`, `a_route_and_an_approval_refuse_alike`, `an_approved_page_is_shown_as_a_page`, `approver_cmd`, `declared_approval_risk`, `serve_approval_arguments`, `serve_approval_as_shown`, `serve_approver_page`, `several_approvals_in_one_request`, `test_never_waits_for_approval`, `the_requester_can_read_their_own_approval`, `two_servers_run_an_approved_request_once`: 26 passed.
- `native_routes` approval tests: `a_built_server_queues_an_approval_and_holds_its_request_as_corvid_serve_does`, `a_built_server_decides_an_approval_as_corvid_serve_does`, `a_built_server_shows_the_approval_pages_as_corvid_serve_does` (with the new signed-out browser case, `303` from both servers with the same `Location`): 3 passed.

**Seen failing first.** With `argument_text` made to return the JSON text and `ago` made to skip "just now" (the old behaviour), and the new tests kept: `approval_call`'s three tests and `approval_pages`' `a_record_argument_is_listed_in_words_and_a_secret_is_hidden` and `a_request_asked_a_moment_ago_reads_just_now` failed (5 failed, 7 passed); restored, they pass. The new `nobody signed in` case of the native comparison was not run against an older build: it holds behaviour that was already there.

## Not tested

- No browser check was run: no control or page was added. The change is the text of the call heading and of the time, in markup that already passed the board's and the refused form's browser checks.
- The record and secret writing is held by unit tests of the one function both servers call. The native comparison's program passes plain values only, and it writes over the "asked by … ago" part of the page, so neither the record form nor "just now" is compared between the two servers there; they come from the same function.
- `corvid approvals inspect` and `queue` still print arguments as JSON: they are for an operator at a terminal and were left as they are.
- The full `corvid-cli` test suite was not run locally; CI runs it.
- `cargo build -p corvid-test-tools --release` failed locally in `corvid-types` (E0027, four errors) and was not investigated; the debug build of the same crate compiled, and the native tests above built their servers and passed without it. CI's release jobs will show whether it is real.
