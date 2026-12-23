# The starter board answers its actions alike on both servers

**What changed.** `the_starter_board_serves_from_both_servers` sent the board's browser forms to both servers: a morning's work. It now also sends the board's JSON actions, as an assistant or another program calls them, on the same two servers, so no second build is needed. The afternoon covers:
- the cards and the board, read;
- a card refused for its points;
- a card moved, then a move from a stale revision answered with the conflict;
- a move of a card that is not there;
- a card selected, and the board read again with the selection;
- a goal planned from the recorded answers, and one nobody recorded;
- the board asked what to do next;
- a viewer reading, and refused planning;
- nobody signed in.

Every status and body is compared, with times taken out. All 15 steps answer alike.

**Found.** The built board answered planning a goal `500` until the test told it where the recordings are. `corvid serve` follows the project's `answers = "recorded"`; a built program reads recordings only when `CORVID_RECORDED_ANSWERS_DIR` names them. `corvid build` says so in a note, and the built program refuses loudly with no model named. The test now starts the built board as that note says. The split itself is weak: one project gets two behaviours, and the costly one is the one the source did not choose. It is filed as readiness item 300.

**Also found.** The native half of showing an `@approval`'s declared risk was never built. #863 was closed with the interpreter's half, and its last comment is this session's plan for the native half. It is the next piece of work.

**A duplicate avoided.** A first draft added a new test file that made and built the board a second time. The existing test already holds the board on both servers, so the steps were added to it.

**Tested.** `the_starter_board_serves_from_both_servers` passes on macOS: the morning unchanged, and the afternoon's 15 steps alike on both servers.

**Not tested.** Windows; the nightly run covers it.
