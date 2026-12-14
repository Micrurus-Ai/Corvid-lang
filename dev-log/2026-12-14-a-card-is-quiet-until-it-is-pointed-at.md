### A card is quiet until it is pointed at

**Why.** On the board, every card showed four or five small grey buttons at all times. With six cards that is thirty buttons, and they were the busiest thing on the page. The owner asked for calmer cards while going through the demo film (2026-12-14).

**What this change does.** In Corvid's look, a card in `card_columns` shows its title; its controls open when the card is pointed at, reached by keyboard, or selected. On a screen that cannot point they are always open. Nothing in the page's markup changes, so every app using `card_columns` gets it.

**Decisions.** Recorded as an amendment to `docs/proposals/pages-look-good-by-default.md`: the controls are collapsed and stay in the keyboard's order; a selected card stays open; dragging alone and a per-card menu were considered and not chosen.

**A cost, filed.** An assistant working from a screenshot does not see a card's buttons until it points at the card. The published comparison of actions against screenshots was measured with the buttons always shown and must be run again before its numbers are quoted for this board.

**Tested.** The board's browser check passes unchanged: selecting and moving by click, keyboard order through a card's controls, dragging, a stale tab. The comparison harness with a script in the model's place passes unchanged. Seen in headless Chromium at rest and with a card pointed at.

**Not tested.** A touch screen (`hover: none`), where the controls should always be open: the rule is written and was not exercised. Firefox and Safari. The comparison with a real model.
