# A page route refuses with its own status

Market readiness item 98, built as [the proposal](../docs/proposals/html-refusal-status.md) (#873) wrote its three delivery steps: the grammar, the status carried through the IR to both servers, and one test that runs the same program on both.

**What was wrong.** A route that answers `html` could only answer `200` with its page. The tester's refused form came back `200` with a notice, so a program reading the status saw success. Input checks and access rules refused before the handler ran; nothing let the handler refuse with a page of its own.

**What.**

- **Grammar.** `return status <INT> <page>`. `status` is contextual: read so only straight after `return` and before an integer literal (`crates/corvid-syntax/src/parser/stmt.rs`), so `return status`, `return status(booking)`, `return status + 1` and `return status.code` keep their meaning. `Stmt::Return` carries `status: Option<ReturnStatus>`; `ReturnStatus::REFUSALS` (400..=499) is the one range, read by the checker and by lowering. `docs/reference/grammar.md` and its drift test (a new route in the server snippet) changed together. The formatter is token based and needed no change; a test holds that it spaces the form like any return.
- **Checker** (`checker/refusal_return.rs`, new). E0740: a number outside 400 to 499, in the proposal's words ("Use a status from 400 to 499 to refuse this request, or return the page without a status"). E0741: outside a route that answers `html` ("only a route that returns HTML can send a refusal page"), for an agent, a `calc` and a `-> json` route alike. E0742: a page that is not a `String`. E0064 (parser): `return status 422` with no page; the line is still read as a return, so the block is not also reported empty.
- **IR.** `IrStmt::Return` carries `status: Option<u16>`. The ownership pass that rewrites a return into a temporary (`dup_drop::apply_hoist`) keeps it; every other place that builds a return builds a new one, with none.
- **One runtime helper** (`corvid_runtime::page_answer`, new): given the refusal and the page, the status and `Location`. `200`; `303` with `Location` for a page that moves the browser on to an address of this application; the refusal's status with no `Location`; and a refusal page that also moves the browser on, to any address, is not sent (`Err`, which both servers answer `500` "This page could not be shown: ..." as they answer a look they cannot use). `moved_on::moves_on_to` is the one reader of the mark, `destination` keeps its own-address rule on top of it. `corvid serve`'s own copy of `moved_on` was a re-export with this one caller and is removed.
- **Interpreter.** The run's interpreter records the refusal when the return carrying it runs (`Interpreter::page_status`), after the page is evaluated once, and `run_agent_answering_page` / `corvid_driver::run_ir_answering_page` return it beside the value. `corvid serve`'s route and held-request paths read it from the run that returned it; nothing process-wide holds it.
- **Native.** A page handler's compiled function returns two values, its page and the refusal (0 for none): `RuntimeFuncs::page_handlers`, set from the program's `html` routes before agents are declared; each return in such a body gives both (`emit_page_return`). The route runner passes the second to `corvid_route_answered`, which now takes `page_status` and answers through `page_answer`, with the answer envelope's typed HTML body and status (`SignInBody::Html`, already relayed by the built server for a `303`). A refusal returned from a function the compiler lifted out of the body would lose its status, so codegen refuses it by name; no program in the tests reaches it.
- **Approval.** `Ran::Answered` carries `page_status`, from both servers' held runs (`HeldOutcome::page_status` for a built server). The shared `approval_decisions::approve` adds `result_status` to the decision's answer, and `keep_result` keeps it for the person who asked. The reviewer's page says "It refused the request with status 422 and this page:".

**Decided.**

- **`-> json Result<T, E>` and `Err` is not changed here; filed as item 250.** The proposal keeps JSON answers out of scope ("No new support for ... JSON responses"), and the change would alter a status a correct program sees today, which needs its own release-notes heading and a stability line, and its own both-servers test. The action's rule (`action_status::of_returned_error`) is the one it should reuse.
- **The status travels as a second return value natively, and as the run's own field in the interpreter.** The alternatives were a slot in the runtime (process-wide; the proposal forbids it, and a built server's held run and route run would share it) or a new `Value` shape (every consumer of a page's `String` would change).
- **A redirect to another site with a refusal is refused too.** `moved_on::destination` ignores such a page (it is no redirect of ours), but a browser would still leave the refusal behind, which the proposal's "a refusal must never turn into a redirect" forbids.
- **Stability.** [What may change](../docs/stability.md): `return status 422 <page>` was a parse error before, so no correct program changes meaning; the approval answer gains a field, which "fields may be added" allows. No release-notes heading is needed.

**Three tiers.** The backend decides the status once; the interface gets the page and a status a browser and a program read alike; an assistant that calls a route through the same request reads the refusal from the status, and a refusal reached after an approval is in the approval's typed answer.

**Found and filed.** 250 (above). 251: a `ui.redirect_page` call written straight after the number could be a compile error; today both servers refuse it when sent.

**Tested.** On Linux (WSL), 2026-12-20/21, `cargo test`, every result passing:

- Libraries: corvid-syntax all targets (285 in the library, grammar drift, and the new `a_page_refuses_with_its_status`, 3), corvid-types 646, corvid-ir 50, corvid-vm 334, corvid-runtime 871 (2 ignored, as before), corvid-codegen-cl 72 and `pair_elim` 2, corvid-driver 294 (the error reference regenerated with `CORVID_UPDATE_SNAPSHOTS=1`), `book_snippets_compile` 7.
- Both servers: the new `an_html_route_refuses_with_its_status_on_both_servers` 1 (four and five seats by a program and a browser, twelve requests at once and six in turn on each server, the look, a redirect, a refusal that moves on, an unreadable form, and approved refusals on each server); `native_routes` 29; `serve_smoke` 35; `a_refused_form_keeps_its_button_on_both_servers` 1; `a_refused_entry_names_its_field_alike_on_both_servers` 1; `a_built_server_sends_every_page_script` 3; `two_servers_run_an_approved_request_once` 3.
- `corvid serve`: `browser_views` 5, `the_books_saved_form_is_not_sent_twice` 1, `an_approved_page_is_shown_as_a_page` 1, `serve_approver_page` 3, `pages_look_good_by_default` 2, `serve_held_requests` 4, `the_requester_reads_what_their_request_returned` 1, `messages_name_no_internal_tasks` 5, `fmt` 5.
- `cargo check --workspace --tests`, and `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes.

**Seen failing first.**

- The both-servers test, with the interpreter's and native code's carrying of the status turned off (two lines), failed on the old answer: "5 seats: status 200 ... left: 200, right: 422".
- The parser tests, with the parser's reading of `status` turned off: 2 of 3 failed (the third, that `status` keeps its meaning, passes either way, as it should).
- The checker tests, with `check_refusal_return` turned off and the parser on: 3 of 4 failed (the fourth holds that 400 to 499 are accepted).

**Not tested.** A browser was not driven: the page and the reviewer's page are held as text. macOS and Windows were not run here; CI runs them. The native refusal of a status returned from a lifted function is not reached by any test.
