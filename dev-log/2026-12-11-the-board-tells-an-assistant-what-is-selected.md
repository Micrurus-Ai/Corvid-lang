### The board tells an assistant what is on the screen (launch spotlight 5)

**Why.** The launch says an assistant is given the screen as typed state, not screenshots (market readiness items 107 and 53). The board's assistant could read every card and move one, but was not told which card the person meant by "this one": the board had no selection at all.

**What changed.** No new syntax.
- The starter has a `Selection` table, keyed by person; a **Select** button on each card (`button_for(select_card, card.id, "Select")`); and the selected card says so.
- A read action, `read_board(by: Caller) -> BoardScreen`, returns the cards and `selected: Option<Card>`, offered with `assistants: allow`. The page is built from it.
- `select_card` has no `assistants:` line: an assistant reads the selection and cannot change it.
- The starter ships a second migration for the new table.
- The README gains the claim, with three rows in the front-page claims file naming the test.

**Decisions.** In the [proposal](../docs/proposals/the-board-tells-an-assistant-what-is-selected.md).
- *The earlier decision stands:* a typed read action is the declaration of what an assistant may read. The record names the fields; nothing else is sent.
- *The selection is kept by the server, per person,* so the verified caller picks it and the existing checks carry it. A remote assistant cannot see a page, so page-only state would have to be reported to the server in any case.
- *Not built, and said so:* state that exists only in one tab (a half-typed form), and a compiler-held link between a screen and its record. Both stay on the list under item 53.
- *The invention catalog's shared-actions entry covers this;* a paragraph there says so.

**Three tiers.** Backend: one read action is the page's data and the assistant's view. Frontend: the Select button and the "Selected" mark come from the same record. Assistant: typed state, and "this card" can be acted on through `move_card`, which still waits for the person.

**Tested.** A new test makes the project with `corvid new board`: an assistant's read returns typed cards and no selection; after the person selects a card, and then another, each read names it; a second person's read has no selection; the selection table and its person ids never appear in what the assistant receives; the assistant is offered `read_board` and not `select_card`; nobody signed in gets 401; the page marks exactly one card selected. The other three board tests pass against the new starter, and the launch check's claims gate accepts the README sentence.

**Not tested.** An assistant holding a delegation grant (a bearer token) rather than the person's session: the test calls `/mcp` in the session. The Playwright board script, whose expectations were updated. The new test against the old starter.
