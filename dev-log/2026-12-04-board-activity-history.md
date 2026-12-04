### The board shows what was done in your name (agent activity AA-3)

The server has kept one record per action call since AA-1: who asked, the person's confirmation, a reviewer's approval and the result, kept apart, with undo for a reversible change (AA-2). No page showed it. The owner asked this session to build the frontend half for the launch, since no frontend session was running.

**Now:** `ui.activity_history("Activity")` in `std:ui` places the person's history on a page, and the project board, which `corvid new board` writes, shows it under the columns. Each entry says who asked (you, or the assistant's grant label) and what, with the inputs as a person reads them (`card 1, to In progress, position 2`; the row revision is the server's concurrency check, not something anyone asked for, so it is left out). It then lists the person's decision, the review and the result side by side, so "you confirmed it, and it failed: Changed" never reads as approved. A waiting request offers Confirm and Decline, and a reversible change offers Undo. Each goes through the server's existing route, which checks the person's authority again, and each answer is put in words: declined, confirmed and done, confirmed but failed, waiting for a reviewer, expired, the assistant's access revoked, permission denied, and an undo that kept a newer edit.

**Design choices:**
- **A library function, not board code.** Any app with actions can show the history in one line. The script is generic: it reads `GET /__activity` and knows nothing about cards. The board and the panel tell each other about changes through two document events, `corvid:action-completed` and `corvid:activity-changed`, and both still poll.
- **Text, not markup.** The panel builds DOM nodes with `textContent`, so an action's inputs, an assistant's label or an error can never inject markup.

**Found and fixed on the way:**
- **The page could not decide a waiting request.** A pending confirmation in the history did not carry the waiting request's ID; only the assistant was told it. The pending confirmation now carries `id` and `expires_ms`, both gone once the person decides.
- **A spent request still read as waiting.** When the person confirmed but the server refused the call (the permission was gone, the action no longer offered, or the stored inputs no longer read), the request was used up, yet the history still said "pending", so a page would offer Confirm for a request that no longer existed. The person's decision is now recorded before the refusal. Test: `a_confirmation_refused_for_lost_permission_is_spent_in_the_history`.

- **The history wrote inputs in the interpreter's own JSON.** A choice such as `InProgress` was a bare string, so a page could not tell it from text. Found by the first Edge run. Each input is now encoded by its declared type, in the public JSON form the action's callers send and read: `{"tag": "variant", ...}`. Test: `serve_activity_undo` checks the recorded choice.

**Proof:**
- `cargo test -p corvid-cli --test serve_activity`.
- The board's hosted Edge check, `scripts/verify_project_board.py`, on both the board and its renamed action:
  - the history after the board's own moves;
  - decline, then confirm with the board following;
  - an undo refused by a newer edit, which is kept;
  - an undo that restores the card;
  - the history after a reload, matched against `GET /__activity`;
  - a viewer with no history;
  - a confirmation after the permission is gone.
- The task-board interface itself had already passed every acceptance check in hosted Edge (#58), so its roadmap box is ticked.

**Filed:** the board has no approval-gated action, so the panel's review half (pending, approved and denied, and a confirmation that then waits for a reviewer) is checked by backend tests only. A browser check with an approval-gated action is on the roadmap.
