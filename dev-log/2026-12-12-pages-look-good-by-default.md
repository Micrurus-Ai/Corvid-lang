### Pages look good by default, and the board has no CSS in it

**Why.** The owner looked at a draft recording of the board and asked for it to look better, and for that to be done in Corvid. A page built with `std:ui` was unstyled HTML, so the board carried a `<style>` block and raw HTML strings to look like anything at all, and every other Corvid application started from the same bare page. The board is the launch's demo and what `corvid new board` hands a new user.

**What changed.**
- *A page served by Corvid has a look unless it brings its own.* `corvid serve` adds one stylesheet (`page-look.css`, served beside its scripts) to every HTML page that has no styling. A page with a `style` element, or one that links a stylesheet, is left exactly as it is.
- *The look* styles plain elements only: page width and type, headings, a section as a part of the page and a section inside it as a card, lists, tables, forms, buttons, status messages, focus rings; light and dark; reduced motion. No class names. It was made twice. The owner saw the first version (filled columns, bordered buttons, an accent-coloured button on every form) and said it was still too noisy. The second is built on restraint: space and type separate things before a line does, and a line before a box; buttons are quiet text until they are needed; the one solid thing on a page is the button a form is for, in ink; a card's line of detail that repeats its column is kept for a screen reader and not drawn.
- *The pages Corvid makes use it too*: the local sign-in page, "you need to sign in", an action's error page, the approvals pages. Their own inline styles are gone.
- *`ui.badge(label)`* in `std:ui`: a small label on the card it is in. The board marks the selected card with it.
- *`ui.card_columns(columns)`* in `std:ui`: columns of cards a person can move between. It holds what were three raw HTML strings in the board (the container the script knows, the status line, the script).
- *The board's source* has no CSS and no HTML. It lost 12 lines, gained a heading, and lays its three forms out with `ui.grid`.

**Decisions.** (The proposal, `docs/proposals/pages-look-good-by-default.md`, has the alternatives.)
- *The look is the default, not a second kind of page.* The shortest thing to write is the one that looks right.
- *One served file, added by the server.* What `ui.page` returns is unchanged, so no test that compares a page's HTML changed, and the stylesheet exists once for Corvid's pages and the application's.
- *An author's CSS means the author has the look.* Mixing Corvid's stylesheet under an application's would change how existing styled applications look.
- *Three tiers.* The server knows which pages bring their own styling, so the interface gets a look for free. An assistant is given typed state, not the page; nothing changes for it.

**Narrowed, and said so.** The look reaches a page that `corvid serve` serves. A page written to a file and opened from disk has none. The book says so; exporting a page with its look is filed.

**Tested.** See the pull request: a new test holds that a plain page gets exactly one link and is otherwise byte for byte what it was, that a page with the author's CSS, an empty `style`, or a `style` in its body is left alone, that the stylesheet is served as CSS, that the starter board's source has no CSS or HTML, and that the board and the sign-in page are served with the look.

**Not tested.** How the look renders is judged by eye from pictures of the board and the sign-in page, light and dark, in headless Chromium. Other browsers and a phone are not looked at. Applications other than the board have not been looked at with the look on.
