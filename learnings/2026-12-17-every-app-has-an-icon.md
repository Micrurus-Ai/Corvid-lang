# Every app has an icon

2026-12-17

A Corvid app shows the Corvid mark in its browser tab, bookmarks and history, with nothing written for it. Before, a browser's request for `/favicon.ico` answered `404` and the tab showed a blank icon.

To use your own icon, name it in the page:

```corvid
traces: none

server shop:
    route GET "/" -> html:
        return "<!doctype html><html><head><link rel=\"icon\" href=\"/static/shop.png\"></head><body>Shop</body></html>"
```

- A page that names an icon keeps it and is given no second one.
- A program that declares `route GET "/favicon.ico"` answers that address itself.
- `corvid serve` and a server built with `corvid build --target=server` answer alike.
