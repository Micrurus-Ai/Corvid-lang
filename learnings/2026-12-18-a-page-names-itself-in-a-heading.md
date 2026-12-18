# A page names itself in a heading

2026-12-18

A page drawn with `ui.page`, or any of its variants that take content, now shows its title as a top-level heading when the content has none:

```corvid
route GET "/orders" -> html:
    return ui.page("Orders", [ui.text("No orders yet.")])
```

```html
<main><h1>Orders</h1><p>No orders yet.</p></main>
```

A screen reader lists a page's headings and jumps to the first one. Without it, a person who cannot see the page has nothing to jump to. A page whose content has its own `ui.h1` (or an `<h1>` in trusted markup, or in the header of `ui.page_with_landmarks`) is drawn as before, with no second heading. Text that only mentions `<h1>` is escaped and does not count.

`ui.redirect_page` is unchanged: it moves on at once and shows only its link.

**What changes for an existing program:** a page with no `<h1>` of its own now shows its title at the top of the page. To keep a different heading, add `ui.h1("...")` to the content.
