# Pages look good by default

Status: proposed 2026-12-12, and built in the slices below. The owner asked on 2026-12-12 for the starter board to look better, and for that to be done in Corvid. [Launch plan](../launch/launch-plan.md), step 5: the board is the demo, and it is what `corvid new board` hands every new user.

## What is wrong

A page built with `std:ui` is plain HTML with no styling. The board looks like a page from 1996: default serif text, default grey buttons, boxes with a one-pixel border. To do better, the board's source carries a `<style>` block and raw HTML strings, which is CSS and HTML written inside a Corvid program, by hand. Every other Corvid application starts from the same place.

So "make the board look good" has two answers. One is to write better CSS in the board. The other is to make a page built from `std:ui` look good with nothing written, and have the board show that. The owner asked for it to be done in Corvid; this proposal takes the second.

## The design

**A page served by Corvid has a look unless it brings its own.** `corvid serve` already adds its scripts to the pages it serves. It now also adds one stylesheet, Corvid's own, to every HTML page that has no styling of its own. A page that carries a `<style>` element or links a stylesheet is left exactly as it is: its author has taken the look over.

```corvid-fragment
agent board_page(by: Caller) -> String:
    screen = read_board(by)
    columns: List<View> = []
    for column in [Planned, InProgress, Done]:
        columns.append(ui.section("column-" + column_label(column), column_label(column), cards_in(column, screen, by)))
    return ui.page_in_language("en", "Project board", [ui.card_columns(columns), ui.activity_history("Activity")])
```

There is no CSS and no HTML in that. The page has a readable type scale, spacing, cards, buttons, form fields and a dark variant, because it is a Corvid page.

**The look is one file.** `page-look.css` is served by `corvid serve` beside its scripts. The pages Corvid itself makes (the sign-in page, the "you need to sign in" page, an action's error page, the approvals page) link the same file, so an application and the pages around it look like one thing.

**What the look covers.** Semantic HTML only, which is what `std:ui` emits: the page's width and type, headings, paragraphs, links, a section as a part of the page and a section inside it as a card, lists, tables, forms and their labels, buttons, a small label (`ui.badge`), status messages, `details`, and focus rings.

**What it is built on.** Restraint: the content is the page. Space and type separate things before a line does, and a line before a box. Buttons are quiet text until the pointer or the keyboard is on them. The one solid thing on a page is the button a form is for, and it is ink, not colour; the accent is for links and focus. A link is underlined as well, so a link in a sentence is told from the words around it by more than its colour; a link in a page's navigation is underlined only under the pointer. (The first version filled its columns, bordered every button and coloured every form's button; the owner said it was too noisy, and it was.) It follows the person's light or dark setting and their reduced-motion setting. It uses no class names an author has to learn, so there is nothing to write to get it.

**Columns of cards.** The board's drag-and-drop needs a container the board's script knows, a status line it announces moves in, and the script itself. Those were raw HTML strings in the board. They become one component, `ui.card_columns(columns)`: columns of cards a person can move between by dragging or by each card's buttons. The component is in `std:ui`; its styling is in the look.

## To take the look over, or to have none

- `ui.styled_page(language, title, css, content)` supplies the author's CSS. Corvid's look is not added.
- `ui.styled_page(language, title, "", content)` is a page with no look at all.

## Alternatives considered

- **Better CSS in the board's source.** The board would look good and every other application would still start plain, and the launch's demo program would have a stylesheet in it. Rejected: it is not in Corvid, and it helps one program.
- **A new function, `ui.designed_page`.** Two ways to make a page, and the one with the shorter name is the worse one. Rejected: the common case should be the shortest.
- **Inline the stylesheet in every page `ui.page` returns.** Self-contained, but every page grows by the whole stylesheet, the text exists twice (once in Corvid for `ui.page`, once in Rust for the pages the server makes), and tests that compare a page's HTML all change. Rejected for one served file.
- **A theme language** (colours, radius, density declared in source). Worth doing, and not now: the first thing a new user needs is a page that looks right with nothing declared. Filed as later work.

## What stays as it is

A page's HTML is unchanged apart from one `<link>` in its head, added by the server. `ui.page` and the other page functions return exactly what they returned. A page that already has its own styling is not touched.

## The narrowing, said plainly

The look reaches a page when `corvid serve` serves it. A page's HTML written to a file by a program and opened from disk has no look, because nothing serves the stylesheet. That is stated in the reference, and a way to export a page with its look is filed.

## Across the tiers

- **Backend to interface:** the server knows which pages it serves and which bring their own styling, so the interface gets a look for free, as it already gets forms and validation messages for free.
- **Interface:** one look for the application's pages and for the pages Corvid makes around it (sign-in, errors, approvals).
- **Assistant:** nothing changes. An assistant is given typed state, not the page, so how the page looks is not its concern.
- **Measured:** the board's source loses its stylesheet and its raw HTML; the count is in the dev-log.

## Slices

1. The look: the stylesheet, served; added to pages without their own styling; linked by the pages the server makes. Tests that a page with its own styling is left alone. The reference and the book.
2. `ui.card_columns`, and the board built from it with no CSS or HTML in its source. The board's browser check and the starter both updated. A new picture of the board.

## Not in scope

A theme language. Per-component class names. Exporting a page with its look to a file. Any change to what `ui.page` returns.

## Amendment, 2026-12-14: a card is quiet until it is pointed at

Decided with the owner while filming the board: each card showed four or five small buttons at all times, and a column of cards read as a column of buttons. A card in `card_columns` now shows its title, and its controls open when the card is pointed at, reached by keyboard, or selected.

- **The controls stay in the keyboard's order while closed.** They are collapsed, not removed, so Tab reaches them and reaching one opens the card. A screen reader reads them as before.
- **Where nothing can point** (`hover: none`, a touch screen) they are always open.
- **A selected card stays open,** since it is the one being worked on.

Considered and not chosen: removing the buttons in favour of dragging alone (dragging is not available to a keyboard or to every pointer), and a menu button on each card (one more control per card, and one more step to every move).

A cost: an assistant that works from a screenshot of the page no longer sees a card's buttons until it points at the card. The comparison of actions against screenshots (`docs/launch/measured/`) was measured before this change, with the buttons always shown; it is to be run again before its numbers are quoted for this board.
