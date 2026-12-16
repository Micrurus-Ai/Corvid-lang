# 2026-12-16: a built server's pages carry Corvid's look

A page an `html` route answers now looks the same from a server built with `corvid build --target=server` as from `corvid serve`.

- A page with a `<head>` and no styling of its own gets Corvid's stylesheet, linked at `/target/wasm/page-look.css`, which the built server sends.
- A page that has a `style` element or links a stylesheet is sent exactly as written.
- A value of the look that cannot be used (an accent that is not a hex colour, corners outside 0 to 32) fails the request with `500` and names the value. The page is never sent with the default in its place.
- Not yet: `std:ui` does not build as native code, so `ui.page`, `ui.accent` and the rest work under `corvid serve` only. The build says so by name. A built server serves pages your route writes out as text.
