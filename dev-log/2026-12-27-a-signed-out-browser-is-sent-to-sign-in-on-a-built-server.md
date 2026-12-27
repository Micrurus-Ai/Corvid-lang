# A signed-out browser is sent to sign in on a built server (readiness 659)

**What changed.** Both servers started with `--dev-sign-in` now answer a browser alike when nobody is signed in, or the person signed in lacks the permission. A page goes to `/auth/dev?next=…` (`303`). A refused form, `/__approvals`, and a "Forbidden" page each offer the development sign-in page ("Sign in", "Sign in as someone else"). Before, a built server answered `401` with a page that said "Unauthorized" and offered only "Back", and the tester with a browser had to type `/auth/dev` by hand.

**Why.** Both servers already answer a browser through one module, `corvid_runtime::browser_answers`, given the list of ways to sign in. Under `--dev-sign-in` that list must include the development page, and the rule that added it lived in `corvid serve`'s own code. The built server's runner built the list without it, so with no provider credentials it had no way to offer at all. The rule is now `AuthContext::sign_in_ways` in the runtime, and both servers call it. `corvid serve`'s copy is gone, so the two lists cannot drift again.

**Found by** the AI testers on the nightly of 2026-12-27 (testers 4 and 5).

**Tested.**
- New `a_browser_is_sent_to_sign_in_alike_on_both_servers` sends the same requests from a browser to both servers: a page signed out, a form signed out, `/__approvals` signed out, and a page that a signed-in person may not see. It compares status, `location` and the links on each page, and checks what `corvid serve` answers. It failed before the change: the built server answered `401`.
- Still pass: the other 7 tests in `a_built_server_signs_in_for_development`, runtime lib 1151, `corvid` binary unit tests 459, `serve_dev_sign_in` 9, `signed_out_browser_goes_to_sign_in` 4, `dev_sign_in_tenants_and_a_second_person` 3, `a_form_to_a_signed_in_route_carries_its_token` 2, `pages_look_good_by_default` 2, `an_approval_holds_an_upload_by_its_checksum` 6.

**Not tested.** A real browser: the test reads status, `location` and links, as the testers' curl did. With real provider credentials both servers already offered the providers' links. No answer under `corvid serve` changes: its list is built by the same rule, moved.
