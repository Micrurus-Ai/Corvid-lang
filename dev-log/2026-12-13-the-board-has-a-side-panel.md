### The board keeps its forms and its activity in a panel at the side

**Why.** The owner looked at the forms and the activity list under the cards and said they would be better as a panel on the left. They are right: the cards are the board, and what a person does to the board belongs beside it, not under it where it has to be scrolled to.

**What changed.**
- *`ui.side_panel(label, panel, content)`* in `std:ui`: a narrow panel beside the page's main content. It stays in view while the content scrolls, and on a narrow screen it comes first and the content follows. A page that has one is given more width.
- *The board* puts "Add to the board" and "Activity" in the panel and the columns of cards beside it. Its source still has no CSS or HTML.
- *The board's browser check* now expects the keyboard to reach the panel's first field before the cards, which is the order on the page.

**Decisions.**
- *A component, not a layout written in the board.* Any application with a list and the things done to it wants this. The board is the first user.
- *The panel comes first for the keyboard because it comes first on the page.* Drawing it on the left while leaving it after the cards for the keyboard would make focus jump against what a person sees.
- *Three tiers.* The interface's layout; nothing to offer an assistant, which is given the board as data.

**Tested.** The look's test holds that the board has a side panel, that the forms and the activity are inside it, and that the cards come after it. The board's and the page's tests, the docs test, the board's browser script (keyboard, drag, confirmation, restart) and the scripted measure pass. The function reference is regenerated. Looked at in pictures, light and dark.

**Not tested.** A narrow screen, where the panel moves above the cards, was not looked at in a picture. The measured comparison was run before this layout; the screenshot arm would now see the panel as well as the cards.
