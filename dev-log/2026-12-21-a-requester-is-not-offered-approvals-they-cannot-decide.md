# A requester is not offered approvals they cannot decide

Readiness item 151's one open part, as the refused-form proposal left it: the page a person sees after a form sends their request for approval was to offer "Open approvals" to someone who may decide, and neither server said who may (both passed `may_decide: false`).

Reading the reviewer check to wire it showed the part should not be built. That page is shown only to the person who made the request, and `approval_reviewer::reviewer_of` refuses a requester's decision on their own approval (separation of duties), with no way to turn that off. The link could only lead to a list where this request cannot be decided. So the option is removed, not wired: `may_decide` leaves `ActionFacts` and `Answered`, and the two places that passed `false` (`corvid serve`'s action path and the built server's browser answer in `ffi_bridge`) no longer pass it. The page an approval's own address shows, `approval_page`, is unchanged: a reviewer reading it is still offered the approvals page.

The proposal records the revision under "Who may decide an approval". Item 151 says what is built and what is open: a check of the refused form in a browser, with a keyboard and the accessibility tree.

**No change in behaviour.** Both servers already answered without the link. The test of the page after sending holds that it offers no way to the approvals page; the case that set `may_decide: true` is gone with the field.

## Tested

- `corvid-runtime`'s `browser_answers` tests (17), `cargo check -p corvid-cli --tests`, `corvid-cli`'s `the_requester_can_read_their_own_approval` (2).

## Not tested

- The built server's side was compiled (`corvid-runtime` builds the `ffi_bridge`), not run: `native_routes` was not run locally. CI runs it.
- No test failed before this change: there is no behaviour to fix, only an option that could not be right.
