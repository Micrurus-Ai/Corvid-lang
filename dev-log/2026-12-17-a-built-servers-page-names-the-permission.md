# A built server's page names the permission an action needs

The native part of the first slice of "a refused form comes back". A
person signed in without the permission an action names in `requires`,
posting its form from a browser, is shown a page. `corvid serve` names the
permission on it; a built server said only "a permission your account
does not have", because the run that writes the page was handed no
permissions.

**What changed.** The built server's route table already carries each
action's `requires` (the runner authorizes from it). The run that answers
a browser now looks up the action the request called and hands its
permissions to `corvid_runtime::browser_answers`, the one copy both
servers write the page from. Nothing was added to the table or the code
generator. An action that names no permission, and a request that called
no action, hand none.

**Tested.** `a_browser_is_answered_alike_by_both_servers` has a new case:
a viewer without `board.edit` posts the form of an action that needs it,
and both servers answer 403 with the same page, which says "Settle needs
the permission `board.edit`, which your account does not have." It failed
before the change on exactly that sentence. The whole file: 19 passed.
`cargo test -p corvid-runtime --lib browser_answer`: 12 passed.
`cargo check --workspace --all-targets` is clean.

**Not tested.** An action that names several permissions, on a built
server: the sentence for several is the shared code's and has its own
unit test, and the lookup hands over the whole list. Whether the person
may decide approvals stays false on both servers.
