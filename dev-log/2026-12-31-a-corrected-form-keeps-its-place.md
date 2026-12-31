# A corrected form keeps its place

Found in the reviews of #1484 and #1150.

## What was wrong

- The script that says "done" was sent only with a page that has a form. A page whose last form was just sent has none.
- The tab keeps which form was sent by its position among the page's forms for that action. A refused form is drawn again alone, so its position became the first.
- A browser gives an unfinished number (`40e`, `-`) the same empty value as an empty control. The live page read both as "nothing" and wrote it into the field.

## Decisions

- **The script goes with every page a person opens in a program with an action.** The server cannot tell that a page is one a form came back to: the mark is in the address's fragment, which a browser does not send. The cost is one small script, kept by the browser, on pages that have no form. A part of a page that a script fetched is left as it was, and so is a program with no action.
- **A position is carried over only from a refusal.** The page a refused form is drawn on is told by its marked fields, and only a page with one form for that action takes the earlier position. When the page it returns to has no such form, focus goes to the notice, as before.
- **An unfinished number is a refused value,** told in the rule's words, and what was typed stays in the control.

## Tested

Nothing on this branch has been built or run on a server. The focus and the half-typed number were tried in Chrome on a page made for it. See `docs/proposals/a-page-with-no-form-left-says-done.md`.

## Not tested

Firefox and Safari, and a real screen reader.
