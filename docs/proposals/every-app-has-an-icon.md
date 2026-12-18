# Every app has an icon

**Status:** decided 2026-12-17 with the owner, who chose "every app shows the Corvid mark until its author sets their own". Market readiness item 165 (the first of its small things).

## The problem

A browser asks every site for an icon. A Corvid app has none: `/favicon.ico` answers `404`, which a tester saw in the browser's console, and the tab shows the browser's blank page icon. The task-board demo shows that blank icon in its video.

## The design

Every page Corvid finishes, on either server, carries an icon link, and both servers answer the icon's address:

```html
<link rel="icon" type="image/svg+xml" data-corvid-icon href="/target/wasm/corvid-icon.svg">
```

- **The icon is the Corvid mark**, the same drawing corvid-lang.org uses, held once in `corvid_runtime::page_icon` and served by both servers at `/target/wasm/corvid-icon.svg`, beside Corvid's stylesheet.
- **`/favicon.ico` answers the same mark**, for a browser that asks there without reading a page (a JSON route opened in a tab).
- **An author sets their own icon by writing it.** A page that already has a `rel="icon"` link keeps it and gets no second one. A program that declares `route GET "/favicon.ico"` answers that address itself.

An icon is not a consequential policy (it has no security, privacy, tenancy, cost or access consequence), so a default is right here; the rule against hidden defaults does not apply.

```corvid
traces: none

server shop:
    route GET "/" -> html:
        return "<!doctype html><html><head><title>Shop</title></head><body><h1>Shop</h1></body></html>"

    route GET "/own" -> html:
        return "<!doctype html><html><head><link rel=\"icon\" href=\"/static/shop.png\"></head><body>Ours</body></html>"
```

`/` is shown with the Corvid mark; `/own` keeps `shop.png`.

## Alternatives considered

- **No icon until the author declares one.** It leaves every first app with a console error and a blank tab, which is what testers saw. The author can still replace it in one line.
- **An `icon` line in the `server` block.** A cleaner way for an author to choose one icon for the whole app. It is new grammar, shared with the interface side, so it needs a proposal of its own; the page's own link already works today. It is the next step if authors ask for it.
- **Only `/favicon.ico`.** A browser does not reliably show an SVG from that address, and a page that names its icon is understood by every browser.

## The three tiers

- **Interface:** the app's tabs, bookmarks and history show a mark, with no code written.
- **Backend:** one more fixed answer on both servers, from one definition.
- **AI:** nothing; an assistant reads typed state, not a tab. Said so here, as the rules ask.

## Both servers

`corvid_runtime::page_icon` holds the mark, its address and the rule that adds the link. Both servers already finish every page through `corvid_runtime::page_look`, which adds the link; `corvid serve` serves the mark beside its stylesheet, and a built server embeds it as it embeds the stylesheet. One test asks both servers for a page and for both addresses and compares the answers.

## Stability

A page Corvid finishes gains one `link` element in its `head`. No address that answered before answers differently, except `/favicon.ico`, which answered `404`.

## Slices

1. The mark on both servers, as above, with the test that compares them.
2. Later, if asked for: an `icon` line in the `server` block (its own proposal).
