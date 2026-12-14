# Long text gets a box that grows

**Status:** decided 2026-12-14 and built in the same change, after the owner's note on the demo film: "the composer should expand so the viewer can read the entire prompt".

## The problem

A form made by `form_for` draws every `String` field as a one-line box. A sentence longer than the box scrolls sideways inside it, and the person cannot see what they wrote. On the starter board the composer takes up to 200 characters in a box about thirty wide.

## The design

A text field that allows more than a line of text is drawn as a box that grows with what is written in it. The field's own rule says which, so the author writes nothing new:

```corvid-fragment
type Ask:
    message: String where len_between(1, 200)    # grows

type NewCard:
    title: String where len_between(1, 80)       # one line
```

- **The rule:** a `len_between` whose greatest length is over 100 characters. A field with no rule, or a shorter one, stays a one-line box.
- **The box** is one line tall when empty and as tall as its text after that, up to 40% of the window, where it scrolls. Where a browser cannot size a box to its text it is three lines and can be dragged taller.
- **Enter sends,** as in a one-line box; Shift+Enter starts a new line. This needs the page's script, which a page with a form to an action or a signed-in route already has.
- **One such box and its button are a composer:** the button sits inside the box at its end, a small square with an arrow. Its own words stay its name for a screen reader. It is faint until there is something to send. (The owner, 2026-12-14: the first form, a button joined to the side of the box, was not good.)

What is posted does not change: the field's name and its text. The server checks it against the same rule either way.

## Alternatives considered

- **A new word in the source** (`text: String long`, or a `ui.text_area` the author must reach for). The length rule already says how much text the field holds. Asking the author to say it twice is the kind of repetition the language removes.
- **Make every text box grow.** A name or a title is one line by nature, and Enter there should never be read as "new line". The length rule is the author's own statement of which is which.
- **Widen the one-line box.** It only moves the point where the text is cut off.
- **A threshold of 80,** a classic line. The starter's card title is 80 and is a one-line thing; 100 leaves titles and names alone.

## Using all three tiers

One declaration, `where len_between(1, 200)`, already bounded the text on the server, in the browser's own check, in the action's schema for an assistant, and in the table. It now also chooses the control. Nothing changes for an assistant or a program: they send the same text.

## Non-scope

- A way to override the choice for one field. If a real program needs it, that is the time to add it.
- A page with only a `GET` form carries no script, so Enter there starts a new line and the button sends.
