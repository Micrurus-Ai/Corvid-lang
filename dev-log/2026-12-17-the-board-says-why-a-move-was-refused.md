### The board says why a move was refused, again

**What happened.** The change that answers an action's returned error with `409` or `422` (#750) broke three things I did not list in its "what it alters" section, because I searched the tests and not the page scripts or the launch check:
- The board's page said "Move refused." for a card changed since it was read, where it had said "Move refused: Changed.": its script read the action's answer only when the status was 200.
- The activity panel said "Confirm failed." when a confirmed request returned an error, where it had said "Move confirmed, but it failed: <reason>".
- The launch check `scripts/verify_project_board.py` expected `200` for a move to a missing card, and failed on main from #784 on. It is not a required check, so pull requests kept merging past it. Found by the session that owns native code.

**What changed.** Both page scripts read a `409` or `422` answer as they read a success, so the action's error says why. The launch check expects `409`, and now also checks that the board's page says "Move refused: Changed", which is the test that fails before the page fix.

**Tested.** The launch check runs in CI in a real browser; it was not run on this machine. The Rust tests do not exercise the page scripts.

**Not tested.** The activity panel's sentence after a confirmed request fails: nothing holds it in a browser. Filed beside this entry's tick.

**Lesson, for me.** A change to what a request answers must search the page scripts (`crates/corvid-cli/src/serve_cmd/*.js`) and `scripts/` for the old status, not only the tests.
