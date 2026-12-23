# An assistant asks the person on a built server

Slice 4 of [built servers serve assistants](../docs/proposals/built-servers-serve-assistants.md). Closes readiness item 294. Files 296.

**What.** On a built server, an assistant's call that waits for the person (`assistants: confirm`, or a grant at `confirm`) is now held, and the person decides it. It works as under `corvid serve`, in four parts:

- **Holding.** The runner that answers `/mcp` makes the confirmation's id and asks the server to run the action's route, with the call marked to be held. The route checks the person and the input as for any call. In place of running the action, it keeps the request through `assistant_confirmations::hold`, which records the history entry, the waiting request, its 15-minute window and the trace. It answers `confirmation_required` with the two paths.
- **Deciding.** `POST /__confirmations/<id>/confirm` and `/decline` go to the runner with the person's session alone, as under `corvid serve`, and are decided by `assistant_confirmations::decide`. Only the same person in the same tenant may decide, and only once. A call that has expired, or whose grant is no longer live, is not run.
- **Running a confirmed call.** The server runs the action's route again as that person, its `requires` read fresh. The run continues the history entry made when the call was held, and is traced with the confirmation. If the route refuses the person or the inputs, the server hands that answer back to the runner. The runner records on the entry why the call did not run, and answers as `corvid serve` does: the person's refusal as it came, and the inputs as `409`.
- **A `confirm` grant on `/actions/<name>`.** It is answered `403 confirmation_required`, the body `corvid serve` gives, now in `assistant_answers::confirmation_required`. Before, the built server answered `501`.

**Decided.**

- **Who checks the input.** The held call's input is checked by the action's route, so a refused input is the tool error a page's call would get, from the same code.
- **The extra authorization record.** The route also checks the action's `requires` when the call is held, and records that check. `corvid serve` checks it only when listing, without a record, so a built server writes one more authorization record. Both refuse the same calls.
- **`did_not_run`.** `assistant_confirmations::did_not_run` now takes the history entry's id rather than a whole waiting request. The runner has only the id when a confirmed call is refused, and building a stand-in request to carry it was weak.

**Tested.** `an_assistant_reaches_the_same_tools_on_both_servers` now sends both servers 40 calls and compares every answer whole, then compares the person's whole history: who asked, the confirmation's status, how each call ended and why. Among the 40 calls:
- holding through a session and through a grant, and a held call with a refused input;
- `/actions/tag_card` under a `confirm` grant;
- another person deciding, nobody signed in, no CSRF token, an unknown confirmation;
- confirming, confirming twice, declining, declining twice;
- confirming after the grant was revoked: `404`, since revoking ends its calls;
- confirming after the person lost the role: `403`, and the entry says "the person may no longer call it".

Before this change the built server answered `501`, so the comparison fails on the old code. `native_routes` now holds the built server to `corvid serve`'s `403 confirmation_required` in place of its old `501`. Also run: `a_person_makes_and_revokes_a_grant_alike_on_both_servers`, the library tests of `corvid-runtime` and `corvid-driver`, and `cargo check --workspace --all-targets`.

**Not tested.**
- A confirmation that expires: the window is 15 minutes, so the pair test does not wait for it. `assistant_confirmations`' unit test covers it.
- A held call whose inputs no longer read once the program has changed.
- Traces, because the test program records none.
- Windows: CI's Windows job runs the test.

**Filed.** 296: `corvid serve` still keeps its own copies of the assistant answers and of holding and deciding. Moving `corvid serve` onto the shared code is in its session's area, and that session has been asked.
