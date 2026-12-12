### The playground, designed

**Why.** The owner asked for the playground to look premium (2026-12-11). The first page was a heading, a drop-down and a plain text box: it worked and looked like a form.

**What changed.** Appearance and the editor; what the page says and does is unchanged.
- A layout: a header, a searchable list of examples grouped by category, the example's title and description with its "Try this" edits as buttons, an editor, and what Corvid says beside it. One column on a narrow screen.
- An editor with line numbers and colouring for keywords, type names, strings, numbers and comments. A line with an error is marked in the editor and its number is red; pressing a problem's place puts the caret there. Tab types four spaces.
- Light and dark, following the visitor's setting.
- `web/playground/paint.mjs` does the colouring and the list search, apart from the document, so both are tested in Node.

**A second pass, the same day.** The first design used cards, shadows, a gradient mark and a dark editor in both themes. The owner asked for Apple, Notion and Stripe principles instead. The page was redone: type carries it (a large headline, 17-point text, measured line lengths), white space separates things, hairlines replace cards and shadows, one accent colour is used for links and the caret, and nothing is decorative. The editor is light in the light theme and uses Xcode's colours. What Corvid says sits above the program, so the answer to an edit is seen without scrolling.

**Decisions.**
- *Still no framework, no font download and no build step.* System fonts, one stylesheet in the page, three small scripts. The page stays static files a person can read.
- *Colouring is for the eye only.* It reads text and never decides what a program means; a part it cannot place is plain. A test holds that it never changes the text of any example.
- *The editor is a text box with the coloured text drawn behind it,* so a screen reader, the keyboard and the browser's own editing all keep working.

**Tested.** In Node: colouring returns every example's text unchanged, and colours a declaration, a string holding a `#`, a comment, numbers, constants and a block of text across lines as expected; the search finds by title, category or name in any case. The earlier checks (examples read "No errors", suggested edits refused, links) pass. In headless Edge by hand: the light and dark pages, and an edit made through a link, with the wrong line marked and the error listed. Pictures sent to the owner.

**Not tested.** Typing, the Tab key, the search box and pressing a problem's place were not exercised in a browser; no browser runs in CI for the page yet. A narrow screen, other browsers and a screen reader were not tried.
